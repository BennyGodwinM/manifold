//! The drawing tools, each a small state machine: clicks in, operations and a
//! preview out. Nothing here touches the document.

use mf_math::{DVec2, Tol};
use mf_sketch::{EntityId, Geometry, Sketch};
use serde_json::Value;

mod aim;
mod shapes;

use super::build::Builder;
use super::model::Model;
use super::snap::Snap;
use super::typed::{Field, Locks};

/// The sine below which two directions are parallel: round-off.
const PARALLEL_SINE: f64 = 1e-12;
/// The same for an arc through three picked points, which a pointer cannot
/// place closer to a straight line than this and still mean an arc.
const STRAIGHT_ARC: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Point,
    Line,
    Profile,
    Rectangle,
    CentredRectangle,
    Circle,
    Circle3,
    Arc,
    Arc3,
    Ellipse,
    Spline,
}

impl Tool {
    pub fn id(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Line => "line",
            Self::Profile => "profile",
            Self::Rectangle => "rectangle",
            Self::CentredRectangle => "centred_rectangle",
            Self::Circle => "circle",
            Self::Circle3 => "circle3",
            Self::Arc => "arc",
            Self::Arc3 => "arc3",
            Self::Ellipse => "ellipse",
            Self::Spline => "spline",
        }
    }
}

/// The last segment of a profile, from which the next one starts.
#[derive(Debug, Clone, Copy)]
pub struct Chain {
    pub point: EntityId,
    pub at: DVec2,
    pub curve: EntityId,
    /// The first point of the profile, which closes it.
    pub first: EntityId,
}

#[derive(Debug, Clone)]
pub struct Active {
    pub tool: Tool,
    /// Stays active after one shape.
    pub repeat: bool,
    pub anchors: Vec<Snap>,
    pub chain: Option<Chain>,
    /// The next segment of a profile is a tangent arc.
    pub tangent_arc: bool,
    /// Angle swept since the arc's start point, and the pointer angle last seen.
    sweep: f64,
    last_angle: f64,
    /// Which coordinates of the first point were typed.
    typed_first: [bool; 2],
    /// The first axis of an ellipse was typed.
    typed_axis: bool,
}

/// Settings of one click.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub detect: bool,
    pub dimensions: bool,
    pub construction: bool,
    pub tol: Tol,
}

/// What a click did.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Operations for one `sketch.edit`.
    pub ops: Vec<Value>,
    /// The shape is finished.
    pub done: bool,
}

/// Centre of the circle through three points.
pub fn circumcentre(a: DVec2, b: DVec2, c: DVec2) -> Option<DVec2> {
    let (u, v) = (b - a, c - a);
    let d = 2.0 * u.perp_dot(v);
    if d.abs() <= PARALLEL_SINE * u.length() * v.length() {
        return None;
    }
    let x = (v.y * u.length_squared() - u.y * v.length_squared()) / d;
    let y = (u.x * v.length_squared() - v.x * u.length_squared()) / d;
    Some(a + DVec2::new(x, y))
}

/// The direction a profile leaves its last curve in.
fn leaving(model: &Model, chain: &Chain) -> Option<DVec2> {
    let entity = model.sketch.entity(chain.curve).ok()?;
    match entity.geometry {
        Geometry::Line { start, end } => {
            let other = if end == chain.point { start } else { end };
            (chain.at - model.point(other)?).try_normalize()
        }
        Geometry::Arc {
            center, end, ccw, ..
        } => {
            let radial = (chain.at - model.point(center)?).try_normalize()?;
            // Onwards along the arc, or back if the chain is at its start.
            let forward = if ccw { radial.perp() } else { -radial.perp() };
            Some(if end == chain.point {
                forward
            } else {
                -forward
            })
        }
        _ => None,
    }
}

/// Centre of the arc that leaves `from` along `tangent` and reaches `to`, and
/// whether it runs counter-clockwise.
fn tangent_arc(from: DVec2, tangent: DVec2, to: DVec2) -> Option<(DVec2, bool)> {
    let normal = tangent.perp();
    let chord = to - from;
    let across = normal.dot(chord);
    if across.abs() <= STRAIGHT_ARC * chord.length() {
        return None;
    }
    let radius = chord.length_squared() / (2.0 * across);
    Some((from + normal * radius, radius > 0.0))
}

impl Active {
    pub fn new(tool: Tool, repeat: bool) -> Self {
        Self {
            tool,
            repeat,
            anchors: Vec::new(),
            chain: None,
            tangent_arc: false,
            sweep: 0.0,
            last_angle: 0.0,
            typed_first: [false; 2],
            typed_axis: false,
        }
    }

    /// Back to the start of the tool.
    pub fn reset(&mut self) {
        self.anchors.clear();
        self.chain = None;
        self.sweep = 0.0;
        self.typed_first = [false; 2];
        self.typed_axis = false;
    }

    /// Something has been placed, so Escape has something to take back.
    pub fn started(&self) -> bool {
        !self.anchors.is_empty() || self.chain.is_some()
    }

    /// Number of points already given.
    pub fn stage(&self) -> usize {
        self.anchors.len() + usize::from(self.chain.is_some())
    }

    /// The point the next segment starts from.
    pub fn from(&self) -> Option<DVec2> {
        self.anchors
            .last()
            .map(|a| a.pos)
            .or_else(|| self.chain.map(|c| c.at))
    }

    fn arcing(&self) -> bool {
        self.tool == Tool::Profile && self.tangent_arc && self.chain.is_some()
    }

