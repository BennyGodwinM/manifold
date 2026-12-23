//! Geometric constraints of a selection, as in "Constraints Defined in Dialog
//! Box": which kinds apply, and the operations that make them.

use std::collections::BTreeSet;

use mf_sketch::{ConstraintKind as K, EntityId, Geometry, Sketch};
use serde_json::Value;

use super::build::Builder;
use super::constrain::materialize;
use super::model::{Model, ORIGIN};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Geo {
    Fix,
    Horizontal,
    Vertical,
    Coincidence,
    Concentricity,
    Tangency,
    Parallel,
    Perpendicular,
    Midpoint,
    Equidistant,
    Symmetry,
    Equal,
    OnCurve,
}

impl Geo {
    pub const ALL: [Self; 13] = [
        Self::Fix,
        Self::Horizontal,
        Self::Vertical,
        Self::Coincidence,
        Self::Concentricity,
        Self::Tangency,
        Self::Parallel,
        Self::Perpendicular,
        Self::Midpoint,
        Self::Equidistant,
        Self::Symmetry,
        Self::Equal,
        Self::OnCurve,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Fix => "fix",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Coincidence => "coincidence",
            Self::Concentricity => "concentricity",
            Self::Tangency => "tangency",
            Self::Parallel => "parallel",
            Self::Perpendicular => "perpendicular",
            Self::Midpoint => "midpoint",
            Self::Equidistant => "equidistant",
            Self::Symmetry => "symmetry",
            Self::Equal => "equal",
            Self::OnCurve => "on_curve",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.id() == id)
    }

    pub fn label(self) -> String {
        format!("sketch.geo.{}", self.id())
    }
}

/// The selection sorted by what it is, each list in picking order.
#[derive(Default)]
struct Classes {
    points: Vec<EntityId>,
    lines: Vec<EntityId>,
    rounds: Vec<EntityId>,
    ovals: Vec<EntityId>,
    others: Vec<EntityId>,
}

fn classes(sketch: &Sketch, picks: &[EntityId]) -> Classes {
    let mut c = Classes::default();
    for &id in picks {
        if id == ORIGIN {
            c.points.push(id);
            continue;
        }
        let Ok(e) = sketch.entity(id) else { continue };
        match e.geometry {
            Geometry::Point { .. } => c.points.push(id),
            Geometry::Line { .. } => c.lines.push(id),
            Geometry::Circle { .. } | Geometry::Arc { .. } => c.rounds.push(id),
            Geometry::Ellipse { .. } | Geometry::EllipseArc { .. } => c.ovals.push(id),
            _ => c.others.push(id),
        }
    }
    c
}

/// What a kind of constraint would add.
#[derive(Debug, Clone)]
enum Step {
    Add(K),
    /// A point halfway between two others.
    Halfway {
        point: EntityId,
        a: EntityId,
        b: EntityId,
    },
}

fn chain(ids: &[EntityId], make: impl Fn(EntityId, EntityId) -> K) -> Vec<Step> {
    ids.windows(2)
        .map(|w| Step::Add(make(w[0], w[1])))
        .collect()
}

fn ends(sketch: &Sketch, line: EntityId) -> Option<[EntityId; 2]> {
    sketch.entity(line).ok()?.geometry.end_points()
}

/// The point of three lying closest to halfway between the other two.
fn halfway(sketch: &Sketch, p: &[EntityId]) -> Option<Step> {
    let at = |id| {
        if id == ORIGIN {
            Some(mf_math::DVec2::ZERO)
        } else {
            sketch.point(id).ok()
        }
    };
    let off = |i: usize| {
        let (m, a, b) = (at(p[i])?, at(p[(i + 1) % 3])?, at(p[(i + 2) % 3])?);
        Some((m.distance((a + b) / 2.0), i))
    };
    let (_, i) = (0..3).filter_map(off).min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(Step::Halfway {
        point: p[i],
        a: p[(i + 1) % 3],
        b: p[(i + 2) % 3],
    })
}

/// The mirror line: the construction line, else the last one picked.
fn axis(sketch: &Sketch, lines: &[EntityId]) -> Option<EntityId> {
    lines
        .iter()
        .rev()
        .find(|&&l| sketch.entity(l).is_ok_and(|e| e.construction))
        .or(lines.last())
        .copied()
}

fn symmetry(sketch: &Sketch, c: &Classes) -> Option<Vec<Step>> {
    let line = axis(sketch, &c.lines)?;
    let rest: Vec<EntityId> = c.lines.iter().copied().filter(|&l| l != line).collect();
    let pair = |a, b| Step::Add(K::Symmetric { a, b, line });
    match (c.points.as_slice(), rest.as_slice(), c.rounds.as_slice()) {
        ([a, b], [], []) => Some(vec![pair(*a, *b)]),
        ([], [p, q], []) => {
            let (p, q) = (ends(sketch, *p)?, ends(sketch, *q)?);
            // Ends are paired by which lie nearer to each other's image.
            let image = |x: EntityId| {
                let (s, t) = ends(sketch, line).map(|e| (e[0], e[1]))?;
                let (s, t, x) = (
                    sketch.point(s).ok()?,
                    sketch.point(t).ok()?,
                    sketch.point(x).ok()?,
                );
                let u = (t - s).normalize_or_zero();
                Some(s + u * (2.0 * (x - s).dot(u)) - (x - s))
            };
            let near = |x, y| Some(image(x)?.distance(sketch.point(y).ok()?));
            let straight = near(p[0], q[0])? + near(p[1], q[1])?;
            let crossed = near(p[0], q[1])? + near(p[1], q[0])?;
            let q = if crossed < straight { [q[1], q[0]] } else { q };
            Some(vec![pair(p[0], q[0]), pair(p[1], q[1])])
        }
        ([], [], [a, b]) => {
            let centre = |id| sketch.entity(id).ok()?.geometry.points().first().copied();
            Some(vec![
                pair(centre(*a)?, centre(*b)?),
                Step::Add(K::EqualRadius { a: *a, b: *b }),
            ])
        }
        _ => None,
    }
}

