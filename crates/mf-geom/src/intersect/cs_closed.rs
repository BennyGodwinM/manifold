//! Closed forms: lines with the analytic surfaces, conics with planes and
//! spheres. Exact contacts are returned as they are; quartic ones are polished.

use std::f64::consts::PI;

use mf_math::poly::{cubic_roots, quadratic_roots, quartic_roots};
use mf_math::{DVec3, Tol};

use super::arc::{Arc, Shape};
use super::cs_finish::Raw;
use super::cs_general::polish;
use super::trig;
use crate::curve::conic::Conic;
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::surface::{Cone, Surface, Torus};

/// Parameters found directly: `exact` ones are kept, `rough` ones polished.
#[derive(Default)]
struct Found {
    exact: Vec<(f64, bool)>,
    rough: Vec<f64>,
}

/// Line against a sphere of radius `r`, or a cylinder with `o`, `d` reduced to
/// the plane across its axis.
fn round(o: DVec3, d: DVec3, r: f64, tol: &Tol, out: &mut Found) {
    let dd = d.length_squared();
    let s0 = -o.dot(d) / dd;
    let h = (o + d * s0).length();
    if (h - r).abs() <= tol.linear {
        out.exact.push((s0, true));
    } else if h < r {
        let w = ((r - h) * (r + h) / dd).sqrt();
        out.exact.extend([(s0 - w, false), (s0 + w, false)]);
    }
}

fn cone(s: &Cone, o: DVec3, d: DVec3, out: &mut Found) {
    let f = s.frame();
    let (q, dl) = (f.point_to_local(o), f.vector_to_local(d));
    let k = s.half_angle().tan();
    let r = s.radius() + k * q.z;
    let a = dl.x * dl.x + dl.y * dl.y - k * k * dl.z * dl.z;
    let b = q.x * dl.x + q.y * dl.y - k * dl.z * r;
    let c = q.x * q.x + q.y * q.y - r * r;
    out.rough
        .extend(quadratic_roots(a, 2.0 * b, c, 0.0).iter().map(|x| x.x));
    // The stationary value (tangency) and the point nearest the apex.
    if a != 0.0 {
        out.rough.push(-b / a);
    }
    out.rough.push((f.origin + f.z * s.apex_v() - o).dot(d));
}

fn torus(s: &Torus, o: DVec3, d: DVec3, out: &mut Found) {
    let f = s.frame();
    // Measure from the point nearest the centre, in units of the outer radius.
    let s0 = (f.origin - o).dot(d);
    let size = s.major() + s.minor();
    let p = f.vector_to_local(o + d * s0 - f.origin) / size;
    let dl = f.vector_to_local(d);
    let (big, small) = (s.major() / size, s.minor() / size);
    let c = p.length_squared() + big * big - small * small;
    let a = dl.x * dl.x + dl.y * dl.y;
    let b = p.x * dl.x + p.y * dl.y;
    let e = p.x * p.x + p.y * p.y;
    let q = [
        1.0,
        0.0,
        2.0 * c - 4.0 * big * big * a,
        -8.0 * big * big * b,
        c * c - 4.0 * big * big * e,
    ];
    let roots = quartic_roots(q[0], q[1], q[2], q[3], q[4], 0.0);
    let stationary = cubic_roots(4.0, 0.0, 2.0 * q[2], q[3], 0.0);
    out.rough
        .extend(roots.iter().chain(&stationary).map(|x| s0 + x.x * size));
}

fn line(surface: &Surface, o: DVec3, d: DVec3, length: f64, tol: &Tol) -> Option<Found> {
    let mut out = Found::default();
    match surface {
        Surface::Plane(s) => {
            let f = s.frame();
            let slope = d.dot(f.z);
            if slope != 0.0 {
                out.exact.push(((f.origin - o).dot(f.z) / slope, false));
            }
        }
        Surface::Sphere(s) => round(o - s.frame().origin, d, s.radius(), tol, &mut out),
        Surface::Cylinder(s) => {
            let f = s.frame();
            let flat = |v: DVec3| v - f.z * v.dot(f.z);
            let across = flat(d);
            // A ruling is left to the overlap search.
            if across.length() * length > tol.linear {
                round(flat(o - f.origin), across, s.radius(), tol, &mut out);
            }
        }
        Surface::Cone(s) => cone(s, o, d, &mut out),
        Surface::Torus(s) => torus(s, o, d, &mut out),
        Surface::Nurbs(_) => return None,
    }
    Some(out)
}

fn conic(surface: &Surface, c: &Conic<DVec3>, tol: &Tol) -> Option<Found> {
    let mut out = Found::default();
    match surface {
        Surface::Plane(s) => {
            let f = s.frame();
            let a = (c.center - f.origin).dot(f.z);
            let (x, y) = (c.ax.dot(f.z), c.ay.dot(f.z));
            let swing = x.hypot(y);
            if swing > tol.linear {
                let phase = y.atan2(x);
                if (a.abs() - swing).abs() <= tol.linear {
                    let at = if a > 0.0 { phase + PI } else { phase };
                    out.exact.push((at, true));
                } else if a.abs() < swing {
                    let half = (-a / swing).acos();
                    out.exact
                        .extend([(phase - half, false), (phase + half, false)]);
                }
            }
        }
        Surface::Sphere(s) => {
            let w = c.center - s.frame().origin;
            let k = trig::squared_distance(w, c.ax, c.ay, s.radius() * s.radius());
            out.rough = trig::candidates(k);
        }
        _ => return None,
    }
    Some(out)
}

/// Appends the contacts and returns true, or returns false if the pair has no
/// closed form.
pub(crate) fn solve(
    curve: &Arc<DVec3>,
    surface: &Surface,
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<bool, GeomError> {
    let found = match &curve.shape {
        Shape::Line { origin, dir } => {
            let length = curve.range.hi - curve.range.lo;
            line(surface, *origin, *dir, length, tol)
        }
        Shape::Conic(c) => conic(surface, c, tol),
        Shape::Nurbs(_) => None,
    };
    let Some(found) = found else {
        return Ok(false);
    };
    for (t, tangent) in found.exact {
        if let Some(t) = curve.normalise(t, tol) {
            out.push(Raw {
                tangent,
                ..Raw::new(t)
            });
        }
    }
    let window = curve.window(curve.range.lo, curve.range.hi);
    for t in found.rough {
        let start = curve.normalise(t, tol).unwrap_or_else(|| {
            let line = matches!(curve.shape, Shape::Line { .. });
            curve.range.clamp(if line { t } else { curve.range.lo })
        });
        out.extend(polish(curve, surface, start, window, tol, opts)?);
    }
    Ok(true)
}
