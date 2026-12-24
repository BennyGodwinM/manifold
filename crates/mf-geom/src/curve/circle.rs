//! Circles.

use mf_math::{DAffine2, DVec2, Frame, Interval, Tol, Transform};
use serde::{Deserialize, Serialize};

use super::conic::Conic;
use super::{Curve2, Curve3, Ellipse2, Ellipse3, Nurbs, ParamCurve, check_range, full_turn};
use crate::error::GeomError;
use crate::project::CurveProjection;
use crate::reasons::Reason;

/// Circle of `radius` in the XY plane of `frame`, centred at its origin. The
/// parameter is the angle from frame `x` towards frame `y`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Circle3Data", into = "Circle3Data")]
pub struct Circle3 {
    frame: Frame,
    radius: f64,
}

#[derive(Serialize, Deserialize)]
struct Circle3Data {
    frame: Frame,
    radius: f64,
}

impl From<Circle3> for Circle3Data {
    fn from(c: Circle3) -> Self {
        Circle3Data {
            frame: c.frame,
            radius: c.radius,
        }
    }
}

impl TryFrom<Circle3Data> for Circle3 {
    type Error = GeomError;
    fn try_from(d: Circle3Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Circle3::new(d.frame, d.radius)
    }
}

/// Circle in face parameter space. The parameter is the angle from `x_dir`,
/// counter-clockwise, or clockwise if `clockwise` is set.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Circle2Data", into = "Circle2Data")]
pub struct Circle2 {
    center: DVec2,
    x_dir: DVec2,
    radius: f64,
    clockwise: bool,
}

#[derive(Serialize, Deserialize)]
struct Circle2Data {
    center: DVec2,
    x_dir: DVec2,
    radius: f64,
    clockwise: bool,
}

impl From<Circle2> for Circle2Data {
    fn from(c: Circle2) -> Self {
        Circle2Data {
            center: c.center,
            x_dir: c.x_dir,
            radius: c.radius,
            clockwise: c.clockwise,
        }
    }
}

impl TryFrom<Circle2Data> for Circle2 {
    type Error = GeomError;
    fn try_from(d: Circle2Data) -> Result<Self, GeomError> {
        if (d.x_dir.length() - 1.0).abs() > Tol::default().angular {
            return Err(GeomError::InvalidVector(Reason::DirectionNotUnit));
        }
        let mut c = Circle2::new(d.center, d.x_dir, d.radius, d.clockwise)?;
        c.x_dir = d.x_dir;
        Ok(c)
    }
}

/// Rejects loaded frames whose axes are not a right-handed orthonormal triad
/// within the default angular tolerance.
pub(crate) fn check_frame(f: &Frame) -> Result<(), GeomError> {
    let limit = Tol::default().angular;
    let unit = [f.x, f.y, f.z]
        .iter()
        .all(|a| (a.length() - 1.0).abs() <= limit);
    let square = f.x.dot(f.y).abs() <= limit && f.x.cross(f.y).distance(f.z) <= limit;
    if unit && square && f.origin.is_finite() {
        Ok(())
    } else {
        Err(GeomError::InvalidVector(Reason::FrameNotOrthonormal))
    }
}

pub(crate) fn positive(r: f64) -> Result<(), GeomError> {
    if r > 0.0 && r.is_finite() {
        Ok(())
    } else {
        Err(GeomError::InvalidDimension(Reason::RadiusNotPositive))
    }
}

impl Circle3 {
    /// Circle with a positive radius.
    pub fn new(frame: Frame, radius: f64) -> Result<Self, GeomError> {
        positive(radius)?;
        if !frame.origin.is_finite() {
            return Err(GeomError::InvalidVector(Reason::PointNotFinite));
        }
        Ok(Circle3 { frame, radius })
    }

    /// Placement: centre and axes.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Radius.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    pub(crate) fn conic(&self) -> Conic<mf_math::DVec3> {
        Conic {
            center: self.frame.origin,
            ax: self.frame.x * self.radius,
            ay: self.frame.y * self.radius,
        }
    }

    /// Image under `t`. Similarity transforms (mirrors included) give a circle
    /// with unchanged parameters. A non-uniform transform gives a circle or an
    /// ellipse whose parameter is shifted: see [`Curve3::transformed_param`].
    pub fn transformed(&self, t: &Transform, tol: &Tol) -> Result<Curve3, GeomError> {
        self.conic().transformed3(t, tol)
    }
}

impl Circle2 {
    /// Circle with a positive radius; `x_dir` is normalised.
    pub fn new(
        center: DVec2,
        x_dir: DVec2,
        radius: f64,
        clockwise: bool,
    ) -> Result<Self, GeomError> {
        positive(radius)?;
        let x_dir = x_dir
            .try_normalize()
            .ok_or(GeomError::InvalidVector(Reason::DirectionZero))?;
        if !center.is_finite() {
            return Err(GeomError::InvalidVector(Reason::PointNotFinite));
        }
        Ok(Circle2 {
            center,
            x_dir,
            radius,
            clockwise,
        })
    }

