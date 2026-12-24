//! The geometry of dimensions: what each measures, where its value is written,
//! and which dimension a choice of elements calls for.

use std::f64::consts::PI;

use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintKind, EntityId, Geometry, Sketch};

/// The sine below which two measured lines are parallel: round-off.
const PARALLEL_SINE: f64 = 1e-9;
/// The sine below which two picked lines are measured as parallel, loose
/// enough for lines a solve has made parallel.
const MEASURED_PARALLEL: f64 = 1e-6;

/// How a distance is measured, or a circle dimensioned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Measure {
    /// What the elements call for.
    #[default]
    Auto,
    Horizontal,
    Vertical,
    Radius,
    Diameter,
}

impl Measure {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Horizontal,
        Self::Vertical,
        Self::Radius,
        Self::Diameter,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Radius => "radius",
            Self::Diameter => "diameter",
        }
    }
}

/// An element as the dimension sees it.
#[derive(Debug, Clone, Copy)]
enum Item {
    Point(EntityId, DVec2),
    Line(EntityId, EntityId, EntityId, DVec2, DVec2),
    Round(EntityId, EntityId, DVec2, bool),
    Oval(EntityId, DVec2, f64),
}

fn item(sketch: &Sketch, id: EntityId) -> Option<Item> {
    if id == super::model::ORIGIN {
        return Some(Item::Point(id, DVec2::ZERO));
    }
    let point = |p| sketch.point(p).ok();
    Some(match sketch.entity(id).ok()?.geometry {
        Geometry::Point { at } => Item::Point(id, at),
        Geometry::Line { start, end } => Item::Line(id, start, end, point(start)?, point(end)?),
        Geometry::Circle { center, .. } => Item::Round(id, center, point(center)?, false),
        Geometry::Arc { center, .. } => Item::Round(id, center, point(center)?, true),
        Geometry::Ellipse { center, angle, .. } | Geometry::EllipseArc { center, angle, .. } => {
            Item::Oval(id, point(center)?, angle)
        }
        _ => return None,
    })
}

fn foot(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let u = (b - a).normalize_or_zero();
    a + u * (p - a).dot(u)
}

/// Where the two lines meet.
pub fn vertex(p: DVec2, u: DVec2, r: DVec2, v: DVec2) -> Option<DVec2> {
    let d = u.perp_dot(v);
    (d.abs() > PARALLEL_SINE * u.length() * v.length()).then(|| p + u * ((r - p).perp_dot(v) / d))
}

fn line_of(sketch: &Sketch, id: EntityId) -> Option<(DVec2, DVec2)> {
    match item(sketch, id)? {
        Item::Line(_, _, _, a, b) => Some((a, b)),
        _ => None,
    }
}

/// The point that the position of a dimension's value is measured from.
pub fn anchor(sketch: &Sketch, kind: &ConstraintKind) -> Option<DVec2> {
    use ConstraintKind as K;
    let point = |p| sketch.point(p).ok();
    let centre = |c| match item(sketch, c)? {
        Item::Round(_, _, at, _) | Item::Oval(_, at, _) => Some(at),
        _ => None,
    };
    match *kind {
        K::Length { line, .. } => line_of(sketch, line).map(|(a, b)| (a + b) / 2.0),
        K::Distance { a, b, .. }
        | K::HorizontalDistance { a, b, .. }
        | K::VerticalDistance { a, b, .. } => Some((point(a)? + point(b)?) / 2.0),
        K::PointLineDistance { point: p, line, .. } => {
            let (a, b) = line_of(sketch, line)?;
            let p = point(p)?;
            Some((p + foot(p, a, b)) / 2.0)
        }
        K::Angle { a, b, .. } => {
            let ((p, q), (r, s)) = (line_of(sketch, a)?, line_of(sketch, b)?);
            vertex(p, q - p, r, s - r)
        }
        K::Radius { curve, .. } | K::Diameter { curve, .. } | K::SemiAxis { curve, .. } => {
            centre(curve)
        }
        _ => None,
    }
}

/// Which way along each line bounds the sector that holds `towards`.
pub fn sector(u: DVec2, v: DVec2, towards: DVec2) -> (f64, f64) {
    let d = u.perp_dot(v);
    if d == 0.0 {
        return (1.0, 1.0);
    }
    let a = towards.perp_dot(v) / d;
    let b = u.perp_dot(towards) / d;
    let sign = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
    (sign(a), sign(b))
}

/// The angle of the sector a dimension is written in, from the stored angle
/// between the two line directions; `true` if it is the supplement.
pub fn sector_of(sketch: &Sketch, kind: &ConstraintKind, place: Option<DVec2>) -> bool {
    let ConstraintKind::Angle { a, b, .. } = *kind else {
        return false;
    };
    let (Some((p, q)), Some((r, s)), Some(at)) = (line_of(sketch, a), line_of(sketch, b), place)
    else {
        return false;
    };
    let (x, y) = sector(q - p, s - r, at);
    x * y < 0.0
}

/// The number a dimension shows for its stored value.
pub fn shown(sketch: &Sketch, kind: &ConstraintKind, place: Option<DVec2>) -> f64 {
    let value = kind.value().unwrap_or_default();
    match kind {
        ConstraintKind::Angle { .. } if sector_of(sketch, kind, place) => PI - value.abs(),
        ConstraintKind::Angle { .. } => value.abs(),
        _ => value,
    }
}