fn steps(sketch: &Sketch, picks: &[EntityId], geo: Geo) -> Option<Vec<Step>> {
    let c = classes(sketch, picks);
    let total = picks.len();
    let (np, nl, nr, no) = (c.points.len(), c.lines.len(), c.rounds.len(), c.ovals.len());
    let only = |n: usize| n == total && total > 0;
    let out: Vec<Step> = match geo {
        Geo::Fix => picks
            .iter()
            .filter(|&&id| id != ORIGIN)
            .map(|&entity| {
                Step::Add(K::Fix {
                    entity,
                    values: Vec::new(),
                })
            })
            .collect(),
        Geo::Horizontal if only(nl) => c
            .lines
            .iter()
            .map(|&line| Step::Add(K::Horizontal { line }))
            .collect(),
        Geo::Vertical if only(nl) => c
            .lines
            .iter()
            .map(|&line| Step::Add(K::Vertical { line }))
            .collect(),
        Geo::Coincidence if total == 2 && np == 2 => {
            chain(&c.points, |a, b| K::Coincident { a, b })
        }
        Geo::Coincidence if total == 2 && nl == 2 => chain(&c.lines, |a, b| K::Collinear { a, b }),
        Geo::Coincidence | Geo::OnCurve if np >= 1 && nl + nr + no == 1 && total == np + 1 => {
            let curve = [&c.lines, &c.rounds, &c.ovals]
                .iter()
                .find_map(|v| v.first().copied())?;
            c.points
                .iter()
                .map(|&a| Step::Add(K::Coincident { a, b: curve }))
                .collect()
        }
        Geo::Concentricity if only(nr + no) && total >= 2 => {
            let all: Vec<EntityId> = c.rounds.iter().chain(&c.ovals).copied().collect();
            chain(&all, |a, b| K::Concentric { a, b })
        }
        Geo::Tangency if total == 2 && nr >= 1 && nr + nl == 2 => {
            let all: Vec<EntityId> = c.lines.iter().chain(&c.rounds).copied().collect();
            chain(&all, |a, b| K::Tangent { a, b })
        }
        Geo::Parallel if only(nl) && total >= 2 => chain(&c.lines, |a, b| K::Parallel { a, b }),
        Geo::Perpendicular if only(nl) && total == 2 => {
            chain(&c.lines, |a, b| K::Perpendicular { a, b })
        }
        Geo::Midpoint if total == 2 && np == 1 && nl == 1 => vec![Step::Add(K::Midpoint {
            point: c.points[0],
            line: c.lines[0],
        })],
        Geo::Equidistant if only(np) && total == 3 => vec![halfway(sketch, &c.points)?],
        Geo::Symmetry => symmetry(sketch, &c)?,
        Geo::Equal if only(nl) && total >= 2 => chain(&c.lines, |a, b| K::EqualLength { a, b }),
        Geo::Equal if only(nr) && total >= 2 => chain(&c.rounds, |a, b| K::EqualRadius { a, b }),
        _ => return None,
    };
    (!out.is_empty()).then_some(out)
}

/// Whether the kind applies to the selection.
pub fn applies(sketch: &Sketch, picks: &[EntityId], geo: Geo) -> bool {
    steps(sketch, picks, geo).is_some()
}

/// Whether the sketch already demands everything the kind would add.
pub fn present(sketch: &Sketch, picks: &[EntityId], geo: Geo) -> bool {
    let same = |a: &K, b: &K| {
        let set = |k: &K| k.entities().into_iter().collect::<BTreeSet<_>>();
        std::mem::discriminant(a) == std::mem::discriminant(b) && set(a) == set(b)
    };
    steps(sketch, picks, geo).is_some_and(|steps| {
        steps.iter().all(|s| match s {
            Step::Add(kind) => sketch.constraints().any(|(_, c)| same(&c.kind, kind)),
            Step::Halfway { .. } => false,
        })
    })
}

/// The operations that add all the kinds at once.
pub fn operations(model: &Model, picks: &[EntityId], geos: &[Geo]) -> Option<Vec<Value>> {
    let mut b = Builder::new(model.sketch.clone(), false, false);
    let ids = materialize(&mut b, model, picks)?;
    for &geo in geos {
        if present(&b.sketch, &ids, geo) {
            continue;
        }
        for step in steps(&b.sketch, &ids, geo)? {
            match step {
                Step::Add(kind) => b.constrain(kind),
                Step::Halfway { point, a, b: other } => {
                    let line = b.line(a, other)?;
                    b.set_construction(line, true);
                    b.constrain(K::Midpoint { point, line });
                }
            }
        }
    }
    (!b.ops.is_empty()).then_some(b.ops)
}
