//! Pieces of curves with the bounds subdivision needs: the chord, the largest
//! distance from it and a cone holding the tangents.

use super::arc::{Arc, Shape};
use crate::curve::ParamCurve;
use crate::error::GeomError;
use crate::nurbs::ops::Hom;
use crate::point::{Point, angle_between, segment_distance};
use mf_math::Tol;

/// A gap this small a share of the linear tolerance is as good as touching:
/// further starting points cannot change the answer.
const SETTLED_GAP: f64 = 1e-3;
/// Rounding allowance at the ends of a cell, as a share of its width.
const CELL_SLACK: f64 = 1e-6;

#[derive(Clone)]
pub(crate) struct Piece<P: Point> {
    pub lo: f64,
    pub hi: f64,
    pub a: P,
    pub b: P,
    /// Bound on the distance of the piece from the segment `a b`.
    pub dev: f64,
    pub axis: P,
    /// Half angle of the tangent cone about `axis`.
    pub half: f64,
    /// Bezier control points of a NURBS piece.
    pub hom: Option<Vec<Hom<P>>>,
}

fn cone<P: Point>(a: P, b: P, tangents: impl Iterator<Item = P>) -> (P, f64) {
    match (b - a).unit() {
        Some(axis) => {
            let half = tangents.map(|t| angle_between(axis, t)).fold(0.0, f64::max);
            (axis, half)
        }
        None => (P::ZERO, std::f64::consts::PI),
    }
}

impl<P: Point> Piece<P> {
    fn bezier(lo: f64, hi: f64, hom: Vec<Hom<P>>) -> Self {
        let pts: Vec<P> = hom.iter().map(|h| h.point()).collect();
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let dev = pts
            .iter()
            .map(|&p| segment_distance(p, a, b))
            .fold(0.0, f64::max);
        let (axis, half) = cone(a, b, pts.windows(2).map(|w| w[1] - w[0]));
        Piece {
            lo,
            hi,
            a,
            b,
            dev,
            axis,
            half,
            hom: Some(hom),
        }
    }

    /// A line or conic piece spanning at most a quarter turn.
    fn analytic(arc: &Arc<P>, lo: f64, hi: f64) -> Self {
        let (da, dm, db) = (arc.derivs(lo), arc.derivs(0.5 * (lo + hi)), arc.derivs(hi));
        let (a, b) = (da[0], db[0]);
        let line = matches!(arc.shape, Shape::Line { .. });
        let dev = if line {
            0.0
        } else {
            segment_distance(dm[0], a, b)
        };
        let (axis, half) = if line {
            (da[1], 0.0)
        } else {
            cone(a, b, [da[1], dm[1], db[1]].into_iter())
        };
        Piece {
            lo,
            hi,
            a,
            b,
            dev,
            axis,
            half,
            hom: None,
        }
    }

    pub fn size(&self) -> f64 {
        (self.b - self.a).length() + 2.0 * self.dev
    }

    pub fn split(&self, arc: &Arc<P>) -> [Self; 2] {
        let m = 0.5 * self.lo + 0.5 * self.hi;
        match &self.hom {
            None => [
                Self::analytic(arc, self.lo, m),
                Self::analytic(arc, m, self.hi),
            ],
            Some(c) => {
                let (left, right) = halve(c);
                [
                    Self::bezier(self.lo, m, left),
                    Self::bezier(m, self.hi, right),
                ]
            }
        }
    }
}

/// De Casteljau at the middle.
pub(crate) fn halve<P: Point>(c: &[Hom<P>]) -> (Vec<Hom<P>>, Vec<Hom<P>>) {
    let n = c.len();
    let mut work = c.to_vec();
    let mut left = Vec::with_capacity(n);
    let mut right = vec![Hom::zero(); n];
    for level in 0..n {
        left.push(work[0]);
        right[n - 1 - level] = work[n - 1 - level];
        for i in 0..n - 1 - level {
            work[i] = Hom::lerp(work[i], work[i + 1], 0.5);
        }
    }
    (left, right)
}