/// The stored value of a typed one.
pub fn stored_value(
    sketch: &Sketch,
    kind: &ConstraintKind,
    place: Option<DVec2>,
    typed: f64,
) -> f64 {
    match kind {
        ConstraintKind::Angle { value, .. } => {
            let size = if sector_of(sketch, kind, place) {
                PI - typed
            } else {
                typed
            };
            size.copysign(*value)
        }
        _ => typed,
    }
}

/// The formula to store for a typed one, so that it drives the angle shown.
pub fn stored_formula(
    sketch: &Sketch,
    kind: &ConstraintKind,
    place: Option<DVec2>,
    typed: &str,
) -> String {
    let ConstraintKind::Angle { value, .. } = kind else {
        return typed.to_owned();
    };
    let text = if sector_of(sketch, kind, place) {
        format!("180deg - ({typed})")
    } else {
        typed.to_owned()
    };
    if *value < 0.0 {
        format!("-({text})")
    } else {
        text
    }
}

/// The typed formula behind a stored one.
pub fn typed_formula(stored: &str) -> &str {
    let mut text = stored;
    for start in ["-(", "180deg - ("] {
        if let Some(inner) = text.strip_prefix(start).and_then(|t| t.strip_suffix(')')) {
            text = inner;
        }
    }
    text
}

/// A dimension the chosen elements call for.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub kind: ConstraintKind,
    /// Lines that must stay parallel for the distance to mean anything.
    pub parallel: Option<(EntityId, EntityId)>,
}

fn proposal(kind: ConstraintKind) -> Option<Proposal> {
    Some(Proposal {
        kind,
        parallel: None,
    })
}

fn between(a: (EntityId, DVec2), b: (EntityId, DVec2), measure: Measure) -> Option<Proposal> {
    let (a, p, b, q) = (a.0, a.1, b.0, b.1);
    if a == b {
        return None;
    }
    proposal(match measure {
        Measure::Horizontal => ConstraintKind::HorizontalDistance {
            a,
            b,
            value: (q.x - p.x).abs(),
        },
        Measure::Vertical => ConstraintKind::VerticalDistance {
            a,
            b,
            value: (q.y - p.y).abs(),
        },
        _ => ConstraintKind::Distance {
            a,
            b,
            value: p.distance(q),
        },
    })
}

/// The dimension for one or two elements, its value measured. `place` is where
/// it is being put, which chooses the angle's sector and the ellipse's axis.
pub fn propose(
    sketch: &Sketch,
    picks: &[EntityId],
    measure: Measure,
    place: DVec2,
    tol: &Tol,
) -> Option<Proposal> {
    use ConstraintKind as K;
    let items: Vec<Item> = picks.iter().filter_map(|&p| item(sketch, p)).collect();
    // A circle among two elements stands for its centre.
    let centred = |i: Item| match i {
        Item::Round(_, c, at, _) => Item::Point(c, at),
        other => other,
    };
    match items.as_slice() {
        [Item::Line(line, a, b, p, q)] => match measure {
            Measure::Horizontal | Measure::Vertical => between((*a, *p), (*b, *q), measure),
            _ => proposal(K::Length {
                line: *line,
                value: p.distance(*q),
            }),
        },
        [Item::Round(curve, _, _, arc)] => {
            let curve = *curve;
            let radius = sketch.radius(curve).ok()?;
            let diameter = match measure {
                Measure::Diameter => true,
                Measure::Radius => false,
                _ => !arc,
            };
            proposal(if diameter {
                K::Diameter {
                    curve,
                    value: 2.0 * radius,
                }
            } else {
                K::Radius {
                    curve,
                    value: radius,
                }
            })
        }
        [Item::Oval(curve, centre, angle)] => {
            let x = DVec2::from_angle(*angle);
            let towards = place - *centre;
            let y = towards.dot(x.perp()).abs() > towards.dot(x).abs();
            let (rx, ry) = match sketch.entity(*curve).ok()?.geometry {
                Geometry::Ellipse {
                    radius_x, radius_y, ..
                }
                | Geometry::EllipseArc {
                    radius_x, radius_y, ..
                } => (radius_x, radius_y),
                _ => return None,
            };
            proposal(K::SemiAxis {
                curve: *curve,
                y,
                value: if y { ry } else { rx },
            })
        }
        [first, second] => match (centred(*first), centred(*second)) {
            (Item::Point(a, p), Item::Point(b, q)) => between((a, p), (b, q), measure),
            (Item::Point(point, p), Item::Line(line, _, _, a, b))
            | (Item::Line(line, _, _, a, b), Item::Point(point, p)) => {
                proposal(K::PointLineDistance {
                    point,
                    line,
                    value: p.distance(foot(p, a, b)),
                })
            }
            (Item::Line(a, _, _, p, q), Item::Line(b, start, _, r, s)) => {
                let (u, v) = (q - p, s - r);
                let cross = u.perp_dot(v);
                if cross.abs() <= MEASURED_PARALLEL * u.length() * v.length() {
                    return Some(Proposal {
                        kind: K::PointLineDistance {
                            point: start,
                            line: a,
                            value: r.distance(foot(r, p, q)),
                        },
                        parallel: Some((a, b)),
                    });
                }
                let value = cross.atan2(u.dot(v));
                // In order, so that the stored angle is positive.
                let (a, b) = if value >= -tol.angular {
                    (a, b)
                } else {
                    (b, a)
                };
                proposal(K::Angle {
                    a,
                    b,
                    value: value.abs(),
                })
            }
            _ => None,
        },
        _ => None,
    }
}