    /// Centre.
    pub fn center(&self) -> DVec2 {
        self.center
    }

    /// Direction of parameter zero.
    pub fn x_dir(&self) -> DVec2 {
        self.x_dir
    }

    /// Radius.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// Whether increasing parameter turns clockwise.
    pub fn clockwise(&self) -> bool {
        self.clockwise
    }

    pub(crate) fn conic(&self) -> Conic<DVec2> {
        let y = if self.clockwise {
            -self.x_dir.perp()
        } else {
            self.x_dir.perp()
        };
        Conic {
            center: self.center,
            ax: self.x_dir * self.radius,
            ay: y * self.radius,
        }
    }

    /// Image under a 2-D affine map; see [`Circle3::transformed`].
    pub fn transformed(&self, m: &DAffine2, tol: &Tol) -> Result<Curve2, GeomError> {
        self.conic().transformed2(m, tol)
    }
}

impl Conic<mf_math::DVec3> {
    pub(crate) fn transformed3(&self, t: &Transform, tol: &Tol) -> Result<Curve3, GeomError> {
        let (u, v) = (t.vector(self.ax), t.vector(self.ay));
        let (_, major, minor) = super::conic::principal_axes(u, v, tol);
        let (a, b) = (major.length(), minor.length());
        let origin = t.point(self.center);
        let z = major.cross(minor);
        let frame = Frame::from_origin_zx(origin, z, major, tol)?;
        if (a - b).abs() <= tol.linear {
            Ok(Curve3::Circle(Circle3::new(frame, a)?))
        } else {
            Ok(Curve3::Ellipse(Ellipse3::new(frame, a, b)?))
        }
    }
}

impl Conic<DVec2> {
    pub(crate) fn transformed2(&self, m: &DAffine2, tol: &Tol) -> Result<Curve2, GeomError> {
        let (u, v) = (m.transform_vector2(self.ax), m.transform_vector2(self.ay));
        let (_, major, minor) = super::conic::principal_axes(u, v, tol);
        let (a, b) = (major.length(), minor.length());
        let center = m.transform_point2(self.center);
        let clockwise = major.perp_dot(minor) < 0.0;
        if (a - b).abs() <= tol.linear {
            Ok(Curve2::Circle(Circle2::new(center, major, a, clockwise)?))
        } else {
            Ok(Curve2::Ellipse(Ellipse2::new(
                center, major, a, b, clockwise,
            )?))
        }
    }
}

macro_rules! circle_curve {
    ($name:ident, $pt:ty, $reverse:expr) => {
        impl ParamCurve for $name {
            type Pt = $pt;

            fn domain(&self) -> Interval {
                full_turn()
            }

            fn period(&self) -> Option<f64> {
                Some(std::f64::consts::TAU)
            }

            fn derivs(&self, t: f64) -> [$pt; 4] {
                self.conic().derivs(t)
            }

            fn breaks(&self, range: Interval) -> Vec<f64> {
                self.conic().breaks(range)
            }

            fn closest_point(&self, p: $pt, _tol: &Tol) -> CurveProjection<$pt> {
                self.conic().closest(p)
            }

            fn bounding_box(
                &self,
                range: Interval,
            ) -> Result<<$pt as crate::point::Point>::Bounds, GeomError> {
                self.conic().bounds(range)
            }

            fn reversed(&self) -> Self {
                let reverse: fn(&Self) -> Self = $reverse;
                reverse(self)
            }

            fn to_nurbs(&self, range: Interval) -> Result<Nurbs<$pt>, GeomError> {
                self.conic().to_nurbs(range)
            }

            fn sample(&self, range: Interval, chord: f64, angle: f64, max: usize) -> Vec<f64> {
                self.conic().sample(range, chord, angle, max)
            }

            fn length(&self, range: Interval, _tol: &Tol) -> Result<f64, GeomError> {
                check_range(range)?;
                Ok(self.radius * (range.hi - range.lo))
            }

            fn param_at_length(&self, start: f64, s: f64, _tol: &Tol) -> Result<f64, GeomError> {
                Ok(start + s / self.radius)
            }
        }
    };
}

circle_curve!(Circle3, mf_math::DVec3, |c| Circle3 {
    frame: Frame {
        y: -c.frame.y,
        z: -c.frame.z,
        ..c.frame
    },
    radius: c.radius,
});
circle_curve!(Circle2, DVec2, |c| Circle2 {
    clockwise: !c.clockwise,
    ..*c
});