/// Pieces covering the range, cut at every value of `cuts` inside it.
pub(crate) fn pieces<P: Point>(arc: &Arc<P>, cuts: &[f64]) -> Result<Vec<Piece<P>>, GeomError> {
    let mut ends = vec![arc.range.lo, arc.range.hi];
    ends.extend(
        cuts.iter()
            .copied()
            .filter(|&c| c > arc.range.lo && c < arc.range.hi),
    );
    ends.sort_by(f64::total_cmp);
    ends.dedup();
    let mut out = Vec::new();
    for w in ends.windows(2) {
        match &arc.shape {
            Shape::Line { .. } => out.push(Piece::analytic(arc, w[0], w[1])),
            Shape::Conic(c) => {
                let range = mf_math::Interval::new(w[0], w[1]);
                for q in c.breaks(range).windows(2) {
                    out.push(Piece::analytic(arc, q[0], q[1]));
                }
            }
            Shape::Nurbs(n) => {
                // A sliver narrower than rounding cannot be cut out.
                let range = mf_math::Interval::new(w[0], w[1]);
                for s in n.sub_curve(range)?.bezier_segments() {
                    let d = s.domain();
                    let weight = |i: usize| s.weights().map_or(1.0, |w| w[i]);
                    let hom = s
                        .points()
                        .iter()
                        .enumerate()
                        .map(|(i, &p)| Hom::new(p, weight(i)))
                        .collect();
                    out.push(Piece::bezier(d.lo, d.hi, hom));
                }
            }
        }
    }
    Ok(out)
}

/// Distance between two segments.
pub(crate) fn segment_gap<P: Point>(p1: P, q1: P, p2: P, q2: P) -> f64 {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let mut best = segment_distance(p1, p2, q2)
        .min(segment_distance(q1, p2, q2))
        .min(segment_distance(p2, p1, q1))
        .min(segment_distance(q2, p1, q1));
    let (b, c) = (d1.dot(d2), d1.dot(r));
    let den = a * e - b * b;
    if den > 0.0 {
        let s = (b * f - c * e) / den;
        let t = (a * f - b * c) / den;
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            best = best.min((r + d1 * s - d2 * t).length());
        }
    }
    best
}

/// Fractions along the segments `p1 q1` and `p2 q2` near their closest points,
/// used to start a local solve.
pub(crate) fn closest_on_chords<P: Point>(p1: P, q1: P, p2: P, q2: P) -> (f64, f64) {
    let (d1, d2) = (q1 - p1, q2 - p2);
    let along = |p: P, o: P, d: P| {
        let l = d.dot(d);
        if l > 0.0 {
            ((p - o).dot(d) / l).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let (a, e, b) = (d1.dot(d1), d2.dot(d2), d1.dot(d2));
    let r = p1 - p2;
    let den = a * e - b * b;
    let mut s = if den > 0.0 {
        ((b * d2.dot(r) - d1.dot(r) * e) / den).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let t = along(p1 + d1 * s, p2, d2);
    s = along(p2 + d2 * t, p1, d1);
    (s, t)
}

/// Closest parameter and distance to `p`, looking only at the pieces that can
/// come within `tol.linear` of it; `None` if none can. Much cheaper than a
/// search of the whole curve.
pub(crate) fn project<P: Point>(
    arc: &Arc<P>,
    pieces: &[Piece<P>],
    p: P,
    tol: &Tol,
) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for q in pieces {
        if segment_distance(p, q.a, q.b) > q.dev + tol.linear {
            continue;
        }
        let chord = closest_on_chords(p, p, q.a, q.b).1;
        for f in [chord, 0.5, 0.0, 1.0, 0.25, 0.75] {
            let seed = q.lo + (q.hi - q.lo) * f;
            let found = arc.local(p, q.lo, q.hi, seed, tol);
            if best.is_none_or(|b| found.1 < b.1) {
                best = Some(found);
            }
            if found.1 <= SETTLED_GAP * tol.linear {
                return best;
            }
        }
    }
    best
}

/// Whether `x` lies in the cell `[lo, hi]`, allowing for rounding. A local
/// solve may wander out of its cell; only a root inside it settles the cell.
pub(crate) fn within(x: f64, lo: f64, hi: f64) -> bool {
    let slack = CELL_SLACK * (hi - lo);
    x >= lo - slack && x <= hi + slack
}
