//! NURBS curves, generic over the point dimension.

use mf_math::{DAffine2, DVec2, DVec3, Interval, Tol, Transform};
use serde::{Deserialize, Serialize};

use super::{ParamCurve, check_range};
use crate::error::GeomError;
use crate::limits::{MAX_DEGREE, SolveOptions};
use crate::nurbs::basis::{basis_derivs, find_span};
use crate::nurbs::interp::interpolate;
use crate::nurbs::knots;
use crate::nurbs::ops::{Hom, Spline};
use crate::point::{Point, angle_between, segment_distance};
use crate::project::CurveProjection;
use crate::reasons::Reason;
use crate::sample::refine;

/// Rational or polynomial B-spline curve with a clamped knot vector. The domain
/// is `[knots[degree], knots[count]]` and the curve starts and ends at its first
/// and last control points. Weights, when present, are positive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "NurbsData<P>", into = "NurbsData<P>")]
#[serde(bound(serialize = "P: Point", deserialize = "P: Point"))]
pub struct Nurbs<P: Point> {
    degree: usize,
    knots: Vec<f64>,
    points: Vec<P>,
    weights: Option<Vec<f64>>,
}

/// 3-D NURBS curve.
pub type NurbsCurve3 = Nurbs<DVec3>;
/// NURBS curve in face parameter space.
pub type NurbsCurve2 = Nurbs<DVec2>;

#[derive(Serialize, Deserialize)]
#[serde(bound(serialize = "P: Point", deserialize = "P: Point"))]
struct NurbsData<P: Point> {
    degree: usize,
    knots: Vec<f64>,
    points: Vec<P>,
    weights: Option<Vec<f64>>,
}

impl<P: Point> From<Nurbs<P>> for NurbsData<P> {
    fn from(n: Nurbs<P>) -> Self {
        NurbsData {
            degree: n.degree,
            knots: n.knots,
            points: n.points,
            weights: n.weights,
        }
    }
}

impl<P: Point> TryFrom<NurbsData<P>> for Nurbs<P> {
    type Error = GeomError;
    fn try_from(d: NurbsData<P>) -> Result<Self, GeomError> {
        Nurbs::new(d.degree, d.knots, d.points, d.weights)
    }
}

/// Checks control points and weights of a curve or surface net.
pub(crate) fn check_net<P: Point>(points: &[P], weights: Option<&[f64]>) -> Result<(), GeomError> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(GeomError::InvalidNurbs(Reason::ControlPointNotFinite));
    }
    if let Some(w) = weights {
        if w.len() != points.len() {
            return Err(GeomError::InvalidNurbs(Reason::WeightCount));
        }
        if w.iter().any(|&w| !(w > 0.0 && w.is_finite())) {
            return Err(GeomError::InvalidNurbs(Reason::WeightNotPositive));
        }
    }
    Ok(())
}

