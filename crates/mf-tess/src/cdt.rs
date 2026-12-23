//! Constrained Delaunay triangulation of points in the plane, using the exact
//! predicates of [`mf_math::predicates`].
//!
//! Points are inserted in lexicographic order, so each lies outside the hull
//! of those before it; edge flips keep the triangulation Delaunay. Constraint
//! segments are then forced in by flipping the edges that cross them (Sloan's
//! method) and Delaunay is restored away from the constraints.

use mf_math::{DVec2, Sign, incircle, orient2d};

const NONE: u32 = u32::MAX;

/// Why a triangulation could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CdtError {
    /// A coordinate is NaN or infinite.
    #[error("point coordinates must be finite")]
    NotFinite,
    /// A constraint names a point that does not exist.
    #[error("constraint index out of range")]
    BadIndex,
    /// Two constraint segments cross.
    #[error("constraint segments cross each other")]
    CrossingConstraints,
    /// Too many points for 32-bit indices.
    #[error("too many points")]
    TooLarge,
    /// An internal invariant failed.
    #[error("triangulation failed to converge")]
    Failed,
}

/// Result of [`triangulate`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cdt {
    /// Counter-clockwise triangles covering the convex hull, as indices into
    /// the input points. Coincident points are represented by one of them.
    pub triangles: Vec<[u32; 3]>,
    /// For each triangle, whether it is enclosed by an odd number of
    /// constraint boundaries (inside an outer loop and outside its holes).
    pub inside: Vec<bool>,
}

#[derive(Clone, Copy)]
struct Tri {
    v: [u32; 3],
    /// Neighbour across the edge opposite `v[i]`.
    n: [u32; 3],
    /// Whether that edge is a constraint.
    c: [bool; 3],
}

struct Mesh {
    p: Vec<DVec2>,
    t: Vec<Tri>,
    /// A triangle using each vertex.
    vt: Vec<u32>,
    /// Convex hull, counter-clockwise.
    next: Vec<u32>,
    prev: Vec<u32>,
    /// Triangle on the hull edge from a vertex to its successor.
    hull: Vec<u32>,
}

fn after(i: usize) -> usize {
    (i + 1) % 3
}

fn before(i: usize) -> usize {
    (i + 2) % 3
}

impl Mesh {
    fn orient(&self, a: u32, b: u32, c: u32) -> Sign {
        orient2d(self.p[a as usize], self.p[b as usize], self.p[c as usize])
    }

    /// Points the bookkeeping at triangle `t` after it changed.
    fn register(&mut self, t: u32) {
        let tri = self.t[t as usize];
        for i in 0..3 {
            self.vt[tri.v[i] as usize] = t;
            if tri.n[i] == NONE {
                self.hull[tri.v[after(i)] as usize] = t;
            }
        }
    }

    fn redirect(&mut self, neighbour: u32, from: u32, to: u32) {
        if neighbour != NONE {
            for n in &mut self.t[neighbour as usize].n {
                if *n == from {
                    *n = to;
                }
            }
        }
    }

    fn slot(&self, t: u32, v: u32) -> Option<usize> {
        self.t[t as usize].v.iter().position(|&x| x == v)
    }

    /// Flips the edge opposite `t.v[i]`. Both resulting triangles have the old
    /// `t.v[i]` first; returns their ids.
    fn flip(&mut self, t: u32, i: usize) -> Option<(u32, u32)> {
        let old = self.t[t as usize];
        let u = old.n[i];
        if u == NONE {
            return None;
        }
        let other = self.t[u as usize];
        let j = other.n.iter().position(|&n| n == t)?;
        let (p, a, b, d) = (old.v[i], old.v[after(i)], old.v[before(i)], other.v[j]);
        // Edges of the quadrilateral.
        let (ad, ad_c) = (other.n[after(j)], other.c[after(j)]);
        let (db, db_c) = (other.n[before(j)], other.c[before(j)]);
        let (bp, bp_c) = (old.n[after(i)], old.c[after(i)]);
        let (pa, pa_c) = (old.n[before(i)], old.c[before(i)]);
        self.t[t as usize] = Tri {
            v: [p, a, d],
            n: [ad, u, pa],
            c: [ad_c, false, pa_c],
        };
        self.t[u as usize] = Tri {
            v: [p, d, b],
            n: [db, bp, t],
            c: [db_c, bp_c, false],
        };
        self.redirect(ad, u, t);
        self.redirect(bp, t, u);
        self.register(t);
        self.register(u);
        Some((t, u))
    }

