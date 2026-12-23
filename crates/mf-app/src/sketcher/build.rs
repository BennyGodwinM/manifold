//! Turning clicked positions into the operations of one `sketch.edit`. The
//! operations are also applied to a scratch copy of the sketch, which gives the
//! ids they will have and refuses what would not stand.

use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintId, ConstraintKind, EntityId, Sketch, SolverOptions};
use serde_json::{Value, json};

use super::snap::{At, Dir, Snap};

pub struct Builder {
    pub sketch: Sketch,
    pub ops: Vec<Value>,
    /// Create the constraints that the snaps detected.
    pub detect: bool,
    /// New geometry is construction geometry.
    pub construction: bool,
    /// Constraints added here and the operation of each.
    added: Vec<(ConstraintId, usize)>,
}

impl Builder {
    pub fn new(sketch: Sketch, detect: bool, construction: bool) -> Self {
        Self {
            sketch,
            ops: Vec::new(),
            detect,
            construction,
            added: Vec::new(),
        }
    }

    fn push(&mut self, op: Value) {
        self.ops.push(op);
    }

    /// A new point, with nothing detected.
    pub fn bare(&mut self, at: DVec2) -> Option<EntityId> {
        let id = self.sketch.add_point(at).ok()?;
        self.push(json!({"op": "add_point", "at": at}));
        Some(id)
    }

    /// The point fixed at the origin, made if there is none.
    pub fn origin(&mut self, tol: &Tol) -> Option<EntityId> {
        let found = self.sketch.entities().find_map(|(id, _)| {
            let at = self.sketch.point(id).ok()?;
            (at.length() <= tol.linear).then_some(id)
        });
        if found.is_some() {
            return found;
        }
        let point = self.bare(DVec2::ZERO)?;
        self.constrain(ConstraintKind::Fix {
            entity: point,
            values: Vec::new(),
        });
        Some(point)
    }

    /// The point of a snap: an existing one when it snapped to a point, else a
    /// new one constrained as the snap says.
    pub fn point(&mut self, snap: &Snap) -> Option<EntityId> {
        if self.detect
            && let Some(At::Point(id) | At::Centre(id)) = snap.at
            && self.sketch.point(id).is_ok()
        {
            return Some(id);
        }
        // A point at the origin is the fixed origin point itself.
        if self.detect && snap.pos == DVec2::ZERO {
            return self.origin(&Tol::default());
        }
        let id = self.bare(snap.pos)?;
        self.at(id, snap);
        Some(id)
    }

    /// Holds a point that lies on the origin or an axis there, whether it was
    /// snapped or typed.
    fn on_axes(&mut self, point: EntityId, at: DVec2) {
        let zero = [at.x == 0.0, at.y == 0.0];
        if !self.detect || zero == [false; 2] {
            return;
        }
        let Some(origin) = self.origin(&Tol::default()).filter(|&o| o != point) else {
            return;
        };
        let (a, b) = (origin, point);
        match zero {
            [true, true] => self.constrain(ConstraintKind::Coincident {
                a: point,
                b: origin,
            }),
            // On the H axis: level with the origin.
            [false, true] => self.constrain(ConstraintKind::VerticalDistance { a, b, value: 0.0 }),
            _ => self.constrain(ConstraintKind::HorizontalDistance { a, b, value: 0.0 }),
        }
    }

    /// Constraints that hold a point to the curves it snapped to.
    pub fn at(&mut self, point: EntityId, snap: &Snap) {
        let on = |curve| ConstraintKind::Coincident { a: point, b: curve };
        match snap.at {
            Some(At::Midpoint(line)) => {
                self.detected(ConstraintKind::Midpoint { point, line });
            }
            Some(At::Curve(c)) => self.detected(on(c)),
            Some(At::Intersection(a, b)) => {
                self.detected(on(a));
                self.detected(on(b));
            }
            _ => {}
        }
        self.on_axes(point, snap.pos);
    }

