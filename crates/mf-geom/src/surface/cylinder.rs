//! Circular cylinders.

use std::f64::consts::TAU;

use mf_math::angle::normalize_positive;
use mf_math::{Aabb3, DVec3, Frame, Interval, Tol};
use serde::{Deserialize, Serialize};

use super::revolved::{angle_breaks, expand_curve, parallel, radial, revolve};
use super::{NurbsSurface, ParamSurface, SurfaceDerivs, arc_divisions};
use crate::curve::circle::{check_frame, positive};
use crate::curve::{Curve3, Line3, check_range, full_turn};
use crate::error::GeomError;
use crate::project::SurfaceProjection;

/// Cylinder of `radius` about frame `z`: `u` is the angle from frame `x`, `v`
/// the height. The normal points away from the axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Data", into = "Data")]
pub struct Cylinder {
    frame: Frame,
    radius: f64,
}

#[derive(Serialize, Deserialize)]
struct Data {
    frame: Frame,
    radius: f64,
}

impl From<Cylinder> for Data {
    fn from(c: Cylinder) -> Self {
        Data {
            frame: c.frame,
            radius: c.radius,
        }
    }
}

impl TryFrom<Data> for Cylinder {
    type Error = GeomError;
    fn try_from(d: Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Cylinder::new(d.frame, d.radius)
    }
}

impl Cylinder {
    /// Cylinder with a positive radius.
    pub fn new(frame: Frame, radius: f64) -> Result<Self, GeomError> {
        positive(radius)?;
        Ok(Cylinder { frame, radius })
    }

    /// Placement: `z` is the axis.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Radius.
    pub fn radius(&self) -> f64 {
        self.radius
    }
}

impl ParamSurface for Cylinder {
    fn domain(&self) -> (Interval, Interval) {
        (
            full_turn(),
            Interval {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            },
        )
    }

    fn period_u(&self) -> Option<f64> {
        Some(TAU)
    }

    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        let e = radial(&self.frame, u) * self.radius;
        let t = radial(&self.frame, u + std::f64::consts::FRAC_PI_2) * self.radius;
        SurfaceDerivs {
            p: self.frame.origin + e + self.frame.z * v,
            du: t,
            dv: self.frame.z,
            duu: -e,
            ..Default::default()
        }
    }

    fn normal(&self, u: f64, _v: f64) -> DVec3 {
        radial(&self.frame, u)
    }

    fn closest_point(&self, p: DVec3, _tol: &Tol) -> SurfaceProjection {
        let l = self.frame.point_to_local(p);
        let u = if l.x == 0.0 && l.y == 0.0 {
            0.0
        } else {
            normalize_positive(l.y.atan2(l.x))
        };
        SurfaceProjection::new(u, l.z, self.eval(u, l.z), p)
    }

    fn bounding_box(&self, u_range: Interval, v_range: Interval) -> Result<Aabb3, GeomError> {
        check_range(u_range)?;
        check_range(v_range)?;
        let mut b = Aabb3::EMPTY;
        for v in [v_range.lo, v_range.hi] {
            expand_curve(&mut b, self.iso_curve_u(v), u_range, self.eval(0.0, v))?;
        }
        Ok(b)
    }

    fn to_nurbs(&self, u_range: Interval, v_range: Interval) -> Result<NurbsSurface, GeomError> {
        check_range(v_range)?;
        let v = v_range;
        revolve(
            &self.frame,
            u_range,
            1,
            vec![v.lo, v.lo, v.hi, v.hi],
            &[(self.radius, v.lo, 1.0), (self.radius, v.hi, 1.0)],
        )
    }

    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        parallel(&self.frame, self.radius, v)
    }

    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        Ok(Curve3::Line(Line3::new(self.eval(u, 0.0), self.frame.z)?))
    }

    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        angle_breaks(range)
    }

    fn sample_counts(&self, u: Interval, _v: Interval, chord: f64, angle: f64) -> (usize, usize) {
        (arc_divisions(self.radius, u.length(), chord, angle), 1)
    }
}
