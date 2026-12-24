//! Moving, turning, scaling and mirroring existing geometry where it is.

use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

use mf_math::{DAffine2, DVec2, Tol};

use super::{EditOptions, EditReport};
use crate::constraint::{ConstraintId, ConstraintKind as K};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, finite_point, positive};

/// A similarity transform applied to existing geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transform {
    /// Moved by this much.
    Translate(DVec2),
    /// Turned about a centre by an angle in radians.
    Rotate(DVec2, f64),
    /// Scaled about a centre by a factor.
    Scale(DVec2, f64),
    /// Mirrored about the line.
    Mirror(EntityId),
}

/// The affine map, the change of lengths, and the turn (twice the axis
/// direction for a mirror).
struct Map {
    at: DAffine2,
    scale: f64,
    turn: f64,
    mirrored: bool,
}

impl Sketch {
    /// Moves existing curves and points. Points shared with other curves move
    /// too; constraints that no longer hold are removed.
    pub fn transform(
        &mut self,
        entities: &[EntityId],
        by: Transform,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        let map = match by {
            Transform::Translate(d) => {
                finite_point(d)?;
                Map {
                    at: DAffine2::from_translation(d),
                    scale: 1.0,
                    turn: 0.0,
                    mirrored: false,
                }
            }
            Transform::Rotate(c, angle) => {
                finite_point(c)?;
                if !angle.is_finite() {
                    return Err(SketchError::Invalid("sketch.angle_not_finite"));
                }
                Map {
                    at: DAffine2::from_translation(c)
                        * DAffine2::from_angle(angle)
                        * DAffine2::from_translation(-c),
                    scale: 1.0,
                    turn: angle,
                    mirrored: false,
                }
            }
            Transform::Scale(c, factor) => {
                finite_point(c)?;
                positive(factor)?;
                Map {
                    at: DAffine2::from_translation(c)
                        * DAffine2::from_scale(DVec2::splat(factor))
                        * DAffine2::from_translation(-c),
                    scale: factor,
                    turn: 0.0,
                    mirrored: false,
                }
            }
            Transform::Mirror(axis) => {
                let (a, b) = self.line_ends(axis)?;
                let (p, q) = (self.point(a)?, self.point(b)?);
                let Some(u) = (q - p).try_normalize() else {
                    return Err(SketchError::Operation("sketch.axis_no_length"));
                };
                let linear = DAffine2::from_cols(
                    DVec2::new(u.x * u.x - u.y * u.y, 2.0 * u.x * u.y),
                    DVec2::new(2.0 * u.x * u.y, u.y * u.y - u.x * u.x),
                    DVec2::ZERO,
                );
                Map {
                    at: DAffine2::from_translation(p) * linear * DAffine2::from_translation(-p),
                    scale: 1.0,
                    turn: 2.0 * u.y.atan2(u.x),
                    mirrored: true,
                }
            }
        };
        let axis = match by {
            Transform::Mirror(axis) => Some(axis),
            _ => None,
        };
        self.transact(tol, o, |s, _| s.map_in_place(entities, &map, axis))
    }

    fn map_in_place(
        &mut self,
        entities: &[EntityId],
        map: &Map,
        axis: Option<EntityId>,
    ) -> Result<(), SketchError> {
        let mut chosen = BTreeSet::new();
        for &id in entities.iter().filter(|&&id| Some(id) != axis) {
            let e = self.entity(id)?;
            if e.reference {
                return Err(SketchError::Operation("sketch.reference_fixed"));
            }
            chosen.extend(e.geometry.points());
            chosen.insert(id);
        }
        if chosen.is_empty() {
            return Err(SketchError::Operation("sketch.nothing_selected"));
        }
        let turned = |a: f64| {
            if map.mirrored {
                map.turn - a
            } else {
                map.turn + a
            }
        };
        for &id in &chosen {
            let Some(e) = self.entities.get_mut(&id) else {
                continue;
            };
            match &mut e.geometry {
                Geometry::Point { at } => *at = map.at.transform_point2(*at),
                Geometry::Circle { radius, .. } => *radius *= map.scale,
                Geometry::Arc { ccw, .. } => *ccw ^= map.mirrored,
                Geometry::Ellipse {
                    radius_x,
                    radius_y,
                    angle,
                    ..
                } => {
                    *radius_x *= map.scale;
                    *radius_y *= map.scale;
                    *angle = turned(*angle);
                }
                Geometry::EllipseArc {
                    radius_x,
                    radius_y,
                    angle,
                    start,
                    end,
                    ..
                } => {
                    *radius_x *= map.scale;
                    *radius_y *= map.scale;
                    *angle = turned(*angle);
                    if map.mirrored {
                        std::mem::swap(start, end);
                    }
                }
                _ => {}
            }
        }
        self.follow(&chosen, map)
    }

    /// Keeps the constraints inside the moved set true: values scale, axis
    /// constraints turn with quarter turns, and held values are read again.
    fn follow(&mut self, moved: &BTreeSet<EntityId>, map: &Map) -> Result<(), SketchError> {
        let quarter = map.turn / (PI / 2.0);
        // Round-off of an angle given as a multiple of a quarter turn.
        const QUARTER_ROUND_OFF: f64 = 1e-12;
        let straight = (quarter - quarter.round()).abs() < QUARTER_ROUND_OFF;
        let swap = straight && (quarter.round() as i64).rem_euclid(2) == 1;
        let flips = !(map.turn.rem_euclid(TAU) == 0.0 && !map.mirrored);
        let inside: Vec<(ConstraintId, K)> = self
            .constraints()
            .filter(|(_, c)| c.kind.entities().iter().all(|e| moved.contains(e)))
            .map(|(i, c)| (i, c.kind.clone()))
            .collect();
        for (id, mut kind) in inside {
            if swap {
                kind = match kind {
                    K::Horizontal { line } => K::Vertical { line },
                    K::Vertical { line } => K::Horizontal { line },
                    K::HorizontalDistance { a, b, value } => K::VerticalDistance { a, b, value },
                    K::VerticalDistance { a, b, value } => K::HorizontalDistance { a, b, value },
                    other => other,
                };
            } else if flips && !straight {
                let axial = matches!(
                    kind,
                    K::Horizontal { .. }
                        | K::Vertical { .. }
                        | K::HorizontalDistance { .. }
                        | K::VerticalDistance { .. }
                );
                if axial {
                    self.constraints.remove(&id);
                    continue;
                }
            }
            match &mut kind {
                K::Angle { value, .. } => {
                    if map.mirrored {
                        *value = -*value;
                    }
                }
                K::Fix { entity, values } => *values = self.held_values(*entity)?,
                other => {
                    if let Some(value) = other.value_mut() {
                        *value *= map.scale;
                    }
                }
            }
            if let Some(c) = self.constraints.get_mut(&id) {
                c.kind = kind;
            }
        }
        Ok(())
    }
}
