//! The operation tools: what each does with the elements and positions picked.
//! A click either takes something or runs one `sketch.edit`; the preview is
//! what the click would do.

mod tools;

use mf_math::{DVec2, Tol};
use mf_sketch::{EntityId, Geometry};
use serde_json::{Value, json};

use super::model::Model;
use super::operate_offset::offset;
use super::typed::{Field, Locks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Corner,
    Chamfer,
    Trim,
    QuickTrim,
    Break,
    Extend,
    Offset,
    Mirror,
    Symmetry,
    Translate,
    Rotate,
    Scale,
}

impl Op {
    pub const ALL: [Self; 12] = [
        Self::Corner,
        Self::Chamfer,
        Self::Trim,
        Self::QuickTrim,
        Self::Break,
        Self::Extend,
        Self::Offset,
        Self::Mirror,
        Self::Symmetry,
        Self::Translate,
        Self::Rotate,
        Self::Scale,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Corner => "corner",
            Self::Chamfer => "chamfer",
            Self::Trim => "trim",
            Self::QuickTrim => "quick_trim",
            Self::Break => "break",
            Self::Extend => "extend",
            Self::Offset => "offset",
            Self::Mirror => "mirror",
            Self::Symmetry => "symmetry",
            Self::Translate => "translate",
            Self::Rotate => "rotate",
            Self::Scale => "scale",
        }
    }

    /// Works on a set of elements chosen first.
    fn on_set(self) -> bool {
        matches!(
            self,
            Self::Mirror | Self::Symmetry | Self::Translate | Self::Rotate | Self::Scale
        )
    }
}

/// The settings the operations read.
#[derive(Debug, Clone)]
pub struct Choices {
    /// `all`, `first` or `none`.
    pub corner_trim: String,
    pub two_lengths: bool,
    /// Degrees.
    pub chamfer_angle: f64,
    pub trim_both: bool,
    pub keep_piece: bool,
    pub offset_both: bool,
    pub duplicate: bool,
    pub mirror_symmetry: bool,
    pub tol: Tol,
}

#[derive(Debug, Clone)]
pub struct Operation {
    pub op: Op,
    pub repeat: bool,
    /// The elements the set operations act on.
    pub set: Vec<EntityId>,
    /// Elements picked for their place in the operation, and where.
    pub picks: Vec<(EntityId, DVec2)>,
    /// Positions given: base and reference points.
    pub anchors: Vec<DVec2>,
}

/// What a click at a position does.
pub enum Outcome {
    /// Nothing is there to take.
    Nothing,
    /// The tool takes it and waits for more.
    Take(Operation),
    /// The operations to run.
    Run(Vec<Value>),
}

/// The nearest curve or point within reach.
pub(super) fn element(model: &Model, at: DVec2, reach: f64) -> Option<EntityId> {
    super::extra::pick_at(model, at, reach, &Tol::default())
        .filter(|&id| id != super::model::ORIGIN)
}

