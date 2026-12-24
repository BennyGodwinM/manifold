//! Closed forms for a plane against a plane, cylinder, cone, sphere or torus.

use std::f64::consts::FRAC_PI_2;

use super::side::perpendicular;
use mf_math::{DVec3, Frame, Interval, Tol};

use super::Coincidence;
use super::clip::Exact;
use super::coaxial::{Closed, circle, ray};
use super::conic::{hyperbola, parabola};
use super::side::Side;
use crate::curve::{Curve3, Ellipse3, Line3};
use crate::error::GeomError;
use crate::surface::{Cone, Cylinder, Plane, Sphere, Surface, Torus};

/// Rounding noise of an angle computed from `atan2`: the angular tolerance is
/// not taken finer than this.
const ANGLE_NOISE: f64 = 1e-10;
/// Semi-axes closer than this share of the linear tolerance are one circle.
const ROUND_AXES: f64 = 1e-3;
/// Share of a right angle below which a preferred x direction is too short to
/// normalise well.
const SHORT_X: f64 = 1e-3;

/// `None` when the pair needs the general method.
pub(crate) fn solve(
    plane: &Plane,
    other: &Surface,
    sides: &[Side; 2],
    tol: &Tol,
) -> Result<Option<Closed>, GeomError> {
    let f = plane.frame();
    let p = Flat {
        origin: f.origin,
        n: f.z,
    };
    Ok(match other {
        Surface::Plane(s) => Some(p.plane(s, tol)?),
        Surface::Cylinder(s) => Some(p.cylinder(s, tol)?),
        Surface::Cone(s) => Some(p.cone(s, sides, tol)?),
        Surface::Sphere(s) => Some(p.sphere(s, tol)?),
        Surface::Torus(s) => p.torus(s, tol)?,
        Surface::Nurbs(_) => None,
    })
}

struct Flat {
    origin: DVec3,
    n: DVec3,
}

fn line(origin: DVec3, direction: DVec3, tangent: bool) -> Result<Exact, GeomError> {
    let l = Line3::new(origin, direction)?;
    // Measure from the point closest to the world origin.
    let o = origin - l.direction() * origin.dot(l.direction());
    Ok(Exact {
        curve: Curve3::Line(Line3::new(o, l.direction())?),
        range: Interval {
            lo: f64::NEG_INFINITY,
            hi: f64::INFINITY,
        },
        tangent,
    })
}

impl Flat {
    fn height(&self, p: DVec3) -> f64 {
        (p - self.origin).dot(self.n)
    }

    fn plane(&self, s: &Plane, tol: &Tol) -> Result<Closed, GeomError> {
        let g = s.frame();
        let d = self.n.cross(g.z);
        let mut out = Closed::default();
        if tol.parallel(self.n, g.z) {
            if self.height(g.origin).abs() <= tol.linear {
                out.coincident = Some(Coincidence {
                    same_orientation: self.n.dot(g.z) > 0.0,
                });
            }
            return Ok(out);
        }
        // Foot of the line from the other plane's origin, along that plane.
        let across = g.z.cross(d);
        let p = g.origin - across * (self.height(g.origin) / across.dot(self.n));
        out.curves.push(line(p, d, false)?);
        Ok(out)
    }

    fn sphere(&self, s: &Sphere, tol: &Tol) -> Result<Closed, GeomError> {
        let c = s.frame().origin;
        let h = self.height(c);
        let r = s.radius();
        let foot = c - self.n * h;
        let mut out = Closed::default();
        if h.abs() > r + tol.linear {
        } else if h.abs() >= r - tol.linear {
            out.points.push(foot);
        } else {
            let rho = ((r - h) * (r + h)).sqrt();
            let x = perpendicular(self.n);
            out.curves.push(circle(foot, self.n, x, rho, false)?);
        }
        Ok(out)
    }

    fn cylinder(&self, s: &Cylinder, tol: &Tol) -> Result<Closed, GeomError> {
        let g = s.frame();
        let (a, r) = (g.z, s.radius());
        let c = a.dot(self.n);
        let mut out = Closed::default();
        if tol.perpendicular(a, self.n) {
            let h = self.height(g.origin);
            if h.abs() > r + tol.linear {
                return Ok(out);
            }
            let foot = g.origin - self.n * h;
            if h.abs() >= r - tol.linear {
                out.curves.push(line(foot, a, true)?);
            } else {
                let half = ((r - h) * (r + h)).sqrt();
                let y = self.n.cross(a).normalize();
                out.curves.push(line(foot + y * half, a, false)?);
                out.curves.push(line(foot - y * half, a, false)?);
            }
            return Ok(out);
        }
        let center = g.origin - a * (self.height(g.origin) / c);
        if tol.parallel(a, self.n) {
            out.curves.push(circle(center, a, g.x, r, false)?);
        } else {
            let major = (a - self.n * c).normalize();
            let frame = frame(center, self.n, major);
            out.curves.push(ellipse(frame, r / c.abs(), r)?);
        }
        Ok(out)
    }