    /// Whether the edge opposite `t.v[i]` breaks the Delaunay condition.
    fn illegal(&self, t: u32, i: usize) -> bool {
        let tri = &self.t[t as usize];
        let u = tri.n[i];
        if u == NONE || tri.c[i] {
            return false;
        }
        let other = &self.t[u as usize];
        let Some(j) = other.n.iter().position(|&n| n == t) else {
            return false;
        };
        let [a, b, c] = tri.v.map(|v| self.p[v as usize]);
        incircle(a, b, c, self.p[other.v[j] as usize]) == Sign::Positive
    }

    /// Flips until every edge opposite the first vertex of the listed
    /// triangles is Delaunay.
    fn legalize(&mut self, stack: &mut Vec<u32>, p: u32) {
        while let Some(t) = stack.pop() {
            let Some(i) = self.slot(t, p) else { continue };
            if self.illegal(t, i)
                && let Some((a, b)) = self.flip(t, i)
            {
                stack.extend([a, b]);
            }
        }
    }

    /// Builds the Delaunay triangulation of the points named in `order`, which
    /// are distinct and lexicographically sorted.
    fn sweep(&mut self, order: &[u32]) -> Result<(), CdtError> {
        if order.len() < 3 {
            return Ok(());
        }
        // The first points may all be in line: fan them from the first that
        // is not.
        let (a, b) = (order[0], order[1]);
        let Some(k) = (2..order.len()).find(|&k| self.orient(a, b, order[k]) != Sign::Zero) else {
            return Ok(());
        };
        let apex = order[k];
        let left = self.orient(a, b, apex) == Sign::Positive;
        for i in 0..k - 1 {
            let (s, e) = (order[i], order[i + 1]);
            let v = if left { [s, e, apex] } else { [e, s, apex] };
            // The fan edge to the next and previous triangles.
            let next = if i + 2 < k { i as u32 + 1 } else { NONE };
            let prev = if i > 0 { i as u32 - 1 } else { NONE };
            let n = if left {
                [next, prev, NONE]
            } else {
                [prev, next, NONE]
            };
            self.t.push(Tri {
                v,
                n,
                c: [false; 3],
            });
        }
        let mut ring: Vec<u32> = order[..k].to_vec();
        ring.push(apex);
        if !left {
            ring.reverse();
        }
        for (i, &v) in ring.iter().enumerate() {
            let w = ring[(i + 1) % ring.len()];
            self.next[v as usize] = w;
            self.prev[w as usize] = v;
        }
        for t in 0..self.t.len() as u32 {
            self.register(t);
        }
        // The fan may not be Delaunay.
        self.restore();
        let mut last = apex;
        let mut stack = Vec::new();
        for &p in &order[k + 1..] {
            let visible = |m: &Mesh, a: u32, b: u32| m.orient(a, b, p) == Sign::Negative;
            let (mut lo, mut hi) = (last, last);
            while visible(self, self.prev[lo as usize], lo) {
                lo = self.prev[lo as usize];
            }
            while visible(self, hi, self.next[hi as usize]) {
                hi = self.next[hi as usize];
            }
            if lo == hi {
                return Err(CdtError::Failed);
            }
            let first = self.t.len() as u32;
            let mut a = lo;
            while a != hi {
                let b = self.next[a as usize];
                let t = self.t.len() as u32;
                let under = self.hull[a as usize];
                let slot = self.slot(under, a).ok_or(CdtError::Failed)?;
                // The hull edge a -> b lies opposite the vertex before `a`.
                self.t[under as usize].n[before(slot)] = t;
                let c = self.t[under as usize].c[before(slot)];
                self.t.push(Tri {
                    v: [p, b, a],
                    n: [under, if a == lo { NONE } else { t - 1 }, NONE],
                    c: [c, false, false],
                });
                if a != lo {
                    self.t[t as usize - 1].n[2] = t;
                }
                a = b;
            }
            self.next[lo as usize] = p;
            self.prev[p as usize] = lo;
            self.next[p as usize] = hi;
            self.prev[hi as usize] = p;
            for t in first..self.t.len() as u32 {
                self.register(t);
                stack.push(t);
            }
            self.legalize(&mut stack, p);
            last = p;
        }
        Ok(())
    }

