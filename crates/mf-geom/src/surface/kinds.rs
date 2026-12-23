//! The closed set of surface kinds and their transforms.

use mf_math::{Aabb3, DVec3, Frame, Interval, Tol, Transform};
use serde::{Deserialize, Serialize};

use super::{Cone, Cylinder, NurbsSurface, ParamSurface, Plane, Sphere, SurfaceDerivs, Torus};
use crate::curve::Curve3;
use crate::error::GeomError;
use crate::nurbs::arc::arc_angle_to_param;
use crate::project::SurfaceProjection;

/// Any surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Surface {
    /// Plane.
    Plane(Plane),
    /// Circular cylinder.
    Cylinder(Cylinder),
    /// Circular cone.
    Cone(Cone),
    /// Sphere.
    Sphere(Sphere),
    /// Ring torus.
    Torus(Torus),
    /// NURBS surface.
    Nurbs(NurbsSurface),
}

macro_rules! each {
    ($s:expr, $c:ident => $body:expr) => {
        match $s {
            Surface::Plane($c) => $body,
            Surface::Cylinder($c) => $body,
            Surface::Cone($c) => $body,
            Surface::Sphere($c) => $body,
            Surface::Torus($c) => $body,
            Surface::Nurbs($c) => $body,
        }
    };
}

impl ParamSurface for Surface {
    fn domain(&self) -> (Interval, Interval) {
        each!(self, s => s.domain())
    }
    fn period_u(&self) -> Option<f64> {
        each!(self, s => s.period_u())
    }
    fn period_v(&self) -> Option<f64> {
        each!(self, s => s.period_v())
    }
    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        each!(self, s => s.derivs(u, v))
    }
    fn normal(&self, u: f64, v: f64) -> DVec3 {
        each!(self, s => s.normal(u, v))
    }
    fn closest_point(&self, p: DVec3, tol: &Tol) -> SurfaceProjection {
        each!(self, s => s.closest_point(p, tol))
    }
    fn bounding_box(&self, u: Interval, v: Interval) -> Result<Aabb3, GeomError> {
        each!(self, s => s.bounding_box(u, v))
    }
    fn to_nurbs(&self, u: Interval, v: Interval) -> Result<NurbsSurface, GeomError> {
        each!(self, s => s.to_nurbs(u, v))
    }
    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        each!(self, s => s.iso_curve_u(v))
    }
    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        each!(self, s => s.iso_curve_v(u))
    }
    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        each!(self, s => s.breaks_u(range))
    }
    fn breaks_v(&self, range: Interval) -> Vec<f64> {
        each!(self, s => s.breaks_v(range))
    }
    fn sample_counts(&self, u: Interval, v: Interval, c: f64, a: f64) -> (usize, usize) {
        each!(self, s => s.sample_counts(u, v, c, a))
    }
    fn is_closed_u(&self, tol: &Tol) -> bool {
        each!(self, s => s.is_closed_u(tol))
    }
    fn is_closed_v(&self, tol: &Tol) -> bool {
        each!(self, s => s.is_closed_v(tol))
    }
}

/// Uniform scale factor of a similarity, or `None`.
fn similarity(t: &Transform, tol: &Tol) -> Option<f64> {
    t.is_uniform_scale(tol).then(|| t.vector(DVec3::X).length())
}

/// Frame moved by a similarity keeping `x` and `z` as images; under a mirror
/// `y` is the reversed image.
fn moved(f: &Frame, t: &Transform, tol: &Tol) -> Result<Frame, GeomError> {
    Ok(f.transformed(t, tol)?)
}

impl Surface {
    /// Image under an invertible affine transform.
    ///
    /// Parameters move as given by [`Surface::transformed_params`], and at
    /// corresponding parameters the new normal is the transformed normal (also
    /// under mirrors). Similarities keep the analytic type. Other transforms
    /// keep planes, turn spheres and tori into NURBS, and fail for cylinders and
    /// cones, which are unbounded: convert those with
    /// [`ParamSurface::to_nurbs`] first.
    pub fn transformed(&self, t: &Transform, tol: &Tol) -> Result<Surface, GeomError> {
        match self {
            Surface::Plane(s) => {
                let f = s.frame();
                let x = t.vector(f.x);
                let z = t.normal(f.z);
                Ok(Surface::Plane(Plane::new(Frame::from_origin_zx(
                    t.point(f.origin),
                    z,
                    x,
                    tol,
                )?)))
            }
            Surface::Nurbs(s) => {
                let out = s.mapped(|p| t.point(p))?;
                Ok(Surface::Nurbs(if t.is_mirror() {
                    out.reversed_u()
                } else {
                    out
                }))
            }
            _ => match similarity(t, tol) {
                Some(k) => self.scaled(t, k, tol),
                None => self.sheared(t),
            },
        }
    }

    fn scaled(&self, t: &Transform, k: f64, tol: &Tol) -> Result<Surface, GeomError> {
        Ok(match self {
            Surface::Cylinder(s) => {
                Surface::Cylinder(Cylinder::new(moved(&s.frame(), t, tol)?, s.radius() * k)?)
            }
            Surface::Cone(s) => Surface::Cone(Cone::new(
                moved(&s.frame(), t, tol)?,
                s.radius() * k,
                s.half_angle(),
            )?),
            Surface::Sphere(s) => {
                Surface::Sphere(Sphere::new(moved(&s.frame(), t, tol)?, s.radius() * k)?)
            }
            Surface::Torus(s) => Surface::Torus(Torus::new(
                moved(&s.frame(), t, tol)?,
                s.major() * k,
                s.minor() * k,
            )?),
            Surface::Plane(_) | Surface::Nurbs(_) => return self.transformed(t, tol),
        })
    }

    fn sheared(&self, t: &Transform) -> Result<Surface, GeomError> {
        if !matches!(self, Surface::Sphere(_) | Surface::Torus(_)) {
            return Err(GeomError::NotRepresentable(
                "convert a cylinder or cone to NURBS over a range before a non-uniform transform",
            ));
        }
        let (u, v) = self.domain();
        let out = self.to_nurbs(u, v)?.mapped(|p| t.point(p))?;
        Ok(Surface::Nurbs(if t.is_mirror() {
            out.reversed_u()
        } else {
            out
        }))
    }

    /// Parameters on `self.transformed(t, tol)` of the image of the point at
    /// `(u, v)`.
    pub fn transformed_params(&self, t: &Transform, tol: &Tol, u: f64, v: f64) -> (f64, f64) {
        let mirror = t.is_mirror();
        let flip = |u: f64| if mirror { -u } else { u };
        let reverse = |u: f64, r: Interval| if mirror { r.lo + r.hi - u } else { u };
        let k = similarity(t, tol);
        match self {
            Surface::Plane(s) => {
                let f = s.frame();
                let (a, b) = (t.vector(f.x), t.vector(f.y));
                let x = a.normalize();
                let y = t.normal(f.z).normalize().cross(x);
                (u * a.length() + v * b.dot(x), v * b.dot(y))
            }
            Surface::Cylinder(_) | Surface::Cone(_) => (flip(u), v * k.unwrap_or(1.0)),
            Surface::Sphere(_) | Surface::Torus(_) if k.is_some() => (flip(u), v),
            Surface::Sphere(_) | Surface::Torus(_) => {
                let (du, dv) = self.domain();
                let s = arc_angle_to_param(du.lo, du.hi, u);
                (reverse(s, du), arc_angle_to_param(dv.lo, dv.hi, v))
            }
            Surface::Nurbs(s) => (reverse(u, s.domain().0), v),
        }
    }
}