impl<P: Point> Nurbs<P> {
    /// Validated constructor; see [`knots::validate`] for the knot rules.
    pub fn new(
        degree: usize,
        knots: Vec<f64>,
        points: Vec<P>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, GeomError> {
        knots::validate(degree, points.len(), &knots)?;
        check_net(&points, weights.as_deref())?;
        Ok(Nurbs {
            degree,
            knots,
            points,
            weights,
        })
    }

    /// Polynomial or rational curve of the given degree through all `data`,
    /// parametrised by chord length over `[0, 1]`. Consecutive points must be
    /// further apart than `tol.linear`.
    pub fn interpolate(data: &[P], degree: usize, tol: &Tol) -> Result<Self, GeomError> {
        let (knots, points) = interpolate(data, degree, tol)?;
        Nurbs::new(degree, knots, points, None)
    }

    /// Degree.
    pub fn degree(&self) -> usize {
        self.degree
    }

    /// Knot vector.
    pub fn knots(&self) -> &[f64] {
        &self.knots
    }

    /// Control points (Cartesian, not multiplied by their weights).
    pub fn points(&self) -> &[P] {
        &self.points
    }

    /// Weights of a rational curve.
    pub fn weights(&self) -> Option<&[f64]> {
        self.weights.as_deref()
    }

    fn hom(&self, i: usize) -> Hom<P> {
        Hom::new(self.points[i], self.weights.as_ref().map_or(1.0, |w| w[i]))
    }

    pub(crate) fn spline(&self) -> Spline<P> {
        Spline {
            degree: self.degree,
            knots: self.knots.clone(),
            lanes: vec![(0..self.points.len()).map(|i| self.hom(i)).collect()],
        }
    }

    fn rebuild(&self, s: Spline<P>) -> Self {
        let lane = &s.lanes[0];
        Nurbs {
            degree: s.degree,
            points: lane.iter().map(|h| h.point()).collect(),
            weights: self
                .weights
                .is_some()
                .then(|| lane.iter().map(|h| h.w).collect()),
            knots: s.knots,
        }
    }

    fn interior_param(&self, u: f64) -> Result<(), GeomError> {
        let d = self.domain();
        if u > d.lo && u < d.hi {
            Ok(())
        } else {
            Err(GeomError::ParamOutOfRange(u))
        }
    }

    /// Inserts the interior knot `u` up to `times` times (multiplicity never
    /// exceeds the degree). The shape and parametrisation are unchanged.
    pub fn insert_knot(&self, u: f64, times: usize) -> Result<Self, GeomError> {
        self.interior_param(u)?;
        let mut s = self.spline();
        for _ in 0..times.min(self.degree) {
            s.insert(u);
        }
        Ok(self.rebuild(s))
    }

    /// Inserts every knot of `new` (all strictly inside the domain).
    pub fn refine_knots(&self, new: &[f64]) -> Result<Self, GeomError> {
        let mut s = self.spline();
        for &u in new {
            self.interior_param(u)?;
            s.insert(u);
        }
        Ok(self.rebuild(s))
    }

    /// Splits at an interior parameter; both halves keep their parameters.
    pub fn split_at(&self, u: f64) -> Result<(Self, Self), GeomError> {
        self.interior_param(u)?;
        let (a, b) = self.spline().split(u);
        Ok((self.rebuild(a), self.rebuild(b)))
    }

    /// The part over `range` (intersected with the domain), same parameters.
    pub fn sub_curve(&self, range: Interval) -> Result<Self, GeomError> {
        check_range(range)?;
        let r = range.intersect(&self.domain());
        if r.lo >= r.hi {
            return Err(GeomError::EmptyRange);
        }
        Ok(self.rebuild(self.spline().sub(r.lo, r.hi)))
    }

    /// Same curve with the degree raised by `by`.
    pub fn elevate_degree(&self, by: usize) -> Result<Self, GeomError> {
        if self.degree + by.min(MAX_DEGREE + 1) > MAX_DEGREE {
            return Err(GeomError::InvalidNurbs(Reason::DegreeAboveMaximum {
                maximum: MAX_DEGREE,
            }));
        }
        Ok(self.rebuild(self.spline().elevate(by)))
    }

    /// The Bezier segments in parameter order, each on its own knot span.
    pub fn bezier_segments(&self) -> Vec<Self> {
        self.spline()
            .bezier()
            .into_iter()
            .map(|s| self.rebuild(s))
            .collect()
    }

    /// Image under an affine point map (exact, parameters unchanged).
    fn mapped(&self, f: impl Fn(P) -> P) -> Result<Self, GeomError> {
        Nurbs::new(
            self.degree,
            self.knots.clone(),
            self.points.iter().map(|&p| f(p)).collect(),
            self.weights.clone(),
        )
    }

    /// Knot span holding parameters of the piece that starts at `lo`.
    pub(crate) fn span_of(&self, t: f64) -> usize {
        find_span(&self.knots, self.degree, self.points.len(), t)
    }

    /// Whether all control points of a knot span coincide.
    pub(crate) fn is_point_span(&self, span: usize) -> bool {
        let p = &self.points[span - self.degree..=span];
        p.iter().all(|q| *q == p[0])
    }

    /// Derivatives using the polynomial piece of knot span `span`, so that the
    /// ends of a span give one-sided values.
    #[allow(clippy::needless_range_loop)] // indices follow the formulas
    pub(crate) fn derivs_in_span(&self, t: f64, span: usize) -> [P; 4] {
        let p = self.degree;
        let basis = basis_derivs(&self.knots, p, span, t);
        let mut a = [Hom::<P>::zero(); 4];
        for (k, out) in a.iter_mut().enumerate() {
            for j in 0..=p {
                out.add_scaled(self.hom(span - p + j), basis[k][j]);
            }
        }
        // Quotient rule: C(k) = (A(k) - sum_i binom(k,i) w(i) C(k-i)) / w.
        const BINOMIAL: [[f64; 4]; 4] = [
            [1.0, 0.0, 0.0, 0.0],
            [1.0, 1.0, 0.0, 0.0],
            [1.0, 2.0, 1.0, 0.0],
            [1.0, 3.0, 3.0, 1.0],
        ];
        let mut c = [P::ZERO; 4];
        for k in 0..4 {
            let mut v = a[k].p;
            for i in 1..=k {
                v = v - c[k - i] * (BINOMIAL[k][i] * a[i].w);
            }
            c[k] = v / a[0].w;
        }
        c
    }

    /// Closest point with explicit search effort.
    pub fn closest_point_with(&self, p: P, options: &SolveOptions) -> CurveProjection<P> {
        crate::project::nurbs_curve(self, p, options)
    }
}

impl NurbsCurve3 {
    /// Image under any invertible affine transform; parameters are unchanged.
    pub fn transformed(&self, t: &Transform, _tol: &Tol) -> Result<Self, GeomError> {
        self.mapped(|p| t.point(p))
    }
}

impl NurbsCurve2 {
    /// Image under an invertible 2-D affine map; parameters are unchanged.
    pub fn transformed(&self, m: &DAffine2, _tol: &Tol) -> Result<Self, GeomError> {
        self.mapped(|p| m.transform_point2(p))
    }
}

/// Bezier piece used by sampling: homogeneous points and parameter ends.
struct Piece<P> {
    a: f64,
    b: f64,
    c: Vec<Hom<P>>,
}

fn halve<P: Point>(piece: Piece<P>) -> (Piece<P>, Piece<P>) {
    let n = piece.c.len();
    let mut work = piece.c;
    let mut left = Vec::with_capacity(n);
    let mut right = vec![Hom::zero(); n];
    for level in 0..n {
        left.push(work[0]);
        right[n - 1 - level] = work[n - 1 - level];
        for i in 0..n - 1 - level {
            work[i] = Hom::lerp(work[i], work[i + 1], 0.5);
        }
    }
    let m = 0.5 * piece.a + 0.5 * piece.b;
    (
        Piece {
            a: piece.a,
            b: m,
            c: left,
        },
        Piece {
            a: m,
            b: piece.b,
            c: right,
        },
    )
}

/// Control-hull bound on the chord deviation, control-polygon bound on the
/// tangent turning, and chord length.
fn flatness<P: Point>(piece: &Piece<P>) -> (f64, f64, f64) {
    let pts: Vec<P> = piece.c.iter().map(|h| h.point()).collect();
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let deviation = pts
        .iter()
        .map(|&p| segment_distance(p, a, b))
        .fold(0.0, f64::max);
    let mut turn = 0.0;
    let mut last: Option<P> = None;
    for w in pts.windows(2) {
        let e = w[1] - w[0];
        if e.length() > 0.0 {
            if let Some(prev) = last {
                turn += angle_between(prev, e);
            }
            last = Some(e);
        }
    }
    (deviation, turn, (b - a).length())
}

impl<P: Point> ParamCurve for Nurbs<P> {
    type Pt = P;