    /// Flips every unconstrained edge that is not Delaunay.
    fn restore(&mut self) {
        let mut stack: Vec<u32> = (0..self.t.len() as u32).rev().collect();
        while let Some(t) = stack.pop() {
            for i in 0..3 {
                if self.illegal(t, i)
                    && let Some((a, b)) = self.flip(t, i)
                {
                    stack.extend([a, b]);
                    break;
                }
            }
        }
    }

    /// All triangles round a vertex.
    fn star(&self, v: u32, out: &mut Vec<u32>) {
        out.clear();
        let start = self.vt[v as usize];
        if start == NONE {
            return;
        }
        let mut t = start;
        loop {
            out.push(t);
            let Some(i) = self.slot(t, v) else { return };
            t = self.t[t as usize].n[after(i)];
            if t == NONE || t == start || out.len() > self.t.len() {
                break;
            }
        }
        if t == start {
            return;
        }
        // Hit the hull: go round the other way.
        let mut t = start;
        while out.len() <= self.t.len() {
            let Some(i) = self.slot(t, v) else { return };
            t = self.t[t as usize].n[before(i)];
            if t == NONE {
                break;
            }
            out.push(t);
        }
    }

    /// The triangle and slot whose opposite edge joins `a` and `b`.
    fn find_edge(&self, a: u32, b: u32, star: &mut Vec<u32>) -> Option<(u32, usize)> {
        self.star(a, star);
        star.iter().find_map(|&t| {
            let i = self.slot(t, a)?;
            let v = self.t[t as usize].v;
            if v[after(i)] == b {
                Some((t, before(i)))
            } else if v[before(i)] == b {
                Some((t, after(i)))
            } else {
                None
            }
        })
    }

    fn mark(&mut self, a: u32, b: u32, star: &mut Vec<u32>) -> Result<(), CdtError> {
        let (t, i) = self.find_edge(a, b, star).ok_or(CdtError::Failed)?;
        self.t[t as usize].c[i] = true;
        let u = self.t[t as usize].n[i];
        if u != NONE {
            let tri = &mut self.t[u as usize];
            for j in 0..3 {
                if tri.n[j] == t {
                    tri.c[j] = true;
                }
            }
        }
        Ok(())
    }

    /// Whether `c`, known to be on the line `ab`, is ahead of `a` towards `b`.
    fn ahead(&self, a: u32, b: u32, c: u32) -> bool {
        let d = self.p[b as usize] - self.p[a as usize];
        (self.p[c as usize] - self.p[a as usize]).dot(d) > 0.0
    }