    /// The fields that the current stage takes.
    pub fn fields(&self) -> &'static [Field] {
        use Field::{Angle, Height, Horizontal, Length, Radius, Vertical, Width};
        match (self.tool, self.stage()) {
            (_, 0) => &[Horizontal, Vertical],
            (Tool::Line | Tool::Profile, _) if !self.arcing() => {
                &[Horizontal, Vertical, Length, Angle]
            }
            (Tool::Rectangle | Tool::CentredRectangle, _) => &[Width, Height],
            (Tool::Circle, _) => &[Radius],
            (Tool::Arc, 1) => &[Radius, Angle],
            (Tool::Arc, _) => &[Angle],
            (Tool::Ellipse, 1) => &[Radius, Angle],
            (Tool::Ellipse, _) => &[Radius],
            _ => &[Horizontal, Vertical],
        }
    }

    /// Takes the next point. `locks` are the values that were typed for it.
    pub fn click(&mut self, model: &Sketch, snap: Snap, locks: &Locks, o: &Options) -> Outcome {
        let same = |a: DVec2| a.distance(snap.pos) <= o.tol.linear;
        // A click on the last point adds nothing (the second of a double click).
        if self.from().is_some_and(same) {
            return Outcome::default();
        }
        let needed = match self.tool {
            Tool::Point => 1,
            Tool::Line | Tool::Profile | Tool::Rectangle | Tool::CentredRectangle => 2,
            Tool::Circle => 2,
            Tool::Circle3 | Tool::Arc | Tool::Arc3 | Tool::Ellipse => 3,
            Tool::Spline => usize::MAX,
        };
        if self.stage() + 1 < needed {
            if self.tool == Tool::Arc && self.anchors.len() == 1 {
                self.sweep = 0.0;
            }
            if self.stage() == 0 {
                self.typed_first =
                    [Field::Horizontal, Field::Vertical].map(|f| locks.get(f).is_some());
            } else if self.tool == Tool::Ellipse {
                self.typed_axis = locks.get(Field::Radius).is_some();
            }
            self.anchors.push(snap);
            return Outcome::default();
        }
        let mut b = Builder::new(model.clone(), o.detect, o.construction);
        let chain = self.shape(&mut b, &snap, locks, o);
        let ok = !b.ops.is_empty();
        let ops = b.finish(&o.tol);
        if !ok {
            return Outcome::default();
        }
        self.anchors.clear();
        self.sweep = 0.0;
        let closed = chain.is_some_and(|c| c.point == c.first);
        self.chain = chain.filter(|_| !closed);
        Outcome {
            ops,
            done: self.chain.is_none(),
        }
    }

    /// Ends a spline or a profile.
    pub fn finish(&mut self, model: &Sketch, o: &Options) -> Outcome {
        let mut out = Outcome {
            ops: Vec::new(),
            done: self.started(),
        };
        if self.tool == Tool::Spline && self.anchors.len() >= 2 {
            let mut b = Builder::new(model.clone(), o.detect, o.construction);
            let points: Vec<EntityId> = self.anchors.iter().filter_map(|a| b.point(a)).collect();
            b.spline(&points);
            out.ops = b.finish(&o.tol);
        }
        self.reset();
        out
    }

    /// The curves to draw while the pointer is at `snap`.
    pub fn preview(&self, model: &Model, snap: &Snap, o: &Options) -> Sketch {
        let mut b = Builder::new(Sketch::new(), false, o.construction);
        let mut copy = self.clone();
        for a in &mut copy.anchors {
            a.at = None;
            a.dir = None;
        }
        let last = Snap::free(snap.pos);
        let none = Locks::default();
        match (copy.tool, copy.anchors.len()) {
            (Tool::Line, 1) | (Tool::Profile, _) if copy.stage() > 0 => {
                if copy.arcing() {
                    if let Some(chain) = copy.chain
                        && let Some(t) = leaving(model, &chain)
                        && let Some((centre, ccw)) = tangent_arc(chain.at, t, last.pos)
                        && let Some(c) = b.bare(centre)
                        && let Some(a) = b.bare(chain.at)
                        && let Some(z) = b.bare(last.pos)
                    {
                        b.arc(c, a, z, ccw);
                    }
                } else if let Some(from) = copy.from()
                    && let Some(a) = b.bare(from)
                    && let Some(z) = b.bare(last.pos)
                {
                    b.line(a, z);
                }
            }
            (Tool::Spline, 1..) => {
                let points: Vec<EntityId> = copy
                    .anchors
                    .iter()
                    .chain([&last])
                    .filter_map(|a| b.bare(a.pos))
                    .collect();
                b.spline(&points);
            }
            (Tool::Circle3 | Tool::Arc3, 1) | (Tool::Arc, 1) | (Tool::Ellipse, 1) => {
                let from = copy.anchors[0].pos;
                if let Some(a) = b.bare(from)
                    && let Some(z) = b.bare(last.pos)
                {
                    b.line(a, z);
                }
                if copy.tool == Tool::Arc
                    && let Some(c) = b.bare(from)
                {
                    b.circle(c, from.distance(last.pos));
                }
            }
            (_, 0) => {}
            _ => {
                copy.shape(&mut b, &last, &none, o);
            }
        }
        b.sketch
    }

    /// What the status line asks for.
    pub fn prompt(&self) -> String {
        let step = match (self.tool, self.stage()) {
            (Tool::Profile, 1..) if self.tangent_arc && self.chain.is_some() => "arc",
            (Tool::Profile, 1..) => "next",
            (Tool::Spline, 1..) => "next",
            (_, 0) => "first",
            (_, 1) => "second",
            _ => "third",
        };
        format!("sketch.prompt.{}.{step}", self.tool.id())
    }
}
