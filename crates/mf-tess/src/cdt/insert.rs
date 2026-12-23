//! Point insertion.

use super::*;

impl Mesh {
    /// Builds the Delaunay triangulation of the points named in `order`, which
    /// are distinct and lexicographically sorted.
    pub(super) fn sweep(&mut self, order: &[u32]) -> Result<(), CdtError> {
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
    pub(super) fn insert_inside(&mut self, p: u32, stack: &mut Vec<u32>) -> Result<(), CdtError> {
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
}