    /// Forces the segment from `a` towards `b` to be an edge as far as the
    /// first vertex lying on it, which is returned.
    fn insert_segment(&mut self, a: u32, b: u32, star: &mut Vec<u32>) -> Result<u32, CdtError> {
        self.star(a, star);
        let mut start = None;
        for &t in star.iter() {
            let i = self.slot(t, a).ok_or(CdtError::Failed)?;
            let (c, d) = (
                self.t[t as usize].v[after(i)],
                self.t[t as usize].v[before(i)],
            );
            for x in [c, d] {
                if x == b || (self.orient(a, b, x) == Sign::Zero && self.ahead(a, b, x)) {
                    self.mark(a, x, star)?;
                    return Ok(x);
                }
            }
            if self.orient(a, b, c) == Sign::Negative && self.orient(a, b, d) == Sign::Positive {
                start = Some((t, i, c, d));
                break;
            }
        }
        let (mut t, mut i, mut right, mut left) = start.ok_or(CdtError::Failed)?;
        // Walk towards `b`, listing the edges crossed.
        let mut crossed = Vec::new();
        let end = loop {
            if self.t[t as usize].c[i] {
                return Err(CdtError::CrossingConstraints);
            }
            crossed.push((right, left));
            let u = self.t[t as usize].n[i];
            if u == NONE || crossed.len() > self.t.len() {
                return Err(CdtError::Failed);
            }
            let tri = self.t[u as usize];
            let j = tri.n.iter().position(|&n| n == t).ok_or(CdtError::Failed)?;
            let e = tri.v[j];
            if e == b {
                break b;
            }
            let gone = match self.orient(a, b, e) {
                Sign::Zero => break e,
                Sign::Positive => std::mem::replace(&mut left, e),
                Sign::Negative => std::mem::replace(&mut right, e),
            };
            // The next edge is opposite the vertex just left behind.
            i = self.slot(u, gone).ok_or(CdtError::Failed)?;
            t = u;
        };
        let mut queue: std::collections::VecDeque<(u32, u32)> = crossed.into();
        let limit = 16 + 4 * queue.len() * queue.len();
        let mut steps = 0;
        while let Some((c, d)) = queue.pop_front() {
            steps += 1;
            if steps > limit {
                return Err(CdtError::Failed);
            }
            let (t, i) = self.find_edge(c, d, star).ok_or(CdtError::Failed)?;
            let tri = self.t[t as usize];
            let u = tri.n[i];
            if u == NONE {
                return Err(CdtError::Failed);
            }
            let other = self.t[u as usize];
            let j = other
                .n
                .iter()
                .position(|&n| n == t)
                .ok_or(CdtError::Failed)?;
            let (p, x, y, q) = (tri.v[i], tri.v[after(i)], tri.v[before(i)], other.v[j]);
            let convex =
                self.orient(p, x, q) == Sign::Positive && self.orient(p, q, y) == Sign::Positive;
            if !convex {
                queue.push_back((c, d));
                continue;
            }
            self.flip(t, i).ok_or(CdtError::Failed)?;
            let apart = |s: Sign, t: Sign| s != t && s != Sign::Zero && t != Sign::Zero;
            if p != a
                && p != end
                && q != a
                && q != end
                && apart(self.orient(a, end, p), self.orient(a, end, q))
                && apart(self.orient(p, q, a), self.orient(p, q, end))
            {
                queue.push_back((p, q));
            }
        }
        self.mark(a, end, star)?;
        Ok(end)
    }

    /// The triangle holding point `p`, walking from `from`, and which of its
    /// edges the point lies on. `None` if `p` is outside the hull.
    fn locate(&self, p: u32, from: u32) -> Option<(u32, [bool; 3])> {
        let test = |t: u32| {
            let v = self.t[t as usize].v;
            let mut on = [false; 3];
            for i in 0..3 {
                match self.orient(v[after(i)], v[before(i)], p) {
                    Sign::Negative => return Err(i),
                    Sign::Zero => on[i] = true,
                    Sign::Positive => {}
                }
            }
            Ok(on)
        };
        let mut t = from;
        // A visibility walk can cycle in a constrained triangulation, so it is
        // bounded and backed by a full search.
        for _ in 0..=self.t.len() {
            match test(t) {
                Ok(on) => return Some((t, on)),
                Err(i) => t = self.t[t as usize].n[i],
            }
            if t == NONE {
                break;
            }
        }
        (0..self.t.len() as u32).find_map(|t| test(t).ok().map(|on| (t, on)))
    }

