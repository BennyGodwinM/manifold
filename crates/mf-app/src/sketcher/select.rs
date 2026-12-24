//! Picking what is drawn, deleting it, and dragging it through the solver.

use std::collections::BTreeSet;
use std::time::Instant;

use egui::{Pos2, Rect};
use mf_math::{DVec2, Tol};
use mf_sketch::{EntityId, Geometry, Sketch, SolverOptions, Status};
use serde_json::{Value, json};

use super::model::Model;
use super::plane::Projector;

/// The unit of the step timing.
const MS_PER_S: f64 = 1e3;

/// Distance from `p` to the segment `a b`.
fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let s = if along.length_sq() > 0.0 {
        ((p - a).dot(along) / along.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + along * s)
}

fn polyline(projector: &Projector, line: &[DVec2]) -> Vec<Pos2> {
    line.iter().filter_map(|&p| projector.screen(p)).collect()
}

/// The entity under the pointer: a point before a curve.
pub fn hit(model: &Model, projector: &Projector, at: Pos2, reach: f32) -> Option<EntityId> {
    let point = model
        .points
        .iter()
        .filter_map(|&(id, p)| Some((projector.screen(p)?.distance(at), id)))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, id)) = point {
        return Some(id);
    }
    model
        .curves
        .iter()
        .filter_map(|c| {
            let line = polyline(projector, &c.line);
            let d = line
                .windows(2)
                .map(|w| distance(at, w[0], w[1]))
                .min_by(f32::total_cmp)?;
            (d <= reach).then_some((d, c.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// Whether the segment `a b` touches the rectangle.
fn touches(rect: Rect, a: Pos2, b: Pos2) -> bool {
    if rect.contains(a) || rect.contains(b) {
        return true;
    }
    // Clip the segment to the rectangle's two slabs.
    let along = b - a;
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for axis in 0..2 {
        let (from, step, min, max) = if axis == 0 {
            (a.x, along.x, rect.min.x, rect.max.x)
        } else {
            (a.y, along.y, rect.min.y, rect.max.y)
        };
        if step == 0.0 {
            if from < min || from > max {
                return false;
            }
            continue;
        }
        let (s, t) = ((min - from) / step, (max - from) / step);
        low = low.max(s.min(t));
        high = high.min(s.max(t));
    }
    low <= high
}

/// What a selection rectangle from `from` to `to` takes: dragged left to right
/// what is wholly inside, right to left also what it crosses.
pub fn boxed(model: &Model, projector: &Projector, from: Pos2, to: Pos2) -> Vec<EntityId> {
    let rect = Rect::from_two_pos(from, to);
    let crossing = to.x < from.x;
    let mut out: Vec<EntityId> = model
        .points
        .iter()
        .filter(|(_, p)| projector.screen(*p).is_some_and(|s| rect.contains(s)))
        .map(|&(id, _)| id)
        .collect();
    out.extend(model.curves.iter().filter_map(|c| {
        let line = polyline(projector, &c.line);
        let taken = if crossing {
            line.windows(2).any(|w| touches(rect, w[0], w[1]))
        } else {
            !line.is_empty() && line.iter().all(|&p| rect.contains(p))
        };
        taken.then_some(c.id)
    }));
    out.sort_unstable();
    out
}

/// Removes the selection: its constraints with it, and the points that only
/// the removed curves used.
pub fn delete_ops(sketch: &Sketch, selection: &BTreeSet<EntityId>) -> Vec<Value> {
    let mut scratch = sketch.clone();
    let mut ops = Vec::new();
    let mut orphans = BTreeSet::new();
    let mut remove = |scratch: &mut Sketch, orphans: &mut BTreeSet<EntityId>, id: EntityId| {
        let Ok(entity) = scratch.entity(id) else {
            return;
        };
        orphans.extend(entity.geometry.points());
        // Curves that go with a point leave their other points behind.
        let users: Vec<Geometry> = scratch
            .entities()
            .filter(|(_, e)| e.geometry.points().contains(&id))
            .map(|(_, e)| e.geometry.clone())
            .collect();
        orphans.extend(users.iter().flat_map(Geometry::points));
        if scratch.remove_entity(id).is_ok() {
            ops.push(json!({"op": "remove", "entity": id}));
        }
    };
    let is_point = |id: &EntityId| sketch.point(*id).is_ok();
    for &id in selection.iter().filter(|id| !is_point(id)) {
        remove(&mut scratch, &mut orphans, id);
    }
    for &id in selection.iter().filter(|id| is_point(id)) {
        remove(&mut scratch, &mut orphans, id);
    }
    for id in orphans.clone() {
        let used = scratch
            .entities()
            .any(|(_, e)| e.geometry.points().contains(&id));
        if !used {
            remove(&mut scratch, &mut BTreeSet::new(), id);
        }
    }
    ops
}

/// A drag under way: the preview is solved, the document untouched.
#[derive(Debug, Clone)]
pub struct Drag {
    /// Points moved and where each started.
    points: Vec<(EntityId, DVec2)>,
    grab: DVec2,
    delta: DVec2,
    pub preview: Sketch,
    /// Time the last solver step took.
    pub step_ms: f64,
}

impl Drag {
    pub fn new(model: &Model, entity: EntityId, grab: DVec2) -> Option<Self> {
        let geometry = &model.sketch.entity(entity).ok()?.geometry;
        let ids = match geometry {
            Geometry::Point { .. } => vec![entity],
            other => other.points(),
        };
        let points = ids
            .into_iter()
            .filter_map(|id| Some((id, model.point(id)?)))
            .collect::<Vec<_>>();
        // A point follows the pointer itself, a curve keeps its offset.
        let grab = match geometry {
            Geometry::Point { at } => *at,
            _ => grab,
        };
        Some(Self {
            points,
            grab,
            delta: DVec2::ZERO,
            preview: model.sketch.clone(),
            step_ms: 0.0,
        })
    }

    pub fn step(&mut self, original: &Sketch, to: DVec2, tol: &Tol) {
        let start = Instant::now();
        let delta = to - self.grab;
        let mut next = original.clone();
        let options = SolverOptions::default();
        let solved = self.points.iter().all(|&(id, from)| {
            next.drag(id, from + delta, tol, &options)
                .is_ok_and(|r| r.status == Status::Solved)
        });
        if solved {
            self.preview = next;
            self.delta = delta;
        }
        self.step_ms = start.elapsed().as_secs_f64() * MS_PER_S;
    }

    /// The operations that repeat the drag in the document; none if nothing
    /// moved.
    pub fn ops(&self, original: &Sketch, tol: &Tol) -> Vec<Value> {
        let moved =
            original.entities().any(
                |(id, _)| match (original.point(id), self.preview.point(id)) {
                    (Ok(a), Ok(b)) => a.distance(b) > tol.linear,
                    _ => original
                        .radius(id)
                        .ok()
                        .zip(self.preview.radius(id).ok())
                        .is_some_and(|(a, b)| (a - b).abs() > tol.linear),
                },
            );
        if !moved {
            return Vec::new();
        }
        self.points
            .iter()
            .map(|&(id, from)| json!({"op": "drag", "point": id, "to": from + self.delta}))
            .collect()
    }
}
