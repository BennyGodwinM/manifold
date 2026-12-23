//! Closed forms for lines, circles and ellipses (conics in a common plane).

use mf_math::Tol;

use super::arc::{Arc, Shape};
use super::cc_finish::Raw;
use super::cc_general::polish;
use super::trig;
use crate::curve::conic::Conic;
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::point::Point;

/// Distance of `p` from the plane of a conic (zero in 2-D).
fn off_plane<P: Point>(c: &Conic<P>, p: P) -> f64 {
    match (c.ax.unit(), c.ay.unit()) {
        (Some(x), Some(y)) => {
            let q = p - c.center;
            (q - x * q.dot(x) - y * q.dot(y)).length()
        }
        _ => f64::INFINITY,
    }
}

/// Coordinates of the vector `v` in which the conic is the unit circle.
fn unit_space<P: Point>(c: &Conic<P>, v: P) -> mf_math::DVec2 {
    mf_math::DVec2::new(v.dot(c.ax) / c.ax.dot(c.ax), v.dot(c.ay) / c.ay.dot(c.ay))
}

fn radius<P: Point>(c: &Conic<P>, tol: &Tol) -> Option<f64> {
    let (a, b) = (c.ax.length(), c.ay.length());
    ((a - b).abs() <= tol.linear).then_some(0.5 * (a + b))
}

/// Pushes a contact at the point `p` if both curves pass it.
fn contact<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    p: P,
    tangent: bool,
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) {
    let ((s, da), (t, db)) = (a.project(p, opts), b.project(p, opts));
    let gap = (a.eval(s) - b.eval(t)).length();
    if da <= tol.linear && db <= tol.linear && gap <= tol.linear {
        out.push(Raw { s, t, gap, tangent });
    }
}

/// Appends the contacts and returns true, or returns false if the pair has no
/// closed form.
pub(crate) fn solve<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<bool, GeomError> {
    match (&a.shape, &b.shape) {
        (
            Shape::Line {
                origin: o1,
                dir: d1,
            },
            Shape::Line {
                origin: o2,
                dir: d2,
            },
        ) => {
            let sin = d1.turn(*d2).abs();
            if sin > tol.angular {
                let w = *o1 - *o2;
                let (c, e, f) = (d1.dot(*d2), d1.dot(w), d2.dot(w));
                let s = (c * f - e) / (sin * sin);
                let t = c * s + f;
                let gap = (a.eval(s) - b.eval(t)).length();
                if gap <= tol.linear {
                    out.push(Raw::new(s, t, gap));
                }
            }
            Ok(true)
        }
        (Shape::Line { origin, dir }, Shape::Conic(c)) => {
            line_conic(a, b, (*origin, *dir), c, false, tol, opts, out)
        }
        (Shape::Conic(c), Shape::Line { origin, dir }) => {
            line_conic(b, a, (*origin, *dir), c, true, tol, opts, out)
        }
        (Shape::Conic(c1), Shape::Conic(c2)) => conics(a, b, c1, c2, tol, opts, out),
        _ => Ok(false),
    }
}

#[allow(clippy::too_many_arguments)]
fn line_conic<P: Point>(
    line: &Arc<P>,
    conic: &Arc<P>,
    (origin, dir): (P, P),
    c: &Conic<P>,
    swapped: bool,
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<bool, GeomError> {
    let ends = [line.range.lo, line.range.hi];
    if ends
        .iter()
        .any(|&t| off_plane(c, line.eval(t)) > tol.linear)
    {
        return Ok(false);
    }
    let mut found = Vec::new();
    if let Some(r) = radius(c, tol) {
        let s0 = (c.center - origin).dot(dir);
        let foot = origin + dir * s0;
        let h = (foot - c.center).length();
        if (h - r).abs() <= tol.linear {
            contact(line, conic, foot, true, tol, opts, &mut found);
        } else if h < r {
            let w = ((r - h) * (r + h)).sqrt();
            for s in [s0 - w, s0 + w] {
                contact(line, conic, origin + dir * s, false, tol, opts, &mut found);
            }
        }
    } else {
        let (p, q) = (unit_space(c, origin - c.center), unit_space(c, dir));
        let qq = q.length_squared();
        if qq > 0.0 {
            let s0 = -p.dot(q) / qq;
            let w = ((1.0 - (p + q * s0).length_squared()).max(0.0) / qq).sqrt();
            let window = (line.range.lo, line.range.hi);
            let bounds = conic.window(conic.range.lo, conic.range.hi);
            for s in [s0 - w, s0, s0 + w] {
                let s = line.range.clamp(s);
                let t = conic.project(line.eval(s), opts).0;
                found.extend(polish(line, conic, (s, t), window, bounds, tol, opts)?);
            }
        }
    }
    out.extend(found.into_iter().map(|r| {
        if swapped {
            Raw {
                s: r.t,
                t: r.s,
                ..r
            }
        } else {
            r
        }
    }));
    Ok(true)
}

fn conics<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    c1: &Conic<P>,
    c2: &Conic<P>,
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<bool, GeomError> {
    let extremes = [
        c2.center + c2.ax,
        c2.center - c2.ax,
        c2.center + c2.ay,
        c2.center - c2.ay,
    ];
    if extremes.iter().any(|&p| off_plane(c1, p) > tol.linear) {
        return Ok(false);
    }
    let offset = c2.center - c1.center;
    if let (Some(r1), Some(r2)) = (radius(c1, tol), radius(c2, tol)) {
        let d = offset.length();
        let Some(u) = offset.unit().filter(|_| d > tol.linear) else {
            return Ok(true);
        };
        let outer = (d - (r1 + r2)).abs() <= tol.linear;
        let inner = (d - (r1 - r2).abs()).abs() <= tol.linear;
        let along = (d * d + (r1 - r2) * (r1 + r2)) / (2.0 * d);
        if outer || inner {
            // Both circles cross the line of centres here.
            let side = if along < 0.0 { -1.0 } else { 1.0 };
            let p = c1.center + u * (side * r1);
            let q = c2.center + (p - c2.center).unit().unwrap_or(u) * r2;
            contact(a, b, (p + q) * 0.5, true, tol, opts, out);
        } else if d < r1 + r2 && d > (r1 - r2).abs() {
            let across = |e: P| (e - u * e.dot(u)).unit();
            let (x, y) = (across(c1.ax), across(c1.ay));
            let longer = |v: P| (v - u * v.dot(u)).length();
            let v = if longer(c1.ax) >= longer(c1.ay) { x } else { y };
            if let Some(v) = v {
                let h = ((r1 - along) * (r1 + along)).max(0.0).sqrt();
                for side in [-h, h] {
                    let p = c1.center + u * along + v * side;
                    contact(a, b, p, false, tol, opts, out);
                }
            }
        }
        return Ok(true);
    }
    // The first conic in the unit-circle space of the second.
    let k = trig::squared_distance(
        unit_space(c2, c1.center - c2.center),
        unit_space(c2, c1.ax),
        unit_space(c2, c1.ay),
        1.0,
    );
    let wa = a.window(a.range.lo, a.range.hi);
    let wb = b.window(b.range.lo, b.range.hi);
    for s in trig::candidates(k) {
        let s = a.project(c1.eval(s), opts).0;
        let t = b.project(a.eval(s), opts).0;
        out.extend(polish(a, b, (s, t), wa, wb, tol, opts)?);
    }
    Ok(true)
}
