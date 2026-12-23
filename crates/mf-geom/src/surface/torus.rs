//! Ring tori.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mf_math::angle::normalize_positive;
use mf_math::{Aabb3, DVec3, Frame, Interval, Tol};
use serde::{Deserialize, Serialize};

use super::revolved::{
    angle_breaks, angle_in, expand_curve, longitudes, meridian, parallel, radial, revolve,
};
use super::{NurbsSurface, ParamSurface, SurfaceDerivs, arc_divisions};
use crate::curve::circle::{check_frame, positive};
use crate::curve::{Curve3, check_range, full_turn};
use crate::error::GeomError;
use crate::nurbs::arc::unit_arc;
use crate::project::SurfaceProjection;

/// Torus about frame `z`: tube of radius `minor` around a circle of radius
/// `major`. `u` is the angle about `z` from `x`; `v` the angle round the tube,
/// zero on the outer equator and increasing towards `z`. The normal points out
/// of the tube.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Data", into = "Data")]
pub struct Torus {
    frame: Frame,
    major: f64,
    minor: f64,
}

#[derive(Serialize, Deserialize)]
struct Data {
    frame: Frame,
    major: f64,
    minor: f64,
}

impl From<Torus> for Data {
    fn from(t: Torus) -> Self {
        Data {
            frame: t.frame,
            major: t.major,
            minor: t.minor,
        }
    }
}

impl TryFrom<Data> for Torus {
    type Error = GeomError;
    fn try_from(d: Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Torus::new(d.frame, d.major, d.minor)
    }
}

impl Torus {
    /// Ring torus with `major > minor > 0`.
    pub fn new(frame: Frame, major: f64, minor: f64) -> Result<Self, GeomError> {
        positive(major)?;
        positive(minor)?;
        if minor >= major {
            return Err(GeomError::InvalidDimension(
                "torus minor radius must be below the major radius",
            ));
        }
        Ok(Torus {
            frame,
            major,
            minor,
        })
    }

    /// Placement: `z` is the axis.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Radius of the tube centre circle.
    pub fn major(&self) -> f64 {
        self.major
    }

    /// Tube radius.
    pub fn minor(&self) -> f64 {
        self.minor
    }
}

impl ParamSurface for Torus {
    fn domain(&self) -> (Interval, Interval) {
        (full_turn(), full_turn())
    }

    fn period_u(&self) -> Option<f64> {
        Some(TAU)
    }

    fn period_v(&self) -> Option<f64> {
        Some(TAU)
    }

    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        let e = radial(&self.frame, u);
        let t = radial(&self.frame, u + FRAC_PI_2);
        let (s, c) = v.sin_cos();
        let z = self.frame.z;
        let rho = self.major + self.minor * c;
        SurfaceDerivs {
            p: self.frame.origin + e * rho + z * (self.minor * s),
            du: t * rho,
            dv: (z * c - e * s) * self.minor,
            duu: -e * rho,
            duv: -t * (self.minor * s),
            dvv: -(e * c + z * s) * self.minor,
        }
    }

    fn normal(&self, u: f64, v: f64) -> DVec3 {
        let (s, c) = v.sin_cos();
        radial(&self.frame, u) * c + self.frame.z * s
    }

    fn closest_point(&self, p: DVec3, _tol: &Tol) -> SurfaceProjection {
        let l = self.frame.point_to_local(p);
        let rho = l.x.hypot(l.y);
        let u = if rho == 0.0 {
            0.0
        } else {
            normalize_positive(l.y.atan2(l.x))
        };
        let q = rho - self.major;
        let v = if q == 0.0 && l.z == 0.0 {
            0.0
        } else {
            normalize_positive(l.z.atan2(q))
        };
        SurfaceProjection::new(u, v, self.eval(u, v), p)
    }

    fn bounding_box(&self, u_range: Interval, v_range: Interval) -> Result<Aabb3, GeomError> {
        check_range(u_range)?;
        check_range(v_range)?;
        let mut b = Aabb3::EMPTY;
        for v in [v_range.lo, v_range.hi] {
            expand_curve(
                &mut b,
                self.iso_curve_u(v),
                u_range,
                self.eval(u_range.lo, v),
            )?;
        }
        for u in [u_range.lo, u_range.hi] {
            expand_curve(
                &mut b,
                self.iso_curve_v(u),
                v_range,
                self.eval(u, v_range.lo),
            )?;
        }
        // Interior extremes of each world coordinate.
        for i in 0..3 {
            for a in longitudes(&self.frame, i) {
                let h = radial(&self.frame, a)[i];
                let base = self.frame.z[i].atan2(h);
                for v in [base, base + PI] {
                    if let (Some(u), Some(v)) = (angle_in(a, u_range), angle_in(v, v_range)) {
                        b.expand(self.eval(u, v));
                    }
                }
            }
        }
        Ok(b)
    }

    fn to_nurbs(&self, u_range: Interval, v_range: Interval) -> Result<NurbsSurface, GeomError> {
        check_range(v_range)?;
        let (knots, arc) = unit_arc(v_range.lo, v_range.hi)?;
        let profile: Vec<_> = arc
            .iter()
            .map(|&(c, s, w)| (self.major + self.minor * c, self.minor * s, w))
            .collect();
        revolve(&self.frame, u_range, 2, knots, &profile)
    }

    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        let (s, c) = v.sin_cos();
        parallel(&self.frame, self.major + self.minor * c, self.minor * s)
    }

    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        meridian(&self.frame, u, self.major, self.minor)
    }

    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        angle_breaks(range)
    }

    fn breaks_v(&self, range: Interval) -> Vec<f64> {
        angle_breaks(range)
    }

    fn sample_counts(&self, u: Interval, v: Interval, chord: f64, angle: f64) -> (usize, usize) {
        (
            arc_divisions(self.major + self.minor, u.length(), chord, angle),
            arc_divisions(self.minor, v.length(), chord, angle),
        )
    }
}