    /// Splits the triangle `t` into three round the interior point `p`.
    fn split_face(&mut self, t: u32, p: u32, stack: &mut Vec<u32>) {
        let old = self.t[t as usize];
        let [a, b, c] = old.v;
        let (u, w) = (self.t.len() as u32, self.t.len() as u32 + 1);
        self.t[t as usize] = Tri {
            v: [p, b, c],
            n: [old.n[0], u, w],
            c: [old.c[0], false, false],
        };
        self.t.push(Tri {
            v: [p, c, a],
            n: [old.n[1], w, t],
            c: [old.c[1], false, false],
        });
        self.t.push(Tri {
            v: [p, a, b],
            n: [old.n[2], t, u],
            c: [old.c[2], false, false],
        });
        self.redirect(old.n[1], t, u);
        self.redirect(old.n[2], t, w);
        for x in [t, u, w] {
            self.register(x);
            stack.push(x);
        }
    }

    /// Splits the two triangles beside the edge opposite `t.v[i]` at `p`,
    /// which lies on it.
    fn split_edge(
        &mut self,
        t: u32,
        i: usize,
        p: u32,
        stack: &mut Vec<u32>,
    ) -> Result<(), CdtError> {
        let old = self.t[t as usize];
        let u = old.n[i];
        if u == NONE {
            return Err(CdtError::Failed);
        }
        let other = self.t[u as usize];
        let j = other
            .n
            .iter()
            .position(|&n| n == t)
            .ok_or(CdtError::Failed)?;
        let (a, b, c, d) = (old.v[i], old.v[after(i)], old.v[before(i)], other.v[j]);
        let fixed = old.c[i];
        let (ca, ca_c) = (old.n[after(i)], old.c[after(i)]);
        let (ab, ab_c) = (old.n[before(i)], old.c[before(i)]);
        let (bd, bd_c) = (other.n[after(j)], other.c[after(j)]);
        let (dc, dc_c) = (other.n[before(j)], other.c[before(j)]);
        let (x, y) = (self.t.len() as u32, self.t.len() as u32 + 1);
        self.t[t as usize] = Tri {
            v: [p, a, b],
            n: [ab, u, x],
            c: [ab_c, fixed, false],
        };
        self.t.push(Tri {
            v: [p, c, a],
            n: [ca, t, y],
            c: [ca_c, false, fixed],
        });
        self.t[u as usize] = Tri {
            v: [p, b, d],
            n: [bd, y, t],
            c: [bd_c, false, fixed],
        };
        self.t.push(Tri {
            v: [p, d, c],
            n: [dc, x, u],
            c: [dc_c, fixed, false],
        });
        self.redirect(ca, t, x);
        self.redirect(dc, u, y);
        for k in [t, x, u, y] {
            self.register(k);
            stack.push(k);
        }
        Ok(())
    }

    /// Adds a point lying inside the hull, keeping constraints.
    fn insert_inside(&mut self, p: u32, stack: &mut Vec<u32>) -> Result<(), CdtError> {
        // The last triangle made is usually next to the next grid point.
        let from = self.t.len() as u32 - 1;
        let (t, on) = self.locate(p, from).ok_or(CdtError::Failed)?;
        match on.iter().filter(|&&x| x).count() {
            0 => self.split_face(t, p, stack),
            1 => {
                let i = on.iter().position(|&x| x).ok_or(CdtError::Failed)?;
                self.split_edge(t, i, p, stack)?;
            }
            // On a vertex: the point coincides with it and is left out.
            _ => return Ok(()),
        }
        self.legalize(stack, p);
        Ok(())
    }

