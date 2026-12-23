//! Parametric curves in 3-D and in the 2-D parameter space of faces.

pub mod circle;
pub(crate) mod conic;
pub mod ellipse;
mod kinds;
pub mod line;
pub mod nurbs;

use std::f64::consts::TAU;

use mf_math::{Interval, Tol};

pub use circle::{Circle2, Circle3};
pub use ellipse::{Ellipse2, Ellipse3};
pub use kinds::{Curve2, Curve3};
pub use line::{Line, Line2, Line3};
pub use nurbs::{Nurbs, NurbsCurve2, NurbsCurve3};

use crate::error::GeomError;
use crate::point::Point;
use crate::project::CurveProjection;

/// Behaviour common to every curve.
///
/// Parameters outside a bounded (NURBS) domain are clamped to it; analytic
/// curves accept any finite parameter.
pub trait ParamCurve {
    /// `DVec2` or `DVec3`.
    type Pt: Point;

    /// Natural parameter interval (infinite for lines, one turn for conics).
    fn domain(&self) -> Interval;

    /// Parameter period, if the curve repeats.
    fn period(&self) -> Option<f64> {
        None
    }

    /// Point and first three derivatives at `t`: `[C, C', C'', C''']`.
    fn derivs(&self, t: f64) -> [Self::Pt; 4];

    /// Point at `t`.
    fn eval(&self, t: f64) -> Self::Pt {
        self.derivs(t)[0]
    }

    /// Parameter values strictly increasing from `range.lo` to `range.hi`
    /// between which the curve is smooth and turns by a modest amount. Used to
    /// seed quadrature and sampling.
    fn breaks(&self, range: Interval) -> Vec<f64> {
        vec![range.lo, range.hi]
    }

    /// Closest point of the whole curve to `p`.
    fn closest_point(&self, p: Self::Pt, tol: &Tol) -> CurveProjection<Self::Pt>;

    /// Parameter of `p` if it lies on the curve within `tol.linear`.
    /// Periodic curves return a value in `[0, period)`.
    fn param_of(&self, p: Self::Pt, tol: &Tol) -> Option<f64> {
        let r = self.closest_point(p, tol);
        (r.distance <= tol.linear).then_some(r.t)
    }

    /// Bounding box of the part over `range`.
    fn bounding_box(&self, range: Interval) -> Result<<Self::Pt as Point>::Bounds, GeomError>;

    /// The same point set traversed the other way; see
    /// [`ParamCurve::reversed_param`].
    fn reversed(&self) -> Self
    where
        Self: Sized;

    /// Parameter on [`ParamCurve::reversed`] of the point at `t` on `self`:
    /// `-t` for lines and conics, `lo + hi - t` for NURBS.
    fn reversed_param(&self, t: f64) -> f64 {
        -t
    }

    /// Exact NURBS form of the part over `range`.
    fn to_nurbs(&self, range: Interval) -> Result<Nurbs<Self::Pt>, GeomError>;

    /// Adaptive parameter list over `range` whose polyline deviates from the
    /// curve by at most `chord_tol` and turns by at most `angle_tol` per
    /// segment, unless `max_points` is reached first. Ends are included.
    /// Invalid limits (not positive, `max_points < 2`) yield just the ends; an
    /// empty or unbounded range yields an empty list.
    fn sample(
        &self,
        range: Interval,
        chord_tol: f64,
        angle_tol: f64,
        max_points: usize,
    ) -> Vec<f64>;

    /// Whether the curve repeats.
    fn is_periodic(&self) -> bool {
        self.period().is_some()
    }

    /// Whether the two ends of the natural domain meet within `tol.linear`
    /// (always true for periodic curves).
    fn is_closed(&self, tol: &Tol) -> bool {
        if self.is_periodic() {
            return true;
        }
        let d = self.domain();
        d.lo.is_finite()
            && d.hi.is_finite()
            && (self.eval(d.lo) - self.eval(d.hi)).length() <= tol.linear
    }

    /// Unit tangent in the direction of increasing `t`. Where the first
    /// derivative vanishes the first non-zero higher derivative is used; zero
    /// if all vanish.
    fn tangent(&self, t: f64) -> Self::Pt {
        let d = self.derivs(t);
        d[1].unit()
            .or_else(|| d[2].unit())
            .or_else(|| d[3].unit())
            .unwrap_or_default()
    }

    /// Curvature `1/radius` at `t`; signed in 2-D (positive turns left),
    /// non-negative in 3-D. `None` where the first derivative vanishes.
    fn curvature(&self, t: f64) -> Option<f64> {
        let d = self.derivs(t);
        let speed = d[1].length();
        (speed > 0.0).then(|| d[1].turn(d[2]) / (speed * speed * speed))
    }

    /// Arc length over `range`, to within about `tol.linear`.
    fn length(&self, range: Interval, tol: &Tol) -> Result<f64, GeomError> {
        crate::measure::arc_length(self, range, tol)
    }

    /// Parameter reached by going the arc length `s` from `start` (backwards
    /// for negative `s`).
    fn param_at_length(&self, start: f64, s: f64, tol: &Tol) -> Result<f64, GeomError> {
        crate::measure::param_at_length(self, start, s, tol)
    }
}

/// Checks that a range is non-empty and finite.
pub(crate) fn check_range(r: Interval) -> Result<(), GeomError> {
    if r.lo > r.hi {
        Err(GeomError::EmptyRange)
    } else if !(r.lo.is_finite() && r.hi.is_finite() && (r.hi - r.lo).is_finite()) {
        Err(GeomError::UnboundedRange)
    } else {
        Ok(())
    }
}

/// One full turn, the domain of conics.
pub(crate) fn full_turn() -> Interval {
    Interval { lo: 0.0, hi: TAU }
}
