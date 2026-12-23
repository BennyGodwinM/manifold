//! Planes.

use mf_math::{Aabb3, DVec3, Frame, Interval, Tol};
use serde::{Deserialize, Serialize};

use super::{NurbsSurface, ParamSurface, SurfaceDerivs};
use crate::curve::circle::check_frame;
use crate::curve::{Curve3, Line3, check_range};
use crate::error::GeomError;
use crate::project::SurfaceProjection;

/// Plane `origin + u x + v y`; the normal is frame `z`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Data", into = "Data")]
pub struct Plane {
    frame: Frame,
}

#[derive(Serialize, Deserialize)]
struct Data {
    frame: Frame,
}

impl From<Plane> for Data {
    fn from(p: Plane) -> Self {
        Data { frame: p.frame }
    }
}

impl TryFrom<Data> for Plane {
    type Error = GeomError;
    fn try_from(d: Data) -> Result<Self, GeomError> {
        check_frame(&d.frame)?;
        Ok(Plane::new(d.frame))
    }
}

impl Plane {
    /// Plane in the XY plane of `frame`.
    pub fn new(frame: Frame) -> Self {
        Plane { frame }
    }

    /// Placement.
    pub fn frame(&self) -> Frame {
        self.frame
    }
}

const ALL: Interval = Interval {
    lo: f64::NEG_INFINITY,
    hi: f64::INFINITY,
};

impl ParamSurface for Plane {
    fn domain(&self) -> (Interval, Interval) {
        (ALL, ALL)
    }

    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        SurfaceDerivs {
            p: self.frame.origin + self.frame.x * u + self.frame.y * v,
            du: self.frame.x,
            dv: self.frame.y,
            ..Default::default()
        }
    }

    fn normal(&self, _u: f64, _v: f64) -> DVec3 {
        self.frame.z
    }

    fn closest_point(&self, p: DVec3, _tol: &Tol) -> SurfaceProjection {
        let l = self.frame.point_to_local(p);
        SurfaceProjection::new(l.x, l.y, self.eval(l.x, l.y), p)
    }

    fn bounding_box(&self, u_range: Interval, v_range: Interval) -> Result<Aabb3, GeomError> {
        check_range(u_range)?;
        check_range(v_range)?;
        Ok(Aabb3::from_points(
            [u_range.lo, u_range.hi]
                .into_iter()
                .flat_map(|u| [self.eval(u, v_range.lo), self.eval(u, v_range.hi)]),
        ))
    }

    fn to_nurbs(&self, u_range: Interval, v_range: Interval) -> Result<NurbsSurface, GeomError> {
        check_range(u_range)?;
        check_range(v_range)?;
        let (u, v) = (u_range, v_range);
        NurbsSurface::new(
            (1, 1),
            vec![u.lo, u.lo, u.hi, u.hi],
            vec![v.lo, v.lo, v.hi, v.hi],
            vec![
                self.eval(u.lo, v.lo),
                self.eval(u.lo, v.hi),
                self.eval(u.hi, v.lo),
                self.eval(u.hi, v.hi),
            ],
            None,
        )
    }

    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        Ok(Curve3::Line(Line3::new(self.eval(0.0, v), self.frame.x)?))
    }

    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        Ok(Curve3::Line(Line3::new(self.eval(u, 0.0), self.frame.y)?))
    }

    fn sample_counts(&self, _u: Interval, _v: Interval, _c: f64, _a: f64) -> (usize, usize) {
        (1, 1)
    }
}
