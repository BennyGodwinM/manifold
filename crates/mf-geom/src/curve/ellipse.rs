//! Ellipses.

use mf_math::{DAffine2, DVec2, DVec3, Frame, Interval, Tol, Transform};
use serde::{Deserialize, Serialize};

use super::circle::{check_frame, positive};
use super::conic::Conic;
use super::{Curve2, Curve3, Nurbs, ParamCurve, full_turn};
use crate::error::GeomError;
use crate::project::CurveProjection;

fn check_radii(major: f64, minor: f64) -> Result<(), GeomError> {
    positive(major)?;
    positive(minor)?;
    if minor > major {
        return Err(GeomError::InvalidDimension(
            "minor radius exceeds the major radius",
        ));
    }
    Ok(())
}

/// Ellipse `origin + major cos t x + minor sin t y` in the XY plane of `frame`.
/// The parameter is the eccentric angle, not the polar angle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Ellipse3Data", into = "Ellipse3Data")]
pub struct Ellipse3 {
    frame: Frame,
    major: f64,
    minor: f64,
}

#[derive(Serialize, Deserialize)]
struct Ellipse3Data {
    frame: Frame,
    major: f64,
    minor: f64,
}

impl From<Ellipse3> for Ellipse3Data {
    fn from(e: Ellipse3) -> Self {
        Ellipse3Data {
            frame: e.frame,
            major: e.major,
            minor: e.minor,
        }
    }
}

impl TryFrom<Ellipse3Data> for Ellipse3 {
    type Error = GeomError;
    fn try_from(d: Ellipse3Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Ellipse3::new(d.frame, d.major, d.minor)
    }
}

/// Ellipse in face parameter space: `major` along `x_dir`; the eccentric angle
/// runs counter-clockwise unless `clockwise` is set.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Ellipse2Data", into = "Ellipse2Data")]
pub struct Ellipse2 {
    center: DVec2,
    x_dir: DVec2,
    major: f64,
    minor: f64,
    clockwise: bool,
}

#[derive(Serialize, Deserialize)]
struct Ellipse2Data {
    center: DVec2,
    x_dir: DVec2,
    major: f64,
    minor: f64,
    clockwise: bool,
}

impl From<Ellipse2> for Ellipse2Data {
    fn from(e: Ellipse2) -> Self {
        Ellipse2Data {
            center: e.center,
            x_dir: e.x_dir,
            major: e.major,
            minor: e.minor,
            clockwise: e.clockwise,
        }
    }
}

impl TryFrom<Ellipse2Data> for Ellipse2 {
    type Error = GeomError;
    fn try_from(d: Ellipse2Data) -> Result<Self, GeomError> {
        if (d.x_dir.length() - 1.0).abs() > Tol::default().angular {
            return Err(GeomError::InvalidVector("ellipse x direction must be unit"));
        }
        let mut e = Ellipse2::new(d.center, d.x_dir, d.major, d.minor, d.clockwise)?;
        e.x_dir = d.x_dir;
        Ok(e)
    }
}

impl Ellipse3 {
    /// Ellipse with `major >= minor > 0`.
    pub fn new(frame: Frame, major: f64, minor: f64) -> Result<Self, GeomError> {
        check_radii(major, minor)?;
        if !frame.origin.is_finite() {
            return Err(GeomError::InvalidVector("centre is not finite"));
        }
        Ok(Ellipse3 {
            frame,
            major,
            minor,
        })
    }

    /// Placement: centre, `x` along the major axis.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Major semi-axis.
    pub fn major(&self) -> f64 {
        self.major
    }

    /// Minor semi-axis.
    pub fn minor(&self) -> f64 {
        self.minor
    }

    pub(crate) fn conic(&self) -> Conic<DVec3> {
        Conic {
            center: self.frame.origin,
            ax: self.frame.x * self.major,
            ay: self.frame.y * self.minor,
        }
    }

    /// Image under `t` (always exact). See [`Curve3::transformed_param`].
    pub fn transformed(&self, t: &Transform, tol: &Tol) -> Result<Curve3, GeomError> {
        self.conic().transformed3(t, tol)
    }
}

impl Ellipse2 {
    /// Ellipse with `major >= minor > 0`; `x_dir` is normalised.
    pub fn new(
        center: DVec2,
        x_dir: DVec2,
        major: f64,
        minor: f64,
        clockwise: bool,
    ) -> Result<Self, GeomError> {
        check_radii(major, minor)?;
        let x_dir = x_dir
            .try_normalize()
            .ok_or(GeomError::InvalidVector("x direction is zero"))?;
        if !center.is_finite() {
            return Err(GeomError::InvalidVector("centre is not finite"));
        }
        Ok(Ellipse2 {
            center,
            x_dir,
            major,
            minor,
            clockwise,
        })
    }

    /// Centre.
    pub fn center(&self) -> DVec2 {
        self.center
    }

    /// Direction of the major axis.
    pub fn x_dir(&self) -> DVec2 {
        self.x_dir
    }

    /// Major semi-axis.
    pub fn major(&self) -> f64 {
        self.major
    }

    /// Minor semi-axis.
    pub fn minor(&self) -> f64 {
        self.minor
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
            ax: self.x_dir * self.major,
            ay: y * self.minor,
        }
    }

    /// Image under a 2-D affine map (always exact).
    pub fn transformed(&self, m: &DAffine2, tol: &Tol) -> Result<Curve2, GeomError> {
        self.conic().transformed2(m, tol)
    }
}

macro_rules! ellipse_curve {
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
        }
    };
}

ellipse_curve!(Ellipse3, DVec3, |e| Ellipse3 {
    frame: Frame {
        y: -e.frame.y,
        z: -e.frame.z,
        ..e.frame
    },
    ..*e
});
ellipse_curve!(Ellipse2, DVec2, |e| Ellipse2 {
    clockwise: !e.clockwise,
    ..*e
});
