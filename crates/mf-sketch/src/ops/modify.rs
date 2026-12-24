//! Operations that change curves where they are: trimming two curves to their
//! meeting, taking one piece of a curve apart, moving a selection, and closing
//! or complementing an arc.

use mf_geom::{Curve2, ParamCurve};
use mf_math::{DVec2, Interval, Tol};

use super::curve::{cutters, param_near, periodic, shape_of};
use super::{EditOptions, EditReport};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::shape::Shape;
use crate::sketch::{Sketch, finite_point};

/// A squared half chord this far below zero, relative to the squared radius,
/// is round-off of a tangent meeting.
const TANGENT_ROUND_OFF: f64 = 1e-9;
/// The sine below which two unit directions are parallel: round-off only.
const PARALLEL_LINES: f64 = 1e-12;

/// Where the infinite line or whole circle of two curves meet.
fn meetings(a: &Shape, b: &Shape) -> Vec<DVec2> {
    let line_circle = |p: DVec2, u: DVec2, c: DVec2, r: f64| {
        let along = (c - p).dot(u);
        let foot = p + u * along;
        let off = r * r - foot.distance_squared(c);
        if off < -TANGENT_ROUND_OFF * r * r {
            return Vec::new();
        }
        let h = off.max(0.0).sqrt();
        vec![foot + u * h, foot - u * h]
    };
    match (&a.curve, &b.curve) {
        (Curve2::Line(a), Curve2::Line(b)) => {
            let (u, v) = (a.direction(), b.direction());
            let d = u.perp_dot(v);
            if d.abs() < PARALLEL_LINES {
                Vec::new()
            } else {
                vec![a.origin() + u * ((b.origin() - a.origin()).perp_dot(v) / d)]
            }
        }
        (Curve2::Line(l), Curve2::Circle(c)) | (Curve2::Circle(c), Curve2::Line(l)) => {
            line_circle(l.origin(), l.direction(), c.center(), c.radius())
        }
        (Curve2::Circle(a), Curve2::Circle(b)) => {
            let between = b.center() - a.center();
            let d = between.length();
            if d <= 0.0 {
                return Vec::new();
            }
            let along = (d * d + a.radius().powi(2) - b.radius().powi(2)) / (2.0 * d);
            let off = a.radius().powi(2) - along * along;
            if off < -TANGENT_ROUND_OFF * a.radius().powi(2) {
                return Vec::new();
            }
            let u = between / d;
            let mid = a.center() + u * along;
            let h = off.max(0.0).sqrt();
            vec![mid + u.perp() * h, mid - u.perp() * h]
        }
        _ => Vec::new(),
    }
}

impl Sketch {
    /// Trims or extends two lines or arcs to where they meet, keeping the side
    /// of each that was picked; with `both` false only the first changes. The
    /// new ends of both are one shared point.
    #[allow(clippy::too_many_arguments)]
    pub fn trim_corner(
        &mut self,
        a: EntityId,
        pick_a: DVec2,
        b: EntityId,
        pick_b: DVec2,
        both: bool,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(pick_a)?;
        finite_point(pick_b)?;
        if a == b {
            return Err(SketchError::Operation("sketch.corner_two_curves"));
        }
        self.transact(tol, o, |s, _| {
            s.join_at([(a, pick_a), (b, pick_b)], both, tol)
        })
    }

    fn join_at(
        &mut self,
        picks: [(EntityId, DVec2); 2],
        both: bool,
        tol: &Tol,
    ) -> Result<(), SketchError> {
        for (id, _) in picks {
            if !matches!(
                self.editable(id)?,
                Geometry::Line { .. } | Geometry::Arc { .. }
            ) {
                return Err(SketchError::WrongKind {
                    id,
                    expected: "sketch.kind.line_or_arc",
                });
            }
        }
        let shapes = [
            shape_of(self, picks[0].0, tol)?,
            shape_of(self, picks[1].0, tol)?,
        ];
        let score = |x: &DVec2| x.distance(picks[0].1) + x.distance(picks[1].1);
        let Some(x) = meetings(&shapes[0], &shapes[1])
            .into_iter()
            .min_by(|p, q| score(p).total_cmp(&score(q)))
        else {
            return Err(SketchError::Operation("sketch.curves_do_not_meet"));
        };
        let mut corner: Option<EntityId> = None;
        for (at, (id, pick)) in picks.into_iter().enumerate() {
            if at == 1 && !both {
                break;
            }
            corner = Some(self.end_at(id, &shapes[at], x, pick, corner, tol)?);
        }
        Ok(())
    }

