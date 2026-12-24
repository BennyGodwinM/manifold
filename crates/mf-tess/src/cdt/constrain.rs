//! Forcing constraint segments in.

use super::*;

impl Mesh {
    /// Flips every unconstrained edge that is not Delaunay.
    pub(super) fn restore(&mut self) {
        let stack = (0..self.t.len() as u32).rev().collect();
        self.restore_from(stack);
    }

    /// [`Mesh::restore`] where only the triangles listed as changed, and those
    /// beside them, can have such an edge. The flips come in the same order.
    pub(super) fn restore_changed(&mut self) {
        let mut look = vec![false; self.t.len()];
        for &t in &self.changed {
            look[t as usize] = true;
            for n in self.t[t as usize].n {
                if n != NONE {
                    look[n as usize] = true;
                }
            }
        }
        let stack = (0..self.t.len() as u32)
            .rev()
            .filter(|&t| look[t as usize])
            .collect();
        self.restore_from(stack);
    }

    fn restore_from(&mut self, mut stack: Vec<u32>) {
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

    pub(super) fn mark(&mut self, a: u32, b: u32, star: &mut Vec<u32>) -> Result<(), CdtError> {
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
    pub(super) fn insert_segment(
        &mut self,
        a: u32,
        b: u32,
        star: &mut Vec<u32>,
    ) -> Result<u32, CdtError> {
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
}
