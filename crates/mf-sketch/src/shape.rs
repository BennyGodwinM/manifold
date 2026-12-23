//! The geometric curve of an entity.

use std::f64::consts::TAU;

use mf_geom::{Circle2, Curve2, Ellipse2, Line2, NurbsCurve2, ParamCurve};
use mf_math::angle::normalize_positive;
use mf_math::{DVec2, Interval, Tol};

use crate::entity::Geometry;
use crate::error::SketchError;
use crate::sketch::Sketch;

/// A curve with the parameter range an entity covers, `lo` at its start.
#[derive(Debug, Clone)]
pub(crate) struct Shape {
    pub curve: Curve2,
    pub range: Interval,
    /// Start and end, `None` for a closed curve.
    pub ends: Option<[DVec2; 2]>,
}

pub(crate) enum Built {
    Curve(Shape),
    Zero,
    Invalid,
}

fn done(curve: Curve2, lo: f64, hi: f64, ends: Option<[DVec2; 2]>) -> Built {
    Built::Curve(Shape {
        curve,
        range: Interval { lo, hi },
        ends,
    })
}

/// Ellipse with the major axis first, as the kernel wants it.
fn ellipse(center: DVec2, radius_x: f64, radius_y: f64, angle: f64) -> Option<Ellipse2> {
    let x = DVec2::from_angle(angle);
    let (x, major, minor) = if radius_x >= radius_y {
        (x, radius_x, radius_y)
    } else {
        (x.perp(), radius_y, radius_x)
    };
    Ellipse2::new(center, x, major, minor, false).ok()
}

/// Curve through control data, closed when its ends meet.
fn spline(curve: NurbsCurve2, tol: &Tol) -> Built {
    let d = curve.domain();
    let (a, b) = (curve.eval(d.lo), curve.eval(d.hi));
    let ends = (a.distance(b) > tol.linear).then_some([a, b]);
    done(Curve2::Nurbs(curve), d.lo, d.hi, ends)
}

pub(crate) fn build(s: &Sketch, g: &Geometry, tol: &Tol) -> Result<Built, SketchError> {
    let points = |ids: &[crate::entity::EntityId]| -> Result<Vec<DVec2>, SketchError> {
        ids.iter().map(|&p| s.point(p)).collect()
    };
    let built = match *g {
        Geometry::Point { .. } => Built::Invalid,
        Geometry::Line { start, end } => {
            let (a, b) = (s.point(start)?, s.point(end)?);
            let length = a.distance(b);
            if length <= tol.linear {
                Built::Zero
            } else {
                match Line2::through(a, b) {
                    Ok(c) if length.is_finite() => done(Curve2::Line(c), 0.0, length, Some([a, b])),
                    _ => Built::Invalid,
                }
            }
        }
        Geometry::Arc {
            center,
            start,
            end,
            ccw,
        } => {
            let (c, a, b) = (s.point(center)?, s.point(start)?, s.point(end)?);
            let (u, v) = (a - c, b - c);
            let r = u.length();
            if r <= tol.linear || a.distance(b) <= tol.linear {
                Built::Zero
            } else if (v.length() - r).abs() > tol.linear {
                Built::Invalid
            } else {
                let turn = u.perp_dot(v).atan2(u.dot(v));
                let sweep = normalize_positive(if ccw { turn } else { -turn });
                match Circle2::new(c, u, r, !ccw) {
                    Ok(k) if sweep > 0.0 => done(Curve2::Circle(k), 0.0, sweep, Some([a, b])),
                    _ => Built::Invalid,
                }
            }
        }
        Geometry::Circle { center, radius } => {
            if radius <= tol.linear {
                Built::Zero
            } else {
                match Circle2::new(s.point(center)?, DVec2::X, radius, false) {
                    Ok(k) => done(Curve2::Circle(k), 0.0, TAU, None),
                    Err(_) => Built::Invalid,
                }
            }
        }
        Geometry::Ellipse {
            center,
            radius_x,
            radius_y,
            angle,
        } => {
            if radius_x.min(radius_y) <= tol.linear {
                Built::Zero
            } else {
                match ellipse(s.point(center)?, radius_x, radius_y, angle) {
                    Some(k) => done(Curve2::Ellipse(k), 0.0, TAU, None),
                    None => Built::Invalid,
                }
            }
        }
        Geometry::EllipseArc {
            center,
            radius_x,
            radius_y,
            angle,
            start,
            end,
        } => {
            let (c, a, b) = (s.point(center)?, s.point(start)?, s.point(end)?);
            if radius_x.min(radius_y) <= tol.linear || a.distance(b) <= tol.linear {
                return Ok(Built::Zero);
            }
            let Some(k) = ellipse(c, radius_x, radius_y, angle) else {
                return Ok(Built::Invalid);
            };
            let at = |p: DVec2| {
                let q = p - k.center();
                let x = k.x_dir();
                (x.perp_dot(q) / k.minor()).atan2(x.dot(q) / k.major())
            };
            let (lo, hi) = (at(a), at(b));
            let off = |p: DVec2, t: f64| k.eval(t).distance(p) > tol.linear * 2.0;
            let sweep = normalize_positive(hi - lo);
            if off(a, lo) || off(b, hi) || sweep <= 0.0 {
                Built::Invalid
            } else {
                let lo = normalize_positive(lo);
                done(Curve2::Ellipse(k), lo, lo + sweep, Some([a, b]))
            }
        }
        Geometry::Spline { points: ref ids } => {
            let data = points(ids)?;
            let chord: f64 = data.windows(2).map(|w| w[0].distance(w[1])).sum();
            if chord <= tol.linear {
                Built::Zero
            } else {
                match NurbsCurve2::interpolate(&data, (data.len() - 1).min(3), tol) {
                    Ok(k) => spline(k, tol),
                    Err(_) => Built::Invalid,
                }
            }
        }
        Geometry::ControlSpline {
            ref control,
            ref knots,
            degree,
        } => {
            let data = points(control)?;
            let chord: f64 = data.windows(2).map(|w| w[0].distance(w[1])).sum();
            if chord <= tol.linear {
                Built::Zero
            } else {
                match NurbsCurve2::new(degree, knots.clone(), data, None) {
                    Ok(k) => spline(k, tol),
                    Err(_) => Built::Invalid,
                }
            }
        }
    };
    Ok(built)
}
