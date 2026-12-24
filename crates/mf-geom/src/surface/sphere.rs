//! Spheres.

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_math::angle::normalize_positive;
use mf_math::{Aabb3, DVec3, Frame, Interval, Tol};
use serde::{Deserialize, Serialize};

use super::revolved::{angle_breaks, angle_in, expand_curve, meridian, parallel, radial, revolve};
use super::{NurbsSurface, ParamSurface, SurfaceDerivs, arc_divisions};
use crate::curve::circle::{check_frame, positive};
use crate::curve::{Curve3, check_range, full_turn};
use crate::error::GeomError;
use crate::nurbs::arc::unit_arc;
use crate::project::SurfaceProjection;
use crate::reasons::Reason;

/// Sphere about the frame origin: `u` is longitude from frame `x`, `v` latitude
/// in `[-π/2, π/2]` towards frame `z`. The normal is outward everywhere,
/// including the poles.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Data", into = "Data")]
pub struct Sphere {
    frame: Frame,
    radius: f64,
}

#[derive(Serialize, Deserialize)]
struct Data {
    frame: Frame,
    radius: f64,
}

impl From<Sphere> for Data {
    fn from(s: Sphere) -> Self {
        Data {
            frame: s.frame,
            radius: s.radius,
        }
    }
}

impl TryFrom<Data> for Sphere {
    type Error = GeomError;
    fn try_from(d: Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Sphere::new(d.frame, d.radius)
    }
}

const LATITUDE: Interval = Interval {
    lo: -FRAC_PI_2,
    hi: FRAC_PI_2,
};

impl Sphere {
    /// Sphere with a positive radius.
    pub fn new(frame: Frame, radius: f64) -> Result<Self, GeomError> {
        positive(radius)?;
        Ok(Sphere { frame, radius })
    }

    /// Placement: centre and polar axis `z`.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Radius.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    fn outward(&self, u: f64, v: f64) -> DVec3 {
        let (s, c) = v.sin_cos();
        radial(&self.frame, u) * c + self.frame.z * s
    }
}

impl ParamSurface for Sphere {
    fn domain(&self) -> (Interval, Interval) {
        (full_turn(), LATITUDE)
    }

    fn period_u(&self) -> Option<f64> {
        Some(TAU)
    }

    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        let r = self.radius;
        let e = radial(&self.frame, u);
        let t = radial(&self.frame, u + FRAC_PI_2);
        let (s, c) = v.sin_cos();
        let z = self.frame.z;
        SurfaceDerivs {
            p: self.frame.origin + (e * c + z * s) * r,
            du: t * (r * c),
            dv: (z * c - e * s) * r,
            duu: -e * (r * c),
            duv: -t * (r * s),
            dvv: -(e * c + z * s) * r,
        }
    }

    fn normal(&self, u: f64, v: f64) -> DVec3 {
        self.outward(u, v)
    }

    fn closest_point(&self, p: DVec3, _tol: &Tol) -> SurfaceProjection {
        let l = self.frame.point_to_local(p);
        let rho = l.x.hypot(l.y);
        let u = if rho == 0.0 {
            0.0
        } else {
            normalize_positive(l.y.atan2(l.x))
        };
        let v = if rho == 0.0 && l.z == 0.0 {
            0.0
        } else {
            l.z.atan2(rho)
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
        for u in [u_range.lo, u_range.hi.min(u_range.lo + TAU)] {
            expand_curve(
                &mut b,
                self.iso_curve_v(u),
                v_range,
                self.eval(u, v_range.lo),
            )?;
        }
        // Interior extremes: where the normal is parallel to a world axis.
        for i in 0..3 {
            let mut axis = DVec3::ZERO;
            axis[i] = 1.0;
            for sign in [1.0, -1.0] {
                let l = self.frame.vector_to_local(axis * sign);
                let v = l.z.clamp(-1.0, 1.0).asin();
                if v_range.contains_exact(v)
                    && let Some(u) = angle_in(l.y.atan2(l.x), u_range)
                {
                    b.expand(self.eval(u, v));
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
            .map(|&(c, s, w)| (self.radius * c, self.radius * s, w))
            .collect();
        revolve(&self.frame, u_range, 2, knots, &profile)
    }

    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        if v.abs() == FRAC_PI_2 {
            return Err(GeomError::Degenerate(Reason::IsoAtPole));
        }
        let (s, c) = v.sin_cos();
        parallel(&self.frame, self.radius * c, self.radius * s)
    }

    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        meridian(&self.frame, u, 0.0, self.radius)
    }

    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        angle_breaks(range)
    }

    fn breaks_v(&self, range: Interval) -> Vec<f64> {
        angle_breaks(range)
    }

    fn sample_counts(&self, u: Interval, v: Interval, chord: f64, angle: f64) -> (usize, usize) {
        (
            arc_divisions(self.radius, u.length(), chord, angle),
            arc_divisions(self.radius, v.length(), chord, angle),
        )
    }
}