fn curve(model: &Model, at: DVec2, reach: f64) -> Option<EntityId> {
    model
        .curves
        .iter()
        .map(|c| (c.closest(at).1.distance(at), c.id))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

fn geometry(model: &Model, id: EntityId) -> Option<&Geometry> {
    model.sketch.entity(id).ok().map(|e| &e.geometry)
}

fn leg(model: &Model, id: EntityId) -> bool {
    matches!(
        geometry(model, id),
        Some(Geometry::Line { .. } | Geometry::Arc { .. })
    )
}

/// The two curves that end on a point, each with a position away from it.
fn corner_at(model: &Model, point: EntityId) -> Option<[(EntityId, DVec2); 2]> {
    let ends: Vec<(EntityId, DVec2)> = model
        .curves
        .iter()
        .filter(|c| {
            leg(model, c.id)
                && geometry(model, c.id)
                    .and_then(Geometry::end_points)
                    .is_some_and(|e| e.contains(&point))
        })
        .map(|c| (c.id, c.eval((c.range.lo + c.range.hi) / 2.0)))
        .collect();
    ends.try_into().ok()
}

/// Where two picked lines meet and the angle between the sides picked.
fn vertex(model: &Model, picks: &[(EntityId, DVec2)]) -> Option<(DVec2, f64)> {
    let line = |id| match geometry(model, id)? {
        Geometry::Line { start, end } => Some((model.point(*start)?, model.point(*end)?)),
        _ => None,
    };
    let [(a, pa), (b, pb)] = picks else {
        return None;
    };
    let ((p, q), (r, s)) = (line(*a)?, line(*b)?);
    let v = super::measure::vertex(p, q - p, r, s - r)?;
    let angle = (*pa - v).angle_to(*pb - v).abs();
    Some((v, angle))
}

impl Operation {
    pub fn new(op: Op, repeat: bool, selected: &[EntityId]) -> Self {
        Self {
            op,
            repeat,
            set: if op.on_set() || op == Op::Offset {
                selected.to_vec()
            } else {
                Vec::new()
            },
            picks: Vec::new(),
            anchors: Vec::new(),
        }
    }

    /// Back to the start, for a repeated tool.
    pub fn reset(&mut self) {
        self.set.clear();
        self.picks.clear();
        self.anchors.clear();
    }

    /// Ready for the last click.
    fn ready(&self) -> bool {
        match self.op {
            Op::Corner | Op::Chamfer => self.picks.len() == 2,
            Op::Offset => !self.set.is_empty(),
            _ => false,
        }
    }

    pub fn fields(&self, c: &Choices) -> &'static [Field] {
        match self.op {
            Op::Corner if self.ready() => &[Field::Radius],
            Op::Chamfer if self.ready() && c.two_lengths => &[Field::Length, Field::Second],
            Op::Chamfer if self.ready() => &[Field::Length, Field::Angle],
            Op::Offset if self.ready() => &[Field::Distance, Field::Copies],
            Op::Translate if !self.anchors.is_empty() && c.duplicate => {
                &[Field::Length, Field::Angle, Field::Copies]
            }
            Op::Translate if !self.anchors.is_empty() => &[Field::Length, Field::Angle],
            Op::Rotate if !self.anchors.is_empty() && c.duplicate => &[Field::Angle, Field::Copies],
            Op::Rotate if !self.anchors.is_empty() => &[Field::Angle],
            Op::Scale if !self.anchors.is_empty() && c.duplicate => &[Field::Factor, Field::Copies],
            Op::Scale if !self.anchors.is_empty() => &[Field::Factor],
            _ => &[],
        }
    }

    pub fn prompt(&self) -> String {
        let stage = match self.op {
            Op::Corner | Op::Chamfer => ["first", "second", "place"][self.picks.len().min(2)],
            Op::Trim => ["first", "second"][self.picks.len().min(1)],
            Op::Offset => ["first", "place"][usize::from(self.ready())],
            Op::Mirror | Op::Symmetry => ["first", "place"][usize::from(!self.set.is_empty())],
            Op::Translate | Op::Rotate | Op::Scale if self.set.is_empty() => "first",
            Op::Translate | Op::Rotate | Op::Scale => {
                ["second", "place", "third"][self.anchors.len().min(2)]
            }
            _ => "first",
        };
        format!("sketch.prompt.{}.{stage}", self.op.id())
    }

    fn taking(&self, change: impl FnOnce(&mut Self)) -> Outcome {
        let mut next = self.clone();
        change(&mut next);
        Outcome::Take(next)
    }

    pub fn click(
        &self,
        model: &Model,
        at: DVec2,
        reach: f64,
        locks: &Locks,
        c: &Choices,
    ) -> Result<Outcome, String> {
        Ok(match self.op {
            Op::Corner | Op::Chamfer => self.corner(model, at, reach, locks, c),
            Op::Trim => match curve(model, at, reach).filter(|&id| leg(model, id)) {
                Some(id) => match self.picks.first() {
                    Some(&(a, pick)) if a != id => Outcome::Run(vec![json!({
                        "op": "trim_corner", "a": a, "pick_a": pick,
                        "b": id, "pick_b": at, "both": c.trim_both,
                    })]),
                    _ => self.taking(|n| n.picks = vec![(id, at)]),
                },
                None => Outcome::Nothing,
            },
            Op::QuickTrim => match curve(model, at, reach) {
                Some(id) => {
                    let op = if c.keep_piece { "break_piece" } else { "trim" };
                    Outcome::Run(vec![json!({"op": op, "entity": id, "pick": at})])
                }
                None => Outcome::Nothing,
            },
            Op::Break => match curve(model, at, reach) {
                Some(id) => Outcome::Run(vec![json!({"op": "break", "entity": id, "at": at})]),
                None => Outcome::Nothing,
            },
            Op::Extend => curve(model, at, reach)
                .and_then(|id| {
                    let [a, b] = geometry(model, id)?.end_points()?;
                    let nearer = model.point(a)?.distance(at) <= model.point(b)?.distance(at);
                    let end = if nearer { "start" } else { "end" };
                    Some(Outcome::Run(vec![
                        json!({"op": "extend", "entity": id, "end": end}),
                    ]))
                })
                .unwrap_or(Outcome::Nothing),
            Op::Offset => {
                if self.set.is_empty() {
                    match curve(model, at, reach) {
                        Some(id) => self.taking(|n| n.set = vec![id]),
                        None => Outcome::Nothing,
                    }
                } else {
                    Outcome::Run(offset(model, &self.set, at, locks, c)?)
                }
            }
            Op::Mirror | Op::Symmetry => self.mirror(model, at, reach, c),
            Op::Translate | Op::Rotate | Op::Scale => self.transform(model, at, reach, locks, c),
        })
    }
}
