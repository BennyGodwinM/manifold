//! Editing and removal.

use std::collections::BTreeSet;

use mf_math::DVec2;

use crate::constraint::ConstraintId;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, finite_point, positive};

/// What [`Sketch::remove_entity`] took out, ids ascending.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    /// The entity itself and every curve defined by it.
    pub entities: Vec<EntityId>,
    /// Constraints that referred to any of those.
    pub constraints: Vec<ConstraintId>,
}

impl Sketch {
    /// Removes an entity, the curves built on it (if it is a point) and every
    /// dependent constraint.
    pub fn remove_entity(&mut self, id: EntityId) -> Result<Removed, SketchError> {
        self.entity(id)?;
        let mut gone = BTreeSet::from([id]);
        for (&other, e) in &self.entities {
            if e.geometry.points().contains(&id) {
                gone.insert(other);
            }
        }
        let constraints: Vec<ConstraintId> = self
            .constraints
            .iter()
            .filter(|(_, c)| c.kind.entities().iter().any(|e| gone.contains(e)))
            .map(|(&i, _)| i)
            .collect();
        for c in &constraints {
            self.constraints.remove(c);
        }
        for e in &gone {
            self.entities.remove(e);
        }
        Ok(Removed {
            entities: gone.into_iter().collect(),
            constraints,
        })
    }

    /// Removes one constraint.
    pub fn remove_constraint(&mut self, id: ConstraintId) -> Result<(), SketchError> {
        self.constraints
            .remove(&id)
            .map(|_| ())
            .ok_or(SketchError::UnknownConstraint(id))
    }

    /// Moves a point without solving.
    pub fn set_point(&mut self, id: EntityId, to: DVec2) -> Result<(), SketchError> {
        finite_point(to)?;
        self.point(id)?;
        if let Some(e) = self.entities.get_mut(&id) {
            e.geometry = Geometry::Point { at: to };
        }
        Ok(())
    }

    /// Changes the radius of a circle without solving.
    pub fn set_circle_radius(&mut self, id: EntityId, to: f64) -> Result<(), SketchError> {
        positive(to)?;
        self.entity(id)?;
        match self.entities.get_mut(&id).map(|e| &mut e.geometry) {
            Some(Geometry::Circle { radius, .. }) => {
                *radius = to;
                Ok(())
            }
            _ => Err(SketchError::WrongKind {
                id,
                expected: "a circle",
            }),
        }
    }

    /// Replaces the shape of an entity, keeping its id and flags. Constraints
    /// must still fit, otherwise nothing changes.
    pub fn set_geometry(&mut self, id: EntityId, geometry: Geometry) -> Result<(), SketchError> {
        self.check_geometry(&geometry)?;
        let was_point = matches!(self.entity(id)?.geometry, Geometry::Point { .. });
        if was_point != matches!(geometry, Geometry::Point { .. }) {
            return Err(SketchError::Invalid("cannot turn a point into a curve"));
        }
        let mut next = self.clone();
        if let Some(e) = next.entities.get_mut(&id) {
            e.geometry = geometry;
        }
        for c in next.constraints.values() {
            next.check_constraint(&c.kind)?;
        }
        *self = next;
        Ok(())
    }

    /// Marks helper geometry.
    pub fn set_construction(&mut self, id: EntityId, on: bool) -> Result<(), SketchError> {
        self.entity(id)?;
        if let Some(e) = self.entities.get_mut(&id) {
            e.construction = on;
        }
        Ok(())
    }

    /// Marks an entity and its defining points as fixed reference geometry (or
    /// releases them).
    pub fn set_reference(&mut self, id: EntityId, on: bool) -> Result<(), SketchError> {
        let mut all = self.entity(id)?.geometry.points();
        all.push(id);
        for i in all {
            if let Some(e) = self.entities.get_mut(&i) {
                e.reference = on;
            }
        }
        Ok(())
    }

    /// Changes the value of a dimension without solving.
    pub fn set_value(&mut self, id: ConstraintId, value: f64) -> Result<(), SketchError> {
        let mut kind = self.constraint(id)?.kind.clone();
        *kind
            .value_mut()
            .ok_or(SketchError::Invalid("constraint is not a dimension"))? = value;
        self.check_constraint(&kind)?;
        if let Some(c) = self.constraints.get_mut(&id) {
            c.kind = kind;
        }
        Ok(())
    }

    /// Switches a dimension between driving and reference.
    pub fn set_driving(&mut self, id: ConstraintId, driving: bool) -> Result<(), SketchError> {
        if self.constraint(id)?.kind.value().is_none() && !driving {
            return Err(SketchError::Invalid("only dimensions can be non-driving"));
        }
        if let Some(c) = self.constraints.get_mut(&id) {
            c.driving = driving;
        }
        Ok(())
    }
}
