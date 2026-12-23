//! Closed forms for spheres, surfaces of revolution about one axis (their
//! meridian profiles meet in points, which sweep circles), cylinders with
//! parallel axes and equal cylinders with crossing axes.

use std::f64::consts::{FRAC_PI_2, PI};

use super::side::perpendicular;
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};

use super::Coincidence;
use super::clip::Exact;
use crate::curve::{Circle3, Curve3, Ellipse3, Line3, full_turn};
use crate::error::GeomError;
use crate::surface::{Cylinder, Sphere, Surface};

/// Unclipped closed-form answer.
#[derive(Default)]
pub(crate) struct Closed {
    pub curves: Vec<Exact>,
    pub points: Vec<DVec3>,
    pub coincident: Option<Coincidence>,
}

pub(crate) fn circle(
    center: DVec3,
    z: DVec3,
    x: DVec3,
    radius: f64,
    tangent: bool,
) -> Result<Exact, GeomError> {
    let x = (x - z * x.dot(z)).normalize();
    let frame = Frame {
        origin: center,
        x,
        y: z.cross(x),
        z,
    };
    Ok(Exact {
        curve: Curve3::Circle(Circle3::new(frame, radius)?),
        range: full_turn(),
        tangent,
    })
}

pub(crate) fn ray(origin: DVec3, direction: DVec3, tangent: bool) -> Result<Exact, GeomError> {
    Ok(Exact {
        curve: Curve3::Line(Line3::new(origin, direction)?),
        range: Interval {
            lo: 0.0,
            hi: f64::INFINITY,
        },
        tangent,
    })
}

const SAME: Coincidence = Coincidence {
    same_orientation: true,
};

/// Meridian profile in `(distance from the axis, height along it)`.
#[derive(Clone, Copy)]
enum Profile {
    /// `point + t dir`; a cone's is a ray from its apex (`t >= 0`).
    Line {
        point: DVec2,
        dir: DVec2,
        ray: bool,
    },
    Circle {
        center: DVec2,
        radius: f64,
    },
}

/// Origin and direction of the axis of a surface that has one of its own.
fn axis(s: &Surface) -> Option<Frame> {
    match s {
        Surface::Cylinder(c) => Some(c.frame()),
        Surface::Cone(c) => Some(c.frame()),
        Surface::Torus(t) => Some(t.frame()),
        _ => None,
    }
}

fn profile(s: &Surface, f: &Frame, tol: &Tol) -> Option<Profile> {
    let place = |g: Frame| -> Option<(f64, f64)> {
        let w = g.origin - f.origin;
        let on = (w - f.z * w.dot(f.z)).length() <= tol.linear && tol.parallel(g.z, f.z);
        on.then(|| (w.dot(f.z), g.z.dot(f.z).signum()))
    };
    Some(match s {
        Surface::Cylinder(c) => {
            place(c.frame())?;
            Profile::Line {
                point: DVec2::new(c.radius(), 0.0),
                dir: DVec2::Y,
                ray: false,
            }
        }
        Surface::Cone(c) => {
            let (z, sense) = place(c.frame())?;
            let (sin, cos) = c.half_angle().abs().sin_cos();
            Profile::Line {
                point: DVec2::new(0.0, z + sense * c.apex_v()),
                dir: DVec2::new(sin, sense * c.half_angle().signum() * cos),
                ray: true,
            }
        }
        Surface::Torus(t) => {
            let (z, _) = place(t.frame())?;
            Profile::Circle {
                center: DVec2::new(t.major(), z),
                radius: t.minor(),
            }
        }
        Surface::Sphere(sp) => {
            let w = sp.frame().origin - f.origin;
            if (w - f.z * w.dot(f.z)).length() > tol.linear {
                return None;
            }
            Profile::Circle {
                center: DVec2::new(0.0, w.dot(f.z)),
                radius: sp.radius(),
            }
        }
        _ => return None,
    })
}

/// Points of the circle of radius `r` about `c` and of a second curve at
/// signed distance `d` from `c` along `toward`.
fn chord(c: DVec2, r: f64, toward: DVec2, d: f64, tol: &Tol) -> Vec<(DVec2, bool)> {
    if d.abs() > r + tol.linear {
        Vec::new()
    } else if d.abs() >= r - tol.linear {
        vec![(c + toward * d, true)]
    } else {
        let half = ((r - d) * (r + d)).sqrt();
        let side = toward.perp() * half;
        vec![
            (c + toward * d + side, false),
            (c + toward * d - side, false),
        ]
    }
}

