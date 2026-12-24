//! Infinite straight lines.

use mf_math::{DAffine2, DVec2, DVec3, Interval, Tol, Transform};
use serde::{Deserialize, Serialize};

use super::{Nurbs, ParamCurve, check_range};
use crate::error::GeomError;
use crate::point::Point;
use crate::project::CurveProjection;
use crate::reasons::Reason;

/// Line `origin + t * direction` with unit direction, so `t` is distance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "LineData<P>", into = "LineData<P>")]
#[serde(bound(serialize = "P: Point", deserialize = "P: Point"))]
pub struct Line<P: Point> {
    origin: P,
    direction: P,
}

/// 3-D line.
pub type Line3 = Line<DVec3>;
/// Line in face parameter space.
pub type Line2 = Line<DVec2>;

#[derive(Serialize, Deserialize)]
#[serde(bound(serialize = "P: Point", deserialize = "P: Point"))]
struct LineData<P: Point> {
    origin: P,
    direction: P,
}

impl<P: Point> From<Line<P>> for LineData<P> {
    fn from(l: Line<P>) -> Self {
        LineData {
            origin: l.origin,
            direction: l.direction,
        }
    }
}

impl<P: Point> TryFrom<LineData<P>> for Line<P> {
    type Error = GeomError;
    fn try_from(d: LineData<P>) -> Result<Self, GeomError> {
        let unit = (d.direction.length() - 1.0).abs() <= Tol::default().angular;
        if !unit || !d.origin.is_finite() {
            return Err(GeomError::InvalidVector(Reason::DirectionNotUnit));
        }
        Ok(Line {
            origin: d.origin,
            direction: d.direction,
        })
    }
}

impl<P: Point> Line<P> {
    /// Line through `origin` along `direction` (normalised here).
    pub fn new(origin: P, direction: P) -> Result<Self, GeomError> {
        let direction = direction
            .unit()
            .ok_or(GeomError::InvalidVector(Reason::DirectionZero))?;
        if !origin.is_finite() {
            return Err(GeomError::InvalidVector(Reason::PointNotFinite));
        }
        Ok(Line { origin, direction })
    }

    /// Line from `a` towards `b`; `t = 0` at `a` and `t = |b - a|` at `b`.
    pub fn through(a: P, b: P) -> Result<Self, GeomError> {
        Self::new(a, b - a)
    }

    /// Point at `t = 0`.
    pub fn origin(&self) -> P {
        self.origin
    }

    /// Unit direction of increasing `t`.
    pub fn direction(&self) -> P {
        self.direction
    }

    /// Image of the line under an affine point map; returns the line and the
    /// factor by which parameters scale.
    fn mapped(&self, point: P, vector: P) -> Result<(Self, f64), GeomError> {
        Ok((Line::new(point, vector)?, vector.length()))
    }
}

impl Line3 {
    /// Image under any invertible affine transform (always exact). A parameter
    /// `t` maps to `t * |M direction|`.
    pub fn transformed(&self, t: &Transform, _tol: &Tol) -> Result<Self, GeomError> {
        Ok(self
            .mapped(t.point(self.origin), t.vector(self.direction))?
            .0)
    }
}

impl Line2 {
    /// Image under an invertible 2-D affine map (always exact).
    pub fn transformed(&self, m: &DAffine2, _tol: &Tol) -> Result<Self, GeomError> {
        Ok(self
            .mapped(
                m.transform_point2(self.origin),
                m.transform_vector2(self.direction),
            )?
            .0)
    }
}

impl<P: Point> ParamCurve for Line<P> {
    type Pt = P;

    fn domain(&self) -> Interval {
        Interval {
            lo: f64::NEG_INFINITY,
            hi: f64::INFINITY,
        }
    }

    fn derivs(&self, t: f64) -> [P; 4] {
        [
            self.origin + self.direction * t,
            self.direction,
            P::ZERO,
            P::ZERO,
        ]
    }

    fn closest_point(&self, p: P, _tol: &Tol) -> CurveProjection<P> {
        let t = (p - self.origin).dot(self.direction);
        CurveProjection::new(t, self.eval(t), p)
    }

    fn bounding_box(&self, range: Interval) -> Result<P::Bounds, GeomError> {
        check_range(range)?;
        Ok(P::bounds([self.eval(range.lo), self.eval(range.hi)]))
    }

    fn reversed(&self) -> Self {
        Line {
            origin: self.origin,
            direction: -self.direction,
        }
    }

    fn to_nurbs(&self, range: Interval) -> Result<Nurbs<P>, GeomError> {
        check_range(range)?;
        if range.lo >= range.hi {
            return Err(GeomError::EmptyRange);
        }
        Nurbs::new(
            1,
            vec![range.lo, range.lo, range.hi, range.hi],
            vec![self.eval(range.lo), self.eval(range.hi)],
            None,
        )
    }

    fn sample(&self, range: Interval, _chord: f64, _angle: f64, _max: usize) -> Vec<f64> {
        match check_range(range) {
            Ok(()) => vec![range.lo, range.hi],
            Err(_) => Vec::new(),
        }
    }

    fn length(&self, range: Interval, _tol: &Tol) -> Result<f64, GeomError> {
        check_range(range)?;
        Ok(range.hi - range.lo)
    }

    fn param_at_length(&self, start: f64, s: f64, _tol: &Tol) -> Result<f64, GeomError> {
        Ok(start + s)
    }
}
