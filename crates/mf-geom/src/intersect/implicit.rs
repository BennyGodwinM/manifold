//! Signed distance to the analytic surfaces with its first two derivatives.

use mf_math::{DVec3, Frame};

use crate::surface::Surface;

/// Signed distance and gradient at a point, plus what is needed for the second
/// derivative there.
pub(crate) struct Field {
    pub g: f64,
    pub grad: DVec3,
    kind: Bend,
}

enum Bend {
    Flat,
    /// Sphere: distance `rho` to the centre along `n`.
    Point {
        n: DVec3,
        rho: f64,
    },
    /// Distance `rho` from the axis, radially `n`; `c` scales.
    Axis {
        axis: DVec3,
        n: DVec3,
        rho: f64,
        c: f64,
    },
    /// Torus: `delta` from the spine circle at radial offset `a`.
    Ring {
        axis: DVec3,
        n: DVec3,
        rho: f64,
        a: f64,
        delta: f64,
        grad: DVec3,
    },
}

impl Field {
    /// Second derivative in the direction `v`, twice.
    pub fn second(&self, v: DVec3) -> f64 {
        let ratio = |x: f64, y: f64| if y > 0.0 { x / y } else { 0.0 };
        match self.kind {
            Bend::Flat => 0.0,
            Bend::Point { n, rho } => ratio(v.length_squared() - v.dot(n).powi(2), rho),
            Bend::Axis { axis, n, rho, c } => {
                let p = v - axis * v.dot(axis);
                c * ratio(p.length_squared() - p.dot(n).powi(2), rho)
            }
            Bend::Ring {
                axis,
                n,
                rho,
                a,
                delta,
                grad,
            } => {
                let (er, ez) = (v.dot(n), v.dot(axis));
                let p = v - axis * ez;
                ratio(er * er + ez * ez - v.dot(grad).powi(2), delta)
                    + ratio(a, delta) * ratio(p.length_squared() - er * er, rho)
            }
        }
    }

    /// Bound on the second derivative over the ball of radius `r` about the
    /// point; infinite where the ball reaches a kink.
    pub fn bend_bound(&self, r: f64) -> f64 {
        let inv = |d: f64| if d > r { 1.0 / (d - r) } else { f64::INFINITY };
        match self.kind {
            Bend::Flat => 0.0,
            Bend::Point { rho, .. } => inv(rho),
            Bend::Axis { rho, c, .. } => c * inv(rho),
            Bend::Ring { rho, delta, .. } => inv(delta) + inv(rho),
        }
    }
}

/// Offset from the axis of a frame: height, radial direction, radius.
fn cylindrical(f: &Frame, p: DVec3) -> (f64, DVec3, f64) {
    let q = p - f.origin;
    let h = q.dot(f.z);
    let radial = q - f.z * h;
    let rho = radial.length();
    (h, radial.normalize_or_zero(), rho)
}

/// `None` for a NURBS surface.
pub(crate) fn field(s: &Surface, p: DVec3) -> Option<Field> {
    Some(match s {
        Surface::Plane(s) => {
            let f = s.frame();
            Field {
                g: (p - f.origin).dot(f.z),
                grad: f.z,
                kind: Bend::Flat,
            }
        }
        Surface::Sphere(s) => {
            let q = p - s.frame().origin;
            let rho = q.length();
            let n = q.normalize_or_zero();
            Field {
                g: rho - s.radius(),
                grad: n,
                kind: Bend::Point { n, rho },
            }
        }
        Surface::Cylinder(s) => {
            let f = s.frame();
            let (_, n, rho) = cylindrical(&f, p);
            Field {
                g: rho - s.radius(),
                grad: n,
                kind: Bend::Axis {
                    axis: f.z,
                    n,
                    rho,
                    c: 1.0,
                },
            }
        }
        Surface::Cone(s) => {
            // Zeros only on the real nappe, since the radius is never negative.
            let f = s.frame();
            let (h, n, rho) = cylindrical(&f, p);
            let (sin, cos) = s.half_angle().sin_cos();
            Field {
                g: (rho - s.radius()) * cos - h * sin,
                grad: n * cos - f.z * sin,
                kind: Bend::Axis {
                    axis: f.z,
                    n,
                    rho,
                    c: cos,
                },
            }
        }
        Surface::Torus(s) => {
            let f = s.frame();
            let (h, n, rho) = cylindrical(&f, p);
            let a = rho - s.major();
            let delta = a.hypot(h);
            let grad = (n * a + f.z * h) / delta.max(f64::MIN_POSITIVE);
            Field {
                g: delta - s.minor(),
                grad,
                kind: Bend::Ring {
                    axis: f.z,
                    n,
                    rho,
                    a,
                    delta,
                    grad,
                },
            }
        }
        Surface::Nurbs(_) => return None,
    })
}