/// Meeting points of two profiles, or `None` if they coincide.
fn meet(a: Profile, b: Profile, tol: &Tol) -> Option<Vec<(DVec2, bool)>> {
    use Profile::{Circle, Line};
    let on_ray = |p: DVec2, l: Profile| match l {
        Line { point, dir, ray } => !ray || (p - point).dot(dir) >= -tol.linear,
        Circle { .. } => true,
    };
    let found = match (a, b) {
        (
            Line { point, dir, .. },
            Line {
                point: q, dir: e, ..
            },
        ) => {
            let cross = dir.perp_dot(e);
            if cross.abs() <= tol.angular {
                let same_apex = (q - point).perp_dot(dir).abs() <= tol.linear
                    && (q - point).dot(dir).abs() <= tol.linear;
                let both_rays = matches!((a, b), (Line { ray: true, .. }, Line { ray: true, .. }));
                let coincide = if both_rays {
                    same_apex && dir.dot(e) > 0.0
                } else {
                    (q - point).perp_dot(dir).abs() <= tol.linear
                };
                if coincide {
                    return None;
                }
                if same_apex {
                    vec![(point, false)]
                } else {
                    Vec::new()
                }
            } else {
                let t = (q - point).perp_dot(e) / cross;
                vec![(point + dir * t, false)]
            }
        }
        (Line { point, dir, .. }, Circle { center, radius })
        | (Circle { center, radius }, Line { point, dir, .. }) => {
            let off = point - center;
            let foot = off - dir * off.dot(dir);
            let d = foot.length();
            let toward = foot.try_normalize().unwrap_or(dir.perp());
            chord(center, radius, toward, d, tol)
        }
        (
            Circle { center, radius },
            Circle {
                center: c,
                radius: r,
            },
        ) => {
            let w = c - center;
            let dist = w.length();
            if dist <= tol.linear {
                if (radius - r).abs() <= tol.linear {
                    return None;
                }
                Vec::new()
            } else if dist > radius + r + tol.linear || dist < (radius - r).abs() - tol.linear {
                Vec::new()
            } else {
                let toward = w / dist;
                if dist >= radius + r - tol.linear {
                    vec![(center + toward * radius, true)]
                } else if dist <= (radius - r).abs() + tol.linear {
                    let sign = (radius - r).signum();
                    vec![(center + toward * (sign * radius), true)]
                } else {
                    let d = (dist + (radius - r) * (radius + r) / dist) * 0.5;
                    chord(center, radius, toward, d, tol)
                }
            }
        }
    };
    Some(
        found
            .into_iter()
            .filter(|&(p, _)| on_ray(p, a) && on_ray(p, b))
            .collect(),
    )
}

fn revolved(a: &Surface, b: &Surface, tol: &Tol) -> Result<Option<Closed>, GeomError> {
    let Some(f) = axis(a).or_else(|| axis(b)) else {
        return Ok(None);
    };
    let (Some(p), Some(q)) = (profile(a, &f, tol), profile(b, &f, tol)) else {
        return Ok(None);
    };
    let mut out = Closed::default();
    let Some(found) = meet(p, q, tol) else {
        out.coincident = Some(SAME);
        return Ok(Some(out));
    };
    for (m, tangent) in found {
        let center = f.origin + f.z * m.y;
        if m.x.abs() <= tol.linear {
            out.points.push(center);
        } else if m.x > 0.0 {
            out.curves.push(circle(center, f.z, f.x, m.x, tangent)?);
        }
    }
    Ok(Some(out))
}

fn spheres(a: &Sphere, b: &Sphere, tol: &Tol) -> Result<Closed, GeomError> {
    let (c, r, s) = (a.frame().origin, a.radius(), b.radius());
    let w = b.frame().origin - c;
    let dist = w.length();
    let mut out = Closed::default();
    if dist <= tol.linear {
        if (r - s).abs() <= tol.linear {
            out.coincident = Some(SAME);
        }
        return Ok(out);
    }
    if dist > r + s + tol.linear || dist < (r - s).abs() - tol.linear {
        return Ok(out);
    }
    let along = w / dist;
    if dist >= r + s - tol.linear {
        out.points.push(c + along * r);
    } else if dist <= (r - s).abs() + tol.linear {
        out.points.push(c + along * (r * (r - s).signum()));
    } else {
        let x = (dist + (r - s) * (r + s) / dist) * 0.5;
        let rho = ((r - x) * (r + x)).sqrt();
        out.curves.push(circle(
            c + along * x,
            along,
            perpendicular(along),
            rho,
            false,
        )?);
    }
    Ok(out)
}

