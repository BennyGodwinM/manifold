//! The sketch container: adding entities and constraints, and queries.

use std::collections::BTreeMap;

use mf_geom::NurbsCurve2;
use mf_math::DVec2;

use crate::constraint::{Constraint, ConstraintId, ConstraintKind};
use crate::entity::{Entity, EntityId, Geometry};
use crate::error::SketchError;

/// A 2-D sketch: entities and constraints under stable ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sketch {
    pub(crate) entities: BTreeMap<EntityId, Entity>,
    pub(crate) constraints: BTreeMap<ConstraintId, Constraint>,
    pub(crate) next_entity: u64,
    pub(crate) next_constraint: u64,
}

pub(crate) fn finite_point(p: DVec2) -> Result<(), SketchError> {
    if p.is_finite() {
        Ok(())
    } else {
        Err(SketchError::Invalid("sketch.point_not_finite"))
    }
}

pub(crate) fn positive(r: f64) -> Result<(), SketchError> {
    if r > 0.0 && r.is_finite() {
        Ok(())
    } else {
        Err(SketchError::Invalid("sketch.radius_not_positive"))
    }
}

impl Sketch {
    /// Empty sketch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Entities in id order.
    pub fn entities(&self) -> impl Iterator<Item = (EntityId, &Entity)> {
        self.entities.iter().map(|(&i, e)| (i, e))
    }

    /// Constraints in id order.
    pub fn constraints(&self) -> impl Iterator<Item = (ConstraintId, &Constraint)> {
        self.constraints.iter().map(|(&i, c)| (i, c))
    }

    /// One entity.
    pub fn entity(&self, id: EntityId) -> Result<&Entity, SketchError> {
        self.entities.get(&id).ok_or(SketchError::UnknownEntity(id))
    }

    /// One constraint.
    pub fn constraint(&self, id: ConstraintId) -> Result<&Constraint, SketchError> {
        self.constraints
            .get(&id)
            .ok_or(SketchError::UnknownConstraint(id))
    }

    /// Position of a point entity.
    pub fn point(&self, id: EntityId) -> Result<DVec2, SketchError> {
        match self.entity(id)?.geometry {
            Geometry::Point { at } => Ok(at),
            _ => Err(SketchError::WrongKind {
                id,
                expected: "sketch.kind.point",
            }),
        }
    }

    /// Radius of a circle or arc.
    pub fn radius(&self, id: EntityId) -> Result<f64, SketchError> {
        match self.entity(id)?.geometry {
            Geometry::Circle { radius, .. } => Ok(radius),
            Geometry::Arc { center, start, .. } => {
                Ok(self.point(center)?.distance(self.point(start)?))
            }
            _ => Err(SketchError::WrongKind {
                id,
                expected: "sketch.kind.circle_or_arc",
            }),
        }
    }

    pub(crate) fn line_ends(&self, id: EntityId) -> Result<(EntityId, EntityId), SketchError> {
        match self.entity(id)?.geometry {
            Geometry::Line { start, end } => Ok((start, end)),
            _ => Err(SketchError::WrongKind {
                id,
                expected: "sketch.kind.line",
            }),
        }
    }