    fn cone(&self, s: &Cone, sides: &[Side; 2], tol: &Tol) -> Result<Closed, GeomError> {
        let g = s.frame();
        let alpha = s.half_angle().abs();
        let apex = g.origin + g.z * s.apex_v();
        // Axis pointing into the nappe.
        let a = g.z * s.half_angle().signum();
        let h = -self.height(apex);
        let c = self.n.dot(a);
        let flat = a - self.n * c;
        let sin_plane = flat.length();
        let e1 = if sin_plane > tol.angular {
            flat / sin_plane
        } else {
            perpendicular(self.n)
        };
        let e2 = self.n.cross(e1);
        let gamma = c.abs().atan2(sin_plane);
        let (sa, k) = alpha.sin_cos();
        let parabolic = (gamma - alpha).abs() <= tol.angular.max(ANGLE_NOISE);
        let mut out = Closed::default();
        if h.abs() <= tol.linear {
            // Through the apex: rulings, or the apex alone.
            if parabolic {
                out.curves.push(ray(apex, e1, true)?);
            } else if gamma > alpha {
                out.points.push(apex);
            } else {
                let psi = (k / sin_plane).clamp(-1.0, 1.0).acos();
                for sign in [1.0, -1.0] {
                    let d = e1 * psi.cos() + e2 * (sign * psi.sin());
                    out.curves.push(ray(apex, d, false)?);
                }
            }
            return Ok(out);
        }
        // In-plane coordinates (s along e1, t along e2) about `base`.
        let base = apex + self.n * h;
        let a2 = (sin_plane - k) * (sin_plane + k);
        if parabolic {
            if h * c <= 0.0 {
                return Ok(out);
            }
            let denominator = 2.0 * h * c * sin_plane;
            let vertex = base - e1 * (h * h * (c * c - k * k) / denominator);
            let half = reach(sides, vertex)?;
            out.curves
                .push(open(parabola(vertex, e2, e1, k * k / denominator, half)?));
        } else if gamma > alpha {
            if h * c <= 0.0 {
                return Ok(out);
            }
            let center = base + e1 * (-h * c * sin_plane / a2);
            let major = h.abs() * k * sa / -a2;
            let minor = h.abs() * sa / (-a2).sqrt();
            if major - minor <= ROUND_AXES * tol.linear {
                out.curves
                    .push(circle(center, self.n, g.x_in(self.n, e1), major, false)?);
            } else {
                out.curves
                    .push(ellipse(frame(center, self.n, e1), major, minor)?);
            }
        } else {
            let center = base + e1 * (-h * c * sin_plane / a2);
            let major = h.abs() * k * sa / a2;
            let minor = h.abs() * sa / a2.sqrt();
            let from = reach(sides, center)?;
            let half = (from / minor.min(major)).asinh().max(1.0);
            out.curves
                .push(open(hyperbola(center, e1 * major, e2 * minor, half)?));
        }
        Ok(out)
    }

    fn torus(&self, s: &Torus, tol: &Tol) -> Result<Option<Closed>, GeomError> {
        let g = s.frame();
        let (big, small) = (s.major(), s.minor());
        let mut out = Closed::default();
        if tol.parallel(g.z, self.n) {
            let z = -self.height(g.origin) / self.n.dot(g.z);
            if z.abs() > small + tol.linear {
                return Ok(Some(out));
            }
            let center = g.origin + g.z * z;
            if z.abs() >= small - tol.linear {
                out.curves.push(circle(center, g.z, g.x, big, true)?);
            } else {
                let half = ((small - z) * (small + z)).sqrt();
                out.curves
                    .push(circle(center, g.z, g.x, big + half, false)?);
                out.curves
                    .push(circle(center, g.z, g.x, big - half, false)?);
            }
            return Ok(Some(out));
        }
        if tol.perpendicular(g.z, self.n) && self.height(g.origin).abs() <= tol.linear {
            let radial = g.z.cross(self.n).normalize();
            for sign in [1.0, -1.0] {
                let e = radial * sign;
                out.curves
                    .push(circle(g.origin + e * big, e.cross(g.z), e, small, false)?);
            }
            return Ok(Some(out));
        }
        Ok(None)
    }
}

trait XIn {
    /// A circle x direction in the plane with normal `n`: the projection of
    /// the frame's x where it has one, so that parameters line up.
    fn x_in(&self, n: DVec3, fallback: DVec3) -> DVec3;
}

impl XIn for Frame {
    fn x_in(&self, n: DVec3, fallback: DVec3) -> DVec3 {
        let p = self.x - n * self.x.dot(n);
        if p.length() > FRAC_PI_2 * SHORT_X {
            p.normalize()
        } else {
            fallback
        }
    }
}

fn frame(origin: DVec3, z: DVec3, x: DVec3) -> Frame {
    let x = (x - z * x.dot(z)).normalize();
    Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    }
}

fn open(curve: Curve3) -> Exact {
    use crate::curve::ParamCurve;
    let range = curve.domain();
    Exact {
        curve,
        range,
        tangent: false,
    }
}

fn ellipse(frame: Frame, major: f64, minor: f64) -> Result<Exact, GeomError> {
    let curve = Curve3::Ellipse(Ellipse3::new(frame, major, minor)?);
    Ok(open(curve))
}

/// How far from `from` the finite patches go.
fn reach(sides: &[Side; 2], from: DVec3) -> Result<f64, GeomError> {
    let far = sides
        .iter()
        .filter_map(Side::bounds)
        .map(|b| {
            b.corners()
                .iter()
                .map(|c| c.distance(from))
                .fold(0.0, f64::max)
        })
        .fold(f64::INFINITY, f64::min);
    if far.is_finite() {
        Ok(far * 1.01 + 1.0)
    } else {
        Err(GeomError::UnboundedRange)
    }
}
