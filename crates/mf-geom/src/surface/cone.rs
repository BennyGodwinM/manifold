//! Circular cones.

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_math::angle::normalize_positive;
use mf_math::{Aabb3, DVec3, Frame, Interval, Tol};
use serde::{Deserialize, Serialize};

use super::revolved::{angle_breaks, expand_curve, parallel, radial, revolve};
use super::{NurbsSurface, ParamSurface, SurfaceDerivs, arc_divisions};
use crate::curve::circle::check_frame;
use crate::curve::{Curve3, Line3, check_range, full_turn};
use crate::error::GeomError;
use crate::project::SurfaceProjection;

/// Cone about frame `z` with radius `radius + v tan(half_angle)` at height `v`;
/// `u` is the angle from frame `x`. A positive half angle widens upwards. The
/// natural domain is the single nappe ending at the apex, which is a degenerate
/// point. The normal is `cos(a) radial - sin(a) z`, also used at the apex.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Data", into = "Data")]
pub struct Cone {
    frame: Frame,
    radius: f64,
    half_angle: f64,
}

#[derive(Serialize, Deserialize)]
struct Data {
    frame: Frame,
    radius: f64,
    half_angle: f64,
}

impl From<Cone> for Data {
    fn from(c: Cone) -> Self {
        Data {
            frame: c.frame,
            radius: c.radius,
            half_angle: c.half_angle,
        }
    }
}

impl TryFrom<Data> for Cone {
    type Error = GeomError;
    fn try_from(d: Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Cone::new(d.frame, d.radius, d.half_angle)
    }
}

impl Cone {
    /// Cone with `radius >= 0` at `v = 0` and `0 < |half_angle| < π/2`.
    pub fn new(frame: Frame, radius: f64, half_angle: f64) -> Result<Self, GeomError> {
        if !(radius >= 0.0 && radius.is_finite()) {
            return Err(GeomError::InvalidDimension("cone radius must be >= 0"));
        }
        if !(half_angle != 0.0 && half_angle.abs() < FRAC_PI_2) {
            return Err(GeomError::InvalidDimension(
                "cone half angle must be non-zero and below a right angle",
            ));
        }
        Ok(Cone {
            frame,
            radius,
            half_angle,
        })
    }

    /// Placement: `z` is the axis.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Radius at `v = 0`.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// Half angle between axis and rulings.
    pub fn half_angle(&self) -> f64 {
        self.half_angle
    }

    /// Radius at height `v` (negative beyond the apex).
    pub fn radius_at(&self, v: f64) -> f64 {
        self.radius + v * self.half_angle.tan()
    }

    /// Height of the apex.
    pub fn apex_v(&self) -> f64 {
        -self.radius / self.half_angle.tan()
    }

    /// Parameter on [`ParamSurface::iso_curve_v`] (a line measured by slant
    /// length) of the point at height `v`: `v / cos(half_angle)`.
    pub fn iso_v_param(&self, v: f64) -> f64 {
        v / self.half_angle.cos()
    }
}

impl ParamSurface for Cone {
    fn domain(&self) -> (Interval, Interval) {
        let apex = self.apex_v();
        let v = if self.half_angle > 0.0 {
            Interval {
                lo: apex,
                hi: f64::INFINITY,
            }
        } else {
            Interval {
                lo: f64::NEG_INFINITY,
                hi: apex,
            }
        };
        (full_turn(), v)
    }

    fn period_u(&self) -> Option<f64> {
        Some(TAU)
    }

    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        let e = radial(&self.frame, u);
        let t = radial(&self.frame, u + FRAC_PI_2);
        let r = self.radius_at(v);
        let k = self.half_angle.tan();
        SurfaceDerivs {
            p: self.frame.origin + e * r + self.frame.z * v,
            du: t * r,
            dv: e * k + self.frame.z,
            duu: -e * r,
            duv: t * k,
            dvv: DVec3::ZERO,
        }
    }

    fn normal(&self, u: f64, v: f64) -> DVec3 {
        let (s, c) = self.half_angle.sin_cos();
        let n = radial(&self.frame, u) * c - self.frame.z * s;
        if self.radius_at(v) < 0.0 && !self.domain().1.contains_exact(v) {
            -n
        } else {
            n
        }
    }

    fn closest_point(&self, p: DVec3, _tol: &Tol) -> SurfaceProjection {
        let l = self.frame.point_to_local(p);
        let rho = l.x.hypot(l.y);
        let u = if rho == 0.0 {
            0.0
        } else {
            normalize_positive(l.y.atan2(l.x))
        };
        // Project on the ruling ray leaving the apex towards growing radius.
        let (s, c) = self.half_angle.sin_cos();
        let up = c * self.half_angle.signum();
        let along = (rho * s.abs() + (l.z - self.apex_v()) * up).max(0.0);
        let v = self.apex_v() + along * up;
        SurfaceProjection::new(u, v, self.eval(u, v), p)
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
            &[
                (self.radius_at(v.lo), v.lo, 1.0),
                (self.radius_at(v.hi), v.hi, 1.0),
            ],
        )
    }

    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        // At the apex rounding can leave a tiny radius; treat it as zero.
        if v == self.apex_v() {
            return Err(GeomError::Degenerate("iso curve collapses to the apex"));
        }
        parallel(&self.frame, self.radius_at(v), v)
    }

    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        let d = self.derivs(u, 0.0);
        Ok(Curve3::Line(Line3::new(d.p, d.dv)?))
    }

    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        angle_breaks(range)
    }

    fn breaks_v(&self, range: Interval) -> Vec<f64> {
        let apex = self.apex_v();
        if apex > range.lo && apex < range.hi {
            vec![range.lo, apex, range.hi]
        } else {
            vec![range.lo, range.hi]
        }
    }

    fn sample_counts(&self, u: Interval, v: Interval, chord: f64, angle: f64) -> (usize, usize) {
        let r = self.radius_at(v.lo).abs().max(self.radius_at(v.hi).abs());
        (arc_divisions(r, u.length(), chord, angle), 1)
    }
}
