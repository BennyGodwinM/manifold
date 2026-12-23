//! Shape-preserving editing in homogeneous coordinates.
//!
//! A [`Spline`] is a set of control-point "lanes" sharing one knot vector: a
//! curve has one lane, a surface direction has one lane per row of the other
//! direction, so curves and surfaces share every algorithm.

use super::knots;
use crate::point::Point;

/// Homogeneous control point: `p` is the Cartesian point times `w`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hom<P> {
    pub p: P,
    pub w: f64,
}

impl<P: Point> Hom<P> {
    pub fn zero() -> Self {
        Hom { p: P::ZERO, w: 0.0 }
    }
    pub fn new(point: P, w: f64) -> Self {
        Hom { p: point * w, w }
    }
    pub fn add_scaled(&mut self, o: Self, s: f64) {
        self.p = self.p + o.p * s;
        self.w += o.w * s;
    }
    /// `(1 - s) * a + s * b`.
    pub fn lerp(a: Self, b: Self, s: f64) -> Self {
        Hom {
            p: a.p * (1.0 - s) + b.p * s,
            w: a.w * (1.0 - s) + b.w * s,
        }
    }
    pub fn point(self) -> P {
        self.p / self.w
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Spline<P> {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub lanes: Vec<Vec<Hom<P>>>,
}

impl<P: Point> Spline<P> {
    pub fn count(&self) -> usize {
        self.knots.len() - self.degree - 1
    }

    pub fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.count()])
    }

    /// Boehm insertion of one knot strictly inside the domain whose current
    /// multiplicity is below the degree; other values are ignored.
    pub fn insert(&mut self, u: f64) {
        let p = self.degree;
        let (a, b) = self.domain();
        let s = knots::multiplicity(&self.knots, u);
        if !(u > a && u < b) || s >= p {
            return;
        }
        let k = self.knots.partition_point(|&x| x <= u) - 1;
        for lane in &mut self.lanes {
            let mut q = Vec::with_capacity(lane.len() + 1);
            q.extend_from_slice(&lane[..=k - p]);
            for i in k - p + 1..=k - s {
                let alpha = (u - self.knots[i]) / (self.knots[i + p] - self.knots[i]);
                q.push(Hom::lerp(lane[i - 1], lane[i], alpha));
            }
            q.extend_from_slice(&lane[k - s..]);
            *lane = q;
        }
        self.knots.insert(k + 1, u);
    }

    /// Inserts `u` until its multiplicity reaches `target` (at most the degree).
    pub fn raise_to(&mut self, u: f64, target: usize) {
        let have = knots::multiplicity(&self.knots, u);
        for _ in have..target.min(self.degree) {
            self.insert(u);
        }
    }

    /// Splits at `u`, strictly inside the domain.
    pub fn split(mut self, u: f64) -> (Self, Self) {
        let p = self.degree;
        self.raise_to(u, p);
        let k = self.knots.partition_point(|&x| x <= u) - 1;
        let mut left_knots = self.knots[..=k].to_vec();
        left_knots.push(u);
        let mut right_knots = vec![u];
        right_knots.extend_from_slice(&self.knots[k - p + 1..]);
        let left = self.lanes.iter().map(|l| l[..=k - p].to_vec()).collect();
        let right = self.lanes.iter().map(|l| l[k - p..].to_vec()).collect();
        (
            Spline {
                degree: p,
                knots: left_knots,
                lanes: left,
            },
            Spline {
                degree: p,
                knots: right_knots,
                lanes: right,
            },
        )
    }

    /// The part over `[lo, hi]`, which must lie in the domain with `lo < hi`.
    pub fn sub(mut self, lo: f64, hi: f64) -> Self {
        let (a, b) = self.domain();
        if lo > a && lo < b {
            self = self.split(lo).1;
        }
        let (a, b) = self.domain();
        if hi > a && hi < b {
            self = self.split(hi).0;
        }
        self
    }

    /// Bezier segments, in parameter order.
    pub fn bezier(mut self) -> Vec<Self> {
        let p = self.degree;
        let inner = knots::interior(p, &self.knots);
        for &(u, _) in &inner {
            self.raise_to(u, p);
        }
        let mut ends = vec![self.domain().0];
        ends.extend(inner.iter().map(|&(u, _)| u));
        ends.push(self.domain().1);
        ends.windows(2)
            .enumerate()
            .map(|(s, w)| {
                let mut k = vec![w[0]; p + 1];
                k.extend(std::iter::repeat_n(w[1], p + 1));
                Spline {
                    degree: p,
                    knots: k,
                    lanes: self
                        .lanes
                        .iter()
                        .map(|l| l[s * p..=s * p + p].to_vec())
                        .collect(),
                }
            })
            .collect()
    }

    /// Raises the degree by `t`, keeping the continuity at every knot.
    pub fn elevate(self, t: usize) -> Self {
        if t == 0 {
            return self;
        }
        let p = self.degree;
        let q = p + t;
        let inner = knots::interior(p, &self.knots);
        let (a, b) = self.domain();
        let segments = self.bezier();
        let mut lanes: Vec<Vec<Hom<P>>> = vec![Vec::new(); segments[0].lanes.len()];
        for (s, seg) in segments.iter().enumerate() {
            for (out, lane) in lanes.iter_mut().zip(&seg.lanes) {
                let mut c = lane.clone();
                for deg in p + 1..=q {
                    let mut next = Vec::with_capacity(deg + 1);
                    next.push(c[0]);
                    for i in 1..deg {
                        next.push(Hom::lerp(c[i], c[i - 1], i as f64 / deg as f64));
                    }
                    next.push(c[deg - 1]);
                    c = next;
                }
                out.extend_from_slice(&c[usize::from(s > 0)..]);
            }
        }
        let mut k = vec![a; q + 1];
        for &(u, _) in &inner {
            k.extend(std::iter::repeat_n(u, q));
        }
        k.extend(std::iter::repeat_n(b, q + 1));
        let mut out = Spline {
            degree: q,
            knots: k,
            lanes,
        };
        for &(u, s) in &inner {
            for _ in s..p {
                out.remove_redundant(u);
            }
        }
        out
    }

    /// Removes one copy of an interior knot that the shape does not need: the
    /// inverse of [`Spline::insert`]. The multiplicity must be at least two.
    fn remove_redundant(&mut self, u: f64) {
        let p = self.degree;
        let Some(at) = self.knots.iter().rposition(|&x| x == u) else {
            return;
        };
        self.knots.remove(at);
        let k = at - 1;
        let s = knots::multiplicity(&self.knots, u);
        for lane in &mut self.lanes {
            let q = lane.clone();
            let mut new = q.clone();
            new.remove(k - s);
            // Unknown points are k-p+1 ..= k-s-1, solved from both sides.
            let unknown = p - s - 1;
            let from_left = unknown.div_ceil(2);
            let alpha = |i: usize| (u - self.knots[i]) / (self.knots[i + p] - self.knots[i]);
            for i in k - p + 1..k - p + 1 + from_left {
                let a = alpha(i);
                let mut v = q[i];
                v.add_scaled(new[i - 1], a - 1.0);
                new[i] = Hom {
                    p: v.p / a,
                    w: v.w / a,
                };
            }
            for i in (k - p + 2 + from_left..=k - s).rev() {
                let a = alpha(i);
                let mut v = q[i];
                v.add_scaled(new[i], -a);
                new[i - 1] = Hom {
                    p: v.p / (1.0 - a),
                    w: v.w / (1.0 - a),
                };
            }
            *lane = new;
        }
    }

    /// Same shape traversed the other way over the same domain.
    pub fn reverse(&mut self) {
        let (a, b) = self.domain();
        self.knots.reverse();
        for k in &mut self.knots {
            // Keep the end knots exact.
            *k = if *k == a {
                b
            } else if *k == b {
                a
            } else {
                a + b - *k
            };
        }
        for lane in &mut self.lanes {
            lane.reverse();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mf_math::DVec2;

    fn spline() -> Spline<DVec2> {
        let lane = [(0.0, 0.0), (1.0, 2.0), (3.0, 3.0), (4.0, 0.0), (6.0, 1.0)]
            .iter()
            .map(|&(x, y)| Hom::new(DVec2::new(x, y), 1.0))
            .collect();
        Spline {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
            lanes: vec![lane],
        }
    }

    #[test]
    fn removal_inverts_insertion() {
        let mut s = spline();
        s.insert(0.5);
        s.insert(0.5);
        s.remove_redundant(0.5);
        s.remove_redundant(0.5);
        let original = spline();
        assert_eq!(s.knots, original.knots);
        for (a, b) in s.lanes[0].iter().zip(&original.lanes[0]) {
            assert!(a.p.distance(b.p) < 1e-13 && (a.w - b.w).abs() < 1e-14);
        }
    }

    #[test]
    fn insertion_outside_the_domain_is_ignored() {
        let mut s = spline();
        s.insert(0.0);
        s.insert(2.0);
        assert_eq!(s.knots, spline().knots);
    }

    #[test]
    fn reverse_twice_restores_knots() {
        let mut s = spline();
        s.knots[4] = 0.25;
        s.reverse();
        assert_eq!(s.knots[4], 0.75);
        s.reverse();
        assert_eq!(s.knots[4], 0.25);
    }
}