fn parallel_cylinders(a: &Cylinder, b: &Cylinder, tol: &Tol) -> Result<Option<Closed>, GeomError> {
    let (f, g) = (a.frame(), b.frame());
    if !tol.parallel(f.z, g.z) {
        return Ok(None);
    }
    let w = g.origin - f.origin;
    let w = w - f.z * w.dot(f.z);
    let (dist, r, s) = (w.length(), a.radius(), b.radius());
    let mut out = Closed::default();
    let line = |p: DVec3, tangent: bool| -> Result<Exact, GeomError> {
        Ok(Exact {
            curve: Curve3::Line(Line3::new(p, f.z)?),
            range: Interval {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            },
            tangent,
        })
    };
    if dist <= tol.linear {
        if (r - s).abs() <= tol.linear {
            out.coincident = Some(SAME);
        }
    } else if dist <= r + s + tol.linear && dist >= (r - s).abs() - tol.linear {
        let along = w / dist;
        if dist >= r + s - tol.linear {
            out.curves.push(line(f.origin + along * r, true)?);
        } else if dist <= (r - s).abs() + tol.linear {
            let p = f.origin + along * (r * (r - s).signum());
            out.curves.push(line(p, true)?);
        } else {
            let x = (dist + (r - s) * (r + s) / dist) * 0.5;
            let y = f.z.cross(along) * ((r - x) * (r + x)).sqrt();
            out.curves.push(line(f.origin + along * x + y, false)?);
            out.curves.push(line(f.origin + along * x - y, false)?);
        }
    }
    Ok(Some(out))
}

/// Two cylinders of one radius whose axes cross (the Steinmetz pair): they
/// meet in two ellipses, in the planes that bisect the axes, which cross each
/// other where the surfaces are tangent. Each ellipse is given as the two
/// halves between the crossings, so that no curve runs through one. `None` for
/// any other pair of cylinders.
fn crossing_cylinders(a: &Cylinder, b: &Cylinder, tol: &Tol) -> Result<Option<Closed>, GeomError> {
    let (f, g) = (a.frame(), b.frame());
    let r = a.radius();
    let across = f.z.cross(g.z);
    if tol.parallel(f.z, g.z) || (r - b.radius()).abs() > tol.linear {
        return Ok(None);
    }
    let w = g.origin - f.origin;
    if w.dot(across.normalize()).abs() > tol.linear {
        return Ok(None);
    }
    // The point of the first axis where the second crosses it.
    let cos = f.z.dot(g.z);
    let along = (w.dot(f.z) - w.dot(g.z) * cos) / across.length_squared();
    let centre = f.origin + f.z * along;
    let mut out = Closed::default();
    for normal in [f.z - g.z, f.z + g.z] {
        let n = normal.normalize();
        let major = (f.z - n * f.z.dot(n)).normalize();
        let frame = Frame {
            origin: centre,
            x: major,
            y: n.cross(major),
            z: n,
        };
        let curve = Curve3::Ellipse(Ellipse3::new(frame, r / f.z.dot(n).abs(), r)?);
        // The crossings are the ends of the minor axis.
        for from in [FRAC_PI_2, 3.0 * FRAC_PI_2] {
            out.curves.push(Exact {
                curve: curve.clone(),
                range: Interval {
                    lo: from,
                    hi: from + PI,
                },
                tangent: false,
            });
        }
    }
    Ok(Some(out))
}

/// Closed forms for pairs without a plane; `None` if there is none.
pub(crate) fn solve(a: &Surface, b: &Surface, tol: &Tol) -> Result<Option<Closed>, GeomError> {
    match (a, b) {
        (Surface::Sphere(p), Surface::Sphere(q)) => spheres(p, q, tol).map(Some),
        (Surface::Cylinder(p), Surface::Cylinder(q)) => match parallel_cylinders(p, q, tol)? {
            Some(found) => Ok(Some(found)),
            None => crossing_cylinders(p, q, tol),
        },
        _ => revolved(a, b, tol),
    }
}
