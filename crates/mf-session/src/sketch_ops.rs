//! The JSON form of the `mf-sketch` calls a `sketch.edit` command applies.

use mf_diag::{msg, msg::Msg};
use mf_math::{DVec2, Tol};
use mf_sketch::{
    ConstraintId, ConstraintKind, CornerJoin, CornerTrim, EditOptions, End, EntityId, Side, Sketch,
    SketchError, SolverOptions, Status, Transform,
};
use serde::Deserialize;

/// One operation. `op` names it; unknown fields are refused.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum SketchOp {
    AddPoint {
        at: DVec2,
    },
    AddLine {
        start: EntityId,
        end: EntityId,
    },
    AddCircle {
        center: EntityId,
        radius: f64,
    },
    AddArc {
        center: EntityId,
        start: EntityId,
        end: EntityId,
        #[serde(default = "yes")]
        ccw: bool,
    },
    AddEllipse {
        center: EntityId,
        radius_x: f64,
        radius_y: f64,
        #[serde(default)]
        angle: f64,
    },
    AddSpline {
        points: Vec<EntityId>,
    },
    AddConstraint {
        kind: ConstraintKind,
        #[serde(default = "yes")]
        driving: bool,
    },
    SetValue {
        constraint: ConstraintId,
        value: f64,
    },
    SetDriving {
        constraint: ConstraintId,
        driving: bool,
    },
    SetConstruction {
        entity: EntityId,
        on: bool,
    },
    Remove {
        #[serde(default)]
        entity: Option<EntityId>,
        #[serde(default)]
        constraint: Option<ConstraintId>,
    },
    Trim {
        entity: EntityId,
        pick: DVec2,
    },
    Extend {
        entity: EntityId,
        end: CurveEnd,
    },
    Break {
        entity: EntityId,
        at: DVec2,
    },
    Fillet {
        a: EntityId,
        b: EntityId,
        radius: f64,
        #[serde(default)]
        trim: Trimmed,
    },
    TrimCorner {
        a: EntityId,
        pick_a: DVec2,
        b: EntityId,
        pick_b: DVec2,
        #[serde(default = "yes")]
        both: bool,
    },
    BreakPiece {
        entity: EntityId,
        pick: DVec2,
    },
    Translate {
        entities: Vec<EntityId>,
        by: DVec2,
    },
    Rotate {
        entities: Vec<EntityId>,
        center: DVec2,
        angle: f64,
    },
    Scale {
        entities: Vec<EntityId>,
        center: DVec2,
        factor: f64,
    },
    MirrorMove {
        entities: Vec<EntityId>,
        axis: EntityId,
    },
    CloseArc {
        entity: EntityId,
    },
    ComplementArc {
        entity: EntityId,
    },
    Chamfer {
        a: EntityId,
        b: EntityId,
        d1: f64,
        d2: f64,
    },
    Offset {
        entities: Vec<EntityId>,
        distance: f64,
        side: OffsetSide,
        #[serde(default)]
        join: Join,
    },
    Mirror {
        entities: Vec<EntityId>,
        axis: EntityId,
        #[serde(default)]
        keep_symmetry: bool,
    },
    TranslateCopy {
        entities: Vec<EntityId>,
        by: DVec2,
    },
    RotateCopy {
        entities: Vec<EntityId>,
        center: DVec2,
        count: usize,
        angle: f64,
    },
    ScaleCopy {
        entities: Vec<EntityId>,
        center: DVec2,
        factor: f64,
    },
    Drag {
        point: EntityId,
        to: DVec2,
    },
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CurveEnd {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OffsetSide {
    Left,
    Right,
    Inward,
    Outward,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Trimmed {
    #[default]
    All,
    First,
    Neither,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Join {
    #[default]
    Extend,
    Arc,
}

impl SketchOp {
    /// How many entities a copying operation could add.
    fn copies(&self) -> usize {
        match self {
            Self::RotateCopy {
                entities, count, ..
            } => entities.len().saturating_mul(*count),
            Self::TranslateCopy { entities, .. }
            | Self::ScaleCopy { entities, .. }
            | Self::Mirror { entities, .. }
            | Self::Offset { entities, .. } => entities.len(),
            Self::AddSpline { points } => points.len(),
            _ => 0,
        }
    }

    /// Whether the operation moves and copies nothing.
    pub(crate) fn only_adds(&self) -> bool {
        matches!(
            self,
            Self::AddPoint { .. }
                | Self::AddLine { .. }
                | Self::AddCircle { .. }
                | Self::AddEllipse { .. }
                | Self::SetDriving { .. }
                | Self::SetConstruction { .. }
                | Self::Remove { .. }
        )
    }

    /// Applies the operation, within `max` entities.
    pub(crate) fn apply(self, s: &mut Sketch, tol: &Tol, max: usize) -> Result<(), Msg> {
        let full = || msg!("session.sketch.too_many_entities", limit = max);
        let count = s.entities().count();
        if count.saturating_add(self.copies()) > max {
            return Err(full());
        }
        self.run(s, tol).map_err(|e| e.msg())?;
        if s.entities().count() > max || s.constraints().count() > max.saturating_mul(4) {
            return Err(full());
        }
        Ok(())
    }

    fn run(self, s: &mut Sketch, tol: &Tol) -> Result<(), SketchError> {
        let o = EditOptions::default();
        match self {
            Self::AddPoint { at } => s.add_point(at).map(drop),
            Self::AddLine { start, end } => s.add_line(start, end).map(drop),
            Self::AddCircle { center, radius } => s.add_circle(center, radius).map(drop),
            Self::AddArc {
                center,
                start,
                end,
                ccw,
            } => s.add_arc(center, start, end, ccw).map(drop),
            Self::AddEllipse {
                center,
                radius_x,
                radius_y,
                angle,
            } => s.add_ellipse(center, radius_x, radius_y, angle).map(drop),
            Self::AddSpline { points } => s.add_spline(&points).map(drop),
            Self::AddConstraint { kind, driving } => {
                let id = s.add_constraint(kind)?;
                if driving {
                    Ok(())
                } else {
                    s.set_driving(id, false)
                }
            }
            Self::SetValue { constraint, value } => s.set_value(constraint, value),
            Self::SetDriving {
                constraint,
                driving,
            } => s.set_driving(constraint, driving),
            Self::SetConstruction { entity, on } => s.set_construction(entity, on),
            Self::Remove { entity, constraint } => match (entity, constraint) {
                (Some(e), None) => s.remove_entity(e).map(drop),
                (None, Some(c)) => s.remove_constraint(c),
                _ => Err(SketchError::Invalid("sketch.give_target")),
            },
            Self::Trim { entity, pick } => s.trim(entity, pick, tol, &o).map(drop),
            Self::Extend { entity, end } => {
                let end = match end {
                    CurveEnd::Start => End::Start,
                    CurveEnd::End => End::End,
                };
                s.extend(entity, end, tol, &o).map(drop)
            }
            Self::Break { entity, at } => s.break_at(entity, at, tol, &o).map(drop),
            Self::Fillet { a, b, radius, trim } => {
                let trim = match trim {
                    Trimmed::All => CornerTrim::All,
                    Trimmed::First => CornerTrim::First,
                    Trimmed::Neither => CornerTrim::Neither,
                };
                s.fillet_corner_trimming(a, b, radius, trim, tol, &o)
                    .map(drop)
            }
            Self::TrimCorner {
                a,
                pick_a,
                b,
                pick_b,
                both,
            } => s.trim_corner(a, pick_a, b, pick_b, both, tol, &o).map(drop),
            Self::BreakPiece { entity, pick } => s.break_piece(entity, pick, tol, &o).map(drop),
            Self::Translate { entities, by } => s
                .transform(&entities, Transform::Translate(by), tol, &o)
                .map(drop),
            Self::Rotate {
                entities,
                center,
                angle,
            } => s
                .transform(&entities, Transform::Rotate(center, angle), tol, &o)
                .map(drop),
            Self::Scale {
                entities,
                center,
                factor,
            } => s
                .transform(&entities, Transform::Scale(center, factor), tol, &o)
                .map(drop),
            Self::MirrorMove { entities, axis } => s
                .transform(&entities, Transform::Mirror(axis), tol, &o)
                .map(drop),
            Self::CloseArc { entity } => s.close_arc(entity, tol, &o).map(drop),
            Self::ComplementArc { entity } => s.complement_arc(entity, tol, &o).map(drop),
            Self::Chamfer { a, b, d1, d2 } => s.chamfer_corner(a, b, d1, d2, tol, &o).map(drop),
            Self::Offset {
                entities,
                distance,
                side,
                join,
            } => {
                let side = match side {
                    OffsetSide::Left => Side::Left,
                    OffsetSide::Right => Side::Right,
                    OffsetSide::Inward => Side::Inward,
                    OffsetSide::Outward => Side::Outward,
                };
                let join = match join {
                    Join::Extend => CornerJoin::Extend,
                    Join::Arc => CornerJoin::Arc,
                };
                s.offset(&entities, distance, side, join, tol, &o).map(drop)
            }
            Self::Mirror {
                entities,
                axis,
                keep_symmetry,
            } => s.mirror(&entities, axis, keep_symmetry, tol, &o).map(drop),
            Self::TranslateCopy { entities, by } => {
                s.translate_copy(&entities, by, tol, &o).map(drop)
            }
            Self::RotateCopy {
                entities,
                center,
                count,
                angle,
            } => s
                .rotate_copy(&entities, center, count, angle, tol, &o)
                .map(drop),
            Self::ScaleCopy {
                entities,
                center,
                factor,
            } => s.scale_copy(&entities, center, factor, tol, &o).map(drop),
            Self::Drag { point, to } => {
                let report = s.drag(point, to, tol, &SolverOptions::default())?;
                if report.status == Status::Solved {
                    Ok(())
                } else {
                    Err(SketchError::Operation("sketch.drag_unsolved"))
                }
            }
        }
    }
}
