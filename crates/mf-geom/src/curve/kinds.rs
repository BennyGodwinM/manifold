//! The closed sets of curve kinds.

use mf_math::{DAffine2, DVec2, DVec3, Interval, Tol, Transform};
use serde::{Deserialize, Serialize};

use super::conic::principal_axes;
use super::{
    Circle2, Circle3, Ellipse2, Ellipse3, Line2, Line3, Nurbs, NurbsCurve2, NurbsCurve3, ParamCurve,
};
use crate::error::GeomError;
use crate::project::CurveProjection;

/// Any 3-D curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Curve3 {
    /// Straight line.
    Line(Line3),
    /// Circle.
    Circle(Circle3),
    /// Ellipse.
    Ellipse(Ellipse3),
    /// NURBS curve.
    Nurbs(NurbsCurve3),
}

/// Any curve in face parameter space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Curve2 {
    /// Straight line.
    Line(Line2),
    /// Circle.
    Circle(Circle2),
    /// Ellipse.
    Ellipse(Ellipse2),
    /// NURBS curve.
    Nurbs(NurbsCurve2),
}

macro_rules! each {
    ($kind:ident, $s:expr, $c:ident => $body:expr) => {
        match $s {
            $kind::Line($c) => $body,
            $kind::Circle($c) => $body,
            $kind::Ellipse($c) => $body,
            $kind::Nurbs($c) => $body,
        }
    };
}

macro_rules! curve_enum {
    ($kind:ident, $pt:ty) => {
        impl ParamCurve for $kind {
            type Pt = $pt;

            fn domain(&self) -> Interval {
                each!($kind, self, c => c.domain())
            }
            fn period(&self) -> Option<f64> {
                each!($kind, self, c => c.period())
            }
            fn derivs(&self, t: f64) -> [$pt; 4] {
                each!($kind, self, c => c.derivs(t))
            }
            fn breaks(&self, range: Interval) -> Vec<f64> {
                each!($kind, self, c => c.breaks(range))
            }
            fn closest_point(&self, p: $pt, tol: &Tol) -> CurveProjection<$pt> {
                each!($kind, self, c => c.closest_point(p, tol))
            }
            fn bounding_box(
                &self,
                range: Interval,
            ) -> Result<<$pt as crate::point::Point>::Bounds, GeomError> {
                each!($kind, self, c => c.bounding_box(range))
            }
            fn reversed(&self) -> Self {
                match self {
                    $kind::Line(c) => $kind::Line(c.reversed()),
                    $kind::Circle(c) => $kind::Circle(c.reversed()),
                    $kind::Ellipse(c) => $kind::Ellipse(c.reversed()),
                    $kind::Nurbs(c) => $kind::Nurbs(c.reversed()),
                }
            }
            fn reversed_param(&self, t: f64) -> f64 {
                each!($kind, self, c => c.reversed_param(t))
            }
            fn to_nurbs(&self, range: Interval) -> Result<Nurbs<$pt>, GeomError> {
                each!($kind, self, c => c.to_nurbs(range))
            }
            fn sample(&self, range: Interval, chord: f64, angle: f64, max: usize) -> Vec<f64> {
                each!($kind, self, c => c.sample(range, chord, angle, max))
            }
            fn length(&self, range: Interval, tol: &Tol) -> Result<f64, GeomError> {
                each!($kind, self, c => c.length(range, tol))
            }
            fn param_at_length(&self, start: f64, s: f64, tol: &Tol) -> Result<f64, GeomError> {
                each!($kind, self, c => c.param_at_length(start, s, tol))
            }
        }
    };
}

curve_enum!(Curve3, DVec3);
curve_enum!(Curve2, DVec2);

impl Curve3 {
    /// Image under an invertible affine transform (always exact). Parameters
    /// move as given by [`Curve3::transformed_param`].
    pub fn transformed(&self, t: &Transform, tol: &Tol) -> Result<Curve3, GeomError> {
        match self {
            Curve3::Line(c) => c.transformed(t, tol).map(Curve3::Line),
            Curve3::Circle(c) => c.transformed(t, tol),
            Curve3::Ellipse(c) => c.transformed(t, tol),
            Curve3::Nurbs(c) => c.transformed(t, tol).map(Curve3::Nurbs),
        }
    }

    /// Parameter on `self.transformed(tr, tol)` of the image of the point at
    /// `t`: scaled for lines, shifted for conics under non-uniform scale,
    /// unchanged otherwise.
    pub fn transformed_param(&self, t: f64, tr: &Transform, tol: &Tol) -> f64 {
        let conic = match self {
            Curve3::Line(c) => return t * tr.vector(c.direction()).length(),
            Curve3::Circle(c) => c.conic(),
            Curve3::Ellipse(c) => c.conic(),
            Curve3::Nurbs(_) => return t,
        };
        t - principal_axes(tr.vector(conic.ax), tr.vector(conic.ay), tol).0
    }
}

impl Curve2 {
    /// Image under an invertible 2-D affine map (always exact). Parameters move
    /// as given by [`Curve2::transformed_param`].
    pub fn transformed(&self, m: &DAffine2, tol: &Tol) -> Result<Curve2, GeomError> {
        match self {
            Curve2::Line(c) => c.transformed(m, tol).map(Curve2::Line),
            Curve2::Circle(c) => c.transformed(m, tol),
            Curve2::Ellipse(c) => c.transformed(m, tol),
            Curve2::Nurbs(c) => c.transformed(m, tol).map(Curve2::Nurbs),
        }
    }

    /// Parameter on `self.transformed(m, tol)` of the image of the point at `t`.
    pub fn transformed_param(&self, t: f64, m: &DAffine2, tol: &Tol) -> f64 {
        let conic = match self {
            Curve2::Line(c) => return t * m.transform_vector2(c.direction()).length(),
            Curve2::Circle(c) => c.conic(),
            Curve2::Ellipse(c) => c.conic(),
            Curve2::Nurbs(_) => return t,
        };
        let (u, v) = (m.transform_vector2(conic.ax), m.transform_vector2(conic.ay));
        t - principal_axes(u, v, tol).0
    }
}