    /// Constraints on a line from what its direction snapped to.
    pub fn direction(&mut self, line: EntityId, snap: &Snap) {
        let kind = match snap.dir {
            Some(Dir::Horizontal) => ConstraintKind::Horizontal { line },
            Some(Dir::Vertical) => ConstraintKind::Vertical { line },
            Some(Dir::Parallel(a)) => ConstraintKind::Parallel { a, b: line },
            Some(Dir::Perpendicular(a)) => ConstraintKind::Perpendicular { a, b: line },
            Some(Dir::Tangent(a)) => ConstraintKind::Tangent { a, b: line },
            None => return,
        };
        self.detected(kind);
    }

    /// A circle or arc whose radius snapped to tangency.
    pub fn touching(&mut self, curve: EntityId, snap: &Snap) {
        if let Some(Dir::Tangent(other)) = snap.dir {
            self.detected(ConstraintKind::Tangent { a: other, b: curve });
        }
    }

    fn detected(&mut self, kind: ConstraintKind) {
        if self.detect {
            self.constrain(kind);
        }
    }

    /// Adds a constraint if the sketch can take it.
    pub fn constrain(&mut self, kind: ConstraintKind) {
        let Ok(value) = serde_json::to_value(&kind) else {
            return;
        };
        if let Ok(id) = self.sketch.add_constraint(kind) {
            self.added.push((id, self.ops.len()));
            self.push(json!({"op": "add_constraint", "kind": value}));
        }
    }

    fn mark(&mut self, id: EntityId) {
        if self.construction {
            self.set_construction(id, true);
        }
    }

    pub fn set_construction(&mut self, id: EntityId, on: bool) {
        if self.sketch.set_construction(id, on).is_ok() {
            self.push(json!({"op": "set_construction", "entity": id, "on": on}));
        }
    }

    pub fn line(&mut self, start: EntityId, end: EntityId) -> Option<EntityId> {
        let id = self.sketch.add_line(start, end).ok()?;
        self.push(json!({"op": "add_line", "start": start, "end": end}));
        self.mark(id);
        Some(id)
    }

    pub fn circle(&mut self, center: EntityId, radius: f64) -> Option<EntityId> {
        let id = self.sketch.add_circle(center, radius).ok()?;
        self.push(json!({"op": "add_circle", "center": center, "radius": radius}));
        self.mark(id);
        Some(id)
    }

    pub fn arc(
        &mut self,
        center: EntityId,
        start: EntityId,
        end: EntityId,
        ccw: bool,
    ) -> Option<EntityId> {
        let id = self.sketch.add_arc(center, start, end, ccw).ok()?;
        self.push(json!({
            "op": "add_arc", "center": center, "start": start, "end": end, "ccw": ccw,
        }));
        self.mark(id);
        Some(id)
    }

    pub fn ellipse(
        &mut self,
        center: EntityId,
        radius_x: f64,
        radius_y: f64,
        angle: f64,
    ) -> Option<EntityId> {
        let id = self
            .sketch
            .add_ellipse(center, radius_x, radius_y, angle)
            .ok()?;
        self.push(json!({
            "op": "add_ellipse", "center": center,
            "radius_x": radius_x, "radius_y": radius_y, "angle": angle,
        }));
        self.mark(id);
        Some(id)
    }

    pub fn spline(&mut self, points: &[EntityId]) -> Option<EntityId> {
        let id = self.sketch.add_spline(points).ok()?;
        self.push(json!({"op": "add_spline", "points": points}));
        self.mark(id);
        Some(id)
    }

    /// The operations, without detected constraints that would only repeat what
    /// the sketch already demands.
    pub fn finish(mut self, tol: &Tol) -> Vec<Value> {
        if self.added.is_empty() {
            return self.ops;
        }
        let Ok(report) = self.sketch.diagnose(tol, &SolverOptions::default()) else {
            return self.ops;
        };
        let mut drop: Vec<usize> = self
            .added
            .iter()
            .filter(|(id, _)| report.redundant.contains(id))
            .map(|&(_, at)| at)
            .collect();
        drop.sort_unstable();
        for at in drop.into_iter().rev() {
            self.ops.remove(at);
        }
        self.ops
    }
}