    fn parity(&self) -> Vec<bool> {
        let mut depth: Vec<Option<bool>> = vec![None; self.t.len()];
        let mut stack = Vec::new();
        // Seed from the hull; the rest follows by connectivity.
        for (t, tri) in self.t.iter().enumerate() {
            for i in 0..3 {
                if tri.n[i] == NONE && depth[t].is_none() {
                    depth[t] = Some(tri.c[i]);
                    stack.push(t as u32);
                }
            }
        }
        while let Some(t) = stack.pop() {
            let tri = self.t[t as usize];
            let here = depth[t as usize].unwrap_or(false);
            for i in 0..3 {
                let n = tri.n[i];
                if n != NONE && depth[n as usize].is_none() {
                    depth[n as usize] = Some(here ^ tri.c[i]);
                    stack.push(n);
                }
            }
        }
        depth.into_iter().map(|d| d.unwrap_or(false)).collect()
    }
}

/// Constrained Delaunay triangulation of `points`, with each pair of
/// `constraints` forced to be an edge (split at any point lying on it).
///
/// Collinear input gives no triangles. Coincident points are merged.
pub fn triangulate(points: &[DVec2], constraints: &[[u32; 2]]) -> Result<Cdt, CdtError> {
    triangulate_from(points, constraints, points.len())
}

/// As [`triangulate`], but the points from `inner` on are promised to lie
/// strictly inside the hull of those before and to be named by no constraint.
/// They are added by point location, which is much faster for grids.
pub(crate) fn triangulate_from(
    points: &[DVec2],
    constraints: &[[u32; 2]],
    inner: usize,
) -> Result<Cdt, CdtError> {
    let n = points.len();
    if u32::try_from(n).map_or(true, |n| n >= NONE / 4) {
        return Err(CdtError::TooLarge);
    }
    if points.iter().any(|p| !p.is_finite()) {
        return Err(CdtError::NotFinite);
    }
    let inner = inner.min(n);
    if constraints.iter().flatten().any(|&i| i as usize >= inner) {
        return Err(CdtError::BadIndex);
    }
    // Adding zero makes -0.0 and 0.0 sort together.
    let p: Vec<DVec2> = points.iter().map(|&p| p + DVec2::ZERO).collect();
    let mut sorted: Vec<u32> = (0..inner as u32).collect();
    sorted.sort_by(|&a, &b| {
        let (p, q) = (p[a as usize], p[b as usize]);
        p.x.total_cmp(&q.x)
            .then(p.y.total_cmp(&q.y))
            .then(a.cmp(&b))
    });
    let mut same = vec![0; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    for i in sorted {
        match order.last() {
            Some(&last) if p[last as usize] == p[i as usize] => same[i as usize] = last,
            _ => {
                same[i as usize] = i;
                order.push(i);
            }
        }
    }
    let mut mesh = Mesh {
        p,
        t: Vec::with_capacity(2 * order.len()),
        vt: vec![NONE; n],
        next: vec![NONE; n],
        prev: vec![NONE; n],
        hull: vec![NONE; n],
    };
    mesh.sweep(&order)?;
    if !mesh.t.is_empty() {
        let mut star = Vec::new();
        for &[a, b] in constraints {
            let (mut a, b) = (same[a as usize], same[b as usize]);
            let mut pieces = 0;
            while a != b {
                a = mesh.insert_segment(a, b, &mut star)?;
                pieces += 1;
                if pieces > n {
                    return Err(CdtError::Failed);
                }
            }
        }
        if !constraints.is_empty() {
            mesh.restore();
        }
        let mut stack = Vec::new();
        for p in inner as u32..n as u32 {
            mesh.insert_inside(p, &mut stack)?;
        }
    }
    Ok(Cdt {
        inside: mesh.parity(),
        triangles: mesh.t.iter().map(|t| t.v).collect(),
    })
}