    /// Makes `x` the end of a curve that is away from `pick`.
    fn end_at(
        &mut self,
        id: EntityId,
        shape: &Shape,
        x: DVec2,
        pick: DVec2,
        shared: Option<EntityId>,
        tol: &Tol,
    ) -> Result<EntityId, SketchError> {
        let g = self.editable(id)?;
        let Some(ends) = g.end_points() else {
            return Err(SketchError::Operation("sketch.no_ends"));
        };
        let at = [self.point(ends[0])?, self.point(ends[1])?];
        // Which end lies on the far side of the meeting from the pick.
        let which = match &shape.curve {
            Curve2::Line(l) => {
                let t = |p: DVec2| (p - x).dot(l.direction());
                let side = t(pick).signum();
                if t(at[0]) * side < t(at[1]) * side {
                    0
                } else {
                    1
                }
            }
            _ => {
                let near = param_near(shape, pick, tol);
                let cut = param_near(shape, x, tol);
                if x.distance(shape.curve.eval(cut)) <= tol.linear {
                    usize::from(cut > near)
                } else {
                    usize::from(x.distance(at[1]) < x.distance(at[0]))
                }
            }
        };
        let old = ends[which];
        if at[which].distance(x) <= tol.linear {
            if let Some(shared) = shared
                && shared != old
            {
                if let Some(e) = self.entities.get_mut(&id) {
                    e.geometry.set_end_point(which, shared);
                }
                self.drop_orphans(&[old])?;
                return Ok(shared);
            }
            return Ok(old);
        }
        let new = match shared {
            Some(p) => p,
            None => self.new_point(x)?,
        };
        if let Some(e) = self.entities.get_mut(&id) {
            e.geometry.set_end_point(which, new);
        }
        self.drop_orphans(&[old])?;
        Ok(new)
    }

    /// Splits a curve where others cross it on both sides of `pick`, keeping
    /// every piece.
    pub fn break_piece(
        &mut self,
        entity: EntityId,
        pick: DVec2,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(pick)?;
        self.transact(tol, o, |s, _| s.separate(entity, pick, tol, o))
    }

    fn separate(
        &mut self,
        id: EntityId,
        pick: DVec2,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<(), SketchError> {
        let g = self.editable(id)?;
        if periodic(&g) {
            return Err(SketchError::Operation("sketch.break_closed_first"));
        }
        let shape = shape_of(self, id, tol)?;
        let Interval { lo, hi } = shape.range;
        let picked = param_near(&shape, pick, tol);
        let ends = [shape.curve.eval(lo), shape.curve.eval(hi)];
        let inner: Vec<f64> = cutters(self, id, &shape, shape.range, tol, o)?
            .into_iter()
            .map(|c| c.0)
            .filter(|&t| {
                let p = shape.curve.eval(t);
                ends.iter().all(|e| e.distance(p) > tol.linear)
            })
            .collect();
        let below = inner.iter().rev().find(|&&t| t < picked).copied();
        let above = inner.iter().find(|&&t| t >= picked).copied();
        if below.is_none() && above.is_none() {
            return Err(SketchError::Operation("sketch.nothing_crosses"));
        }
        // The far cut first: the first piece keeps the id.
        for t in [above, below].into_iter().flatten() {
            self.divide(id, shape.curve.eval(t), tol)?;
        }
        Ok(())
    }

    /// Makes an arc a full circle.
    pub fn close_arc(
        &mut self,
        entity: EntityId,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        self.transact(tol, o, |s, _| {
            let Geometry::Arc {
                center, start, end, ..
            } = s.editable(entity)?
            else {
                return Err(SketchError::WrongKind {
                    id: entity,
                    expected: "sketch.kind.arc",
                });
            };
            let radius = s.radius(entity)?;
            if let Some(e) = s.entities.get_mut(&entity) {
                e.geometry = Geometry::Circle { center, radius };
            }
            s.drop_orphans(&[start, end])
        })
    }

    /// Replaces an arc by the rest of its circle.
    pub fn complement_arc(
        &mut self,
        entity: EntityId,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        self.transact(tol, o, |s, _| {
            if !matches!(s.editable(entity)?, Geometry::Arc { .. }) {
                return Err(SketchError::WrongKind {
                    id: entity,
                    expected: "sketch.kind.arc",
                });
            }
            if let Some(e) = s.entities.get_mut(&entity)
                && let Geometry::Arc { ccw, .. } = &mut e.geometry
            {
                *ccw = !*ccw;
            }
            Ok(())
        })
    }
}
