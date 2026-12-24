//! Constrained Delaunay triangulation of points in the plane, using the exact
//! predicates of [`mf_math::predicates`].
//!
//! Points are inserted in lexicographic order, so each lies outside the hull
//! of those before it; edge flips keep the triangulation Delaunay. Constraint
//! segments are then forced in by flipping the edges that cross them (Sloan's
//! method) and Delaunay is restored away from the constraints.

mod constrain;
mod exact;
mod insert;

use mf_math::{DVec2, Sign, incircle, orient2d};

const NONE: u32 = u32::MAX;

/// Why a triangulation could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CdtError {
    /// A coordinate is NaN or infinite.
    #[error("{}", mf_diag::msg!("tess.cdt.not_finite"))]
    NotFinite,
    /// A constraint names a point that does not exist.
    #[error("{}", mf_diag::msg!("tess.cdt.bad_index"))]
    BadIndex,
    /// Two constraint segments cross.
    #[error("{}", mf_diag::msg!("tess.cdt.crossing"))]
    CrossingConstraints,
    /// Too many points for 32-bit indices.
    #[error("{}", mf_diag::msg!("tess.cdt.too_large"))]
    TooLarge,
    /// An internal invariant failed.
    #[error("{}", mf_diag::msg!("tess.cdt.failed"))]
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
    /// The points in grid steps, where all are on the grid.
    g: Option<Vec<[i64; 2]>>,
    t: Vec<Tri>,
    /// A triangle using each vertex.
    vt: Vec<u32>,
    /// Convex hull, counter-clockwise.
    next: Vec<u32>,
    prev: Vec<u32>,
    /// Triangle on the hull edge from a vertex to its successor.
    hull: Vec<u32>,
    /// Triangles changed by a flip since the list was last cleared.
    changed: Vec<u32>,
}

fn after(i: usize) -> usize {
    (i + 1) % 3
}

fn before(i: usize) -> usize {
    (i + 2) % 3
}

impl Mesh {
    fn orient(&self, a: u32, b: u32, c: u32) -> Sign {
        let (a, b, c) = (a as usize, b as usize, c as usize);
        match &self.g {
            Some(g) => exact::orient(g[a], g[b], g[c]),
            None => orient2d(self.p[a], self.p[b], self.p[c]),
        }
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
        self.changed.extend([t, u]);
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
        let d = other.v[j] as usize;
        let [a, b, c] = tri.v.map(|v| v as usize);
        let sign = match &self.g {
            Some(g) => exact::in_circle(g[a], g[b], g[c], g[d]),
            None => incircle(self.p[a], self.p[b], self.p[c], self.p[d]),
        };
        sign == Sign::Positive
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
        g: exact::steps(&p),
        p,
        t: Vec::with_capacity(2 * order.len()),
        vt: vec![NONE; n],
        next: vec![NONE; n],
        prev: vec![NONE; n],
        hull: vec![NONE; n],
        changed: Vec::new(),
    };
    mesh.sweep(&order)?;
    // The sweep leaves every edge Delaunay.
    mesh.changed.clear();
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
            mesh.restore_changed();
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