    fn domain(&self) -> Interval {
        Interval {
            lo: self.knots[self.degree],
            hi: self.knots[self.points.len()],
        }
    }

    fn derivs(&self, t: f64) -> [P; 4] {
        let t = self.domain().clamp(t);
        self.derivs_in_span(t, self.span_of(t))
    }

    fn breaks(&self, range: Interval) -> Vec<f64> {
        let mut out = vec![range.lo];
        out.extend(
            knots::breaks(self.degree, &self.knots)
                .into_iter()
                .filter(|&k| k > range.lo && k < range.hi),
        );
        out.push(range.hi);
        out
    }

    fn closest_point(&self, p: P, _tol: &Tol) -> CurveProjection<P> {
        self.closest_point_with(p, &SolveOptions::default())
    }

    fn bounding_box(&self, range: Interval) -> Result<P::Bounds, GeomError> {
        check_range(range)?;
        let r = range.intersect(&self.domain());
        if r.is_empty() {
            return Err(GeomError::ParamOutOfRange(range.lo));
        }
        if r.lo == r.hi {
            return Ok(P::bounds([self.eval(r.lo)]));
        }
        Ok(P::bounds(self.sub_curve(r)?.points))
    }

    fn reversed(&self) -> Self {
        let mut s = self.spline();
        s.reverse();
        let mut out = self.rebuild(s);
        // Reverse the stored data directly to avoid re-weighting round-off.
        out.points = self.points.iter().rev().copied().collect();
        out.weights = self
            .weights
            .as_ref()
            .map(|w| w.iter().rev().copied().collect());
        out
    }

    fn reversed_param(&self, t: f64) -> f64 {
        let d = self.domain();
        d.lo + d.hi - t
    }

    fn to_nurbs(&self, range: Interval) -> Result<Self, GeomError> {
        self.sub_curve(range)
    }

    fn sample(&self, range: Interval, chord: f64, angle: f64, max_points: usize) -> Vec<f64> {
        let r = range.intersect(&self.domain());
        if check_range(r).is_err() {
            return Vec::new();
        }
        if r.lo == r.hi {
            return vec![r.lo, r.hi];
        }
        let pieces = self
            .spline()
            .sub(r.lo, r.hi)
            .bezier()
            .into_iter()
            .map(|mut s| {
                let (a, b) = s.domain();
                Piece {
                    a,
                    b,
                    c: s.lanes.swap_remove(0),
                }
            })
            .collect();
        refine(
            pieces,
            r,
            (chord, angle, max_points),
            |s| (s.a, s.b),
            flatness,
            halve,
        )
    }
}