    /// Checks that a geometry refers to existing points and has sound numbers.
    pub(crate) fn check_geometry(&self, g: &Geometry) -> Result<(), SketchError> {
        for p in g.points() {
            self.point(p)?;
        }
        match g {
            Geometry::Point { at } => finite_point(*at),
            Geometry::Line { start, end } if start == end => {
                Err(SketchError::Invalid("sketch.line_two_points"))
            }
            Geometry::Circle { radius, .. } => positive(*radius),
            Geometry::Arc {
                center, start, end, ..
            } if center == start || center == end => {
                Err(SketchError::Invalid("sketch.centre_as_end"))
            }
            Geometry::Ellipse {
                radius_x,
                radius_y,
                angle,
                ..
            } => {
                positive(*radius_x)?;
                positive(*radius_y)?;
                if angle.is_finite() {
                    Ok(())
                } else {
                    Err(SketchError::Invalid("sketch.angle_not_finite"))
                }
            }
            Geometry::Spline { points } if points.len() < 2 => {
                Err(SketchError::Invalid("sketch.spline_two_points"))
            }
            Geometry::EllipseArc {
                center,
                start,
                end,
                radius_x,
                radius_y,
                angle,
            } => {
                if center == start || center == end || start == end {
                    return Err(SketchError::Invalid("sketch.elliptic_points"));
                }
                positive(*radius_x)?;
                positive(*radius_y)?;
                if angle.is_finite() {
                    Ok(())
                } else {
                    Err(SketchError::Invalid("sketch.angle_not_finite"))
                }
            }
            Geometry::ControlSpline {
                control,
                knots,
                degree,
            } => {
                let at = control
                    .iter()
                    .map(|&p| self.point(p))
                    .collect::<Result<Vec<_>, _>>()?;
                NurbsCurve2::new(*degree, knots.clone(), at, None)
                    .map(|_| ())
                    .map_err(|_| SketchError::Invalid("sketch.bad_control_spline"))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn add_geometry(&mut self, geometry: Geometry) -> Result<EntityId, SketchError> {
        self.check_geometry(&geometry)?;
        let id = EntityId(self.next_entity);
        self.next_entity =
            id.0.checked_add(1)
                .ok_or(SketchError::Invalid("sketch.entity_ids_exhausted"))?;
        self.entities.insert(
            id,
            Entity {
                geometry,
                construction: false,
                reference: false,
            },
        );
        Ok(id)
    }

    /// Adds a point.
    pub fn add_point(&mut self, at: DVec2) -> Result<EntityId, SketchError> {
        self.add_geometry(Geometry::Point { at })
    }

    /// Adds a segment between two points.
    pub fn add_line(&mut self, start: EntityId, end: EntityId) -> Result<EntityId, SketchError> {
        self.add_geometry(Geometry::Line { start, end })
    }

    /// Adds a circle.
    pub fn add_circle(&mut self, center: EntityId, radius: f64) -> Result<EntityId, SketchError> {
        self.add_geometry(Geometry::Circle { center, radius })
    }

    /// Adds an arc from `start` to `end`.
    pub fn add_arc(
        &mut self,
        center: EntityId,
        start: EntityId,
        end: EntityId,
        ccw: bool,
    ) -> Result<EntityId, SketchError> {
        self.add_geometry(Geometry::Arc {
            center,
            start,
            end,
            ccw,
        })
    }

    /// Adds an ellipse.
    pub fn add_ellipse(
        &mut self,
        center: EntityId,
        radius_x: f64,
        radius_y: f64,
        angle: f64,
    ) -> Result<EntityId, SketchError> {
        self.add_geometry(Geometry::Ellipse {
            center,
            radius_x,
            radius_y,
            angle,
        })
    }

    /// Adds a spline through the points.
    pub fn add_spline(&mut self, points: &[EntityId]) -> Result<EntityId, SketchError> {
        self.add_geometry(Geometry::Spline {
            points: points.to_vec(),
        })
    }

    /// Adds a driving constraint. Nothing moves until the next solve.
    pub fn add_constraint(
        &mut self,
        mut kind: ConstraintKind,
    ) -> Result<ConstraintId, SketchError> {
        if let ConstraintKind::Fix { entity, values } = &mut kind
            && values.is_empty()
        {
            *values = self.held_values(*entity)?;
        }
        self.check_constraint(&kind)?;
        let id = ConstraintId(self.next_constraint);
        self.next_constraint =
            id.0.checked_add(1)
                .ok_or(SketchError::Invalid("sketch.constraint_ids_exhausted"))?;
        self.constraints.insert(
            id,
            Constraint {
                kind,
                driving: true,
            },
        );
        Ok(id)
    }

    /// The numbers a [`ConstraintKind::Fix`] holds, at their current values.
    pub(crate) fn held_values(&self, id: EntityId) -> Result<Vec<f64>, SketchError> {
        let g = &self.entity(id)?.geometry;
        let mut out = Vec::new();
        if let Geometry::Point { at } = g {
            out.extend([at.x, at.y]);
        }
        for p in g.points() {
            let at = self.point(p)?;
            out.extend([at.x, at.y]);
        }
        match *g {
            Geometry::Circle { radius, .. } => out.push(radius),
            Geometry::Ellipse {
                radius_x,
                radius_y,
                angle,
                ..
            }
            | Geometry::EllipseArc {
                radius_x,
                radius_y,
                angle,
                ..
            } => out.extend([radius_x, radius_y, angle]),
            _ => {}
        }
        Ok(out)
    }

    /// Current value of a dimension as measured on the geometry.
    pub fn measure(&self, id: ConstraintId) -> Result<f64, SketchError> {
        use ConstraintKind as K;
        let p = |i| self.point(i);
        let dir = |l| -> Result<DVec2, SketchError> {
            let (a, b) = self.line_ends(l)?;
            Ok(self.point(b)? - self.point(a)?)
        };
        match self.constraint(id)?.kind {
            K::Distance { a, b, .. } => Ok(p(a)?.distance(p(b)?)),
            K::HorizontalDistance { a, b, .. } => Ok((p(b)?.x - p(a)?.x).abs()),
            K::VerticalDistance { a, b, .. } => Ok((p(b)?.y - p(a)?.y).abs()),
            K::PointLineDistance { point, line, .. } => {
                let d = dir(line)?;
                let w = p(point)? - p(self.line_ends(line)?.0)?;
                Ok(d.try_normalize()
                    .map_or(w.length(), |u| u.perp_dot(w).abs()))
            }
            K::Length { line, .. } => Ok(dir(line)?.length()),
            K::Angle { a, b, .. } => {
                let (u, v) = (dir(a)?, dir(b)?);
                Ok(u.perp_dot(v).atan2(u.dot(v)))
            }
            K::Radius { curve, .. } => self.radius(curve),
            K::Diameter { curve, .. } => Ok(2.0 * self.radius(curve)?),
            K::SemiAxis { curve, y, .. } => match self.entity(curve)?.geometry {
                Geometry::Ellipse {
                    radius_x, radius_y, ..
                }
                | Geometry::EllipseArc {
                    radius_x, radius_y, ..
                } => Ok(if y { radius_y } else { radius_x }),
                _ => Err(SketchError::WrongKind {
                    id: curve,
                    expected: "sketch.kind.ellipse",
                }),
            },
            _ => Err(SketchError::Invalid("sketch.not_dimension")),
        }
    }
}
