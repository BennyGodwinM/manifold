//! Sketch editing operations. Each is transactional: it works on a copy,
//! removes the constraints the edit made false, solves, and only then replaces
//! the sketch.

mod copy;
mod corner;
mod curve;
mod modify;
mod offset;
mod offset_chain;
mod offset_elem;
mod split;
mod transform;
mod trim;

use std::collections::BTreeSet;

use mf_geom::SolveOptions;
use mf_math::{DVec2, Tol};

use crate::constraint::{ConstraintId, ConstraintKind};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::Sketch;
use crate::solver::{SolveReport, SolverOptions, Status, satisfied};

pub use corner::CornerTrim;
pub use transform::Transform;

/// Settings of the editing operations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditOptions {
    /// Solver run after every operation.
    pub solver: SolverOptions,
    /// Effort of the intersections.
    pub intersect: SolveOptions,
    /// Most copies one patterned copy may make.
    pub max_copies: usize,
}

impl Default for EditOptions {
    fn default() -> Self {
        EditOptions {
            solver: SolverOptions::default(),
            intersect: SolveOptions::default(),
            max_copies: 1000,
        }
    }
}

/// An end of a curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The first point.
    Start,
    /// The last point.
    End,
}

/// Side of an offset. `Left` and `Right` are seen walking along the first
/// entity of the chain from its start to its end; `Inward` and `Outward` need
/// a closed chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// To the left.
    Left,
    /// To the right.
    Right,
    /// Into a closed loop.
    Inward,
    /// Out of a closed loop.
    Outward,
}

/// How an offset closes the gap on the outside of a corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerJoin {
    /// Extend both curves until they meet.
    Extend,
    /// Join them with an arc about the original corner.
    Arc,
}

/// What an operation did. All lists are ascending.
#[derive(Debug, Clone, PartialEq)]
pub struct EditReport {
    /// New entities.
    pub created: Vec<EntityId>,
    /// Entities whose shape, position or flags changed.
    pub modified: Vec<EntityId>,
    /// Deleted entities.
    pub removed: Vec<EntityId>,
    /// New constraints.
    pub created_constraints: Vec<ConstraintId>,
    /// Constraints rewritten to keep their meaning.
    pub modified_constraints: Vec<ConstraintId>,
    /// Constraints that no longer made sense.
    pub removed_constraints: Vec<ConstraintId>,
    /// Constraints inside a copied selection that were not copied.
    pub skipped_constraints: Vec<ConstraintId>,
    /// The solve run on the result.
    pub solve: SolveReport,
}

/// What an operation tells the transaction.
#[derive(Default)]
struct Notes {
    skipped: Vec<ConstraintId>,
}

impl Sketch {
    fn transact(
        &mut self,
        tol: &Tol,
        o: &EditOptions,
        edit: impl FnOnce(&mut Sketch, &mut Notes) -> Result<(), SketchError>,
    ) -> Result<EditReport, SketchError> {
        let held = satisfied(self, tol)?;
        let before = self.clone().solve(tol, &o.solver)?.status;
        let mut next = self.clone();
        let mut notes = Notes::default();
        edit(&mut next, &mut notes)?;
        next.prune(&held, tol)?;
        let solve = next.solve(tol, &o.solver)?;
        let worse = match before {
            Status::Solved => solve.status != Status::Solved,
            Status::Conflicting => false,
            Status::NotConverged => solve.status == Status::Conflicting,
        };
        if worse {
            return Err(SketchError::Conflict(solve.conflicting));
        }
        for e in next.entities.values() {
            next.check_geometry(&e.geometry)?;
        }
        let (old, new) = (&*self, &next);
        let mut skipped = notes.skipped;
        skipped.sort_unstable();
        skipped.dedup();
        let report = EditReport {
            created: (new.entities.keys())
                .filter(|i| !old.entities.contains_key(i))
                .copied()
                .collect(),
            modified: (new.entities.iter())
                .filter(|(i, e)| old.entities.get(i).is_some_and(|x| x != *e))
                .map(|(&i, _)| i)
                .collect(),
            removed: (old.entities.keys())
                .filter(|i| !new.entities.contains_key(i))
                .copied()
                .collect(),
            created_constraints: (new.constraints.keys())
                .filter(|i| !old.constraints.contains_key(i))
                .copied()
                .collect(),
            modified_constraints: (new.constraints.iter())
                .filter(|(i, c)| old.constraints.get(i).is_some_and(|x| x != *c))
                .map(|(&i, _)| i)
                .collect(),
            removed_constraints: (old.constraints.keys())
                .filter(|i| !new.constraints.contains_key(i))
                .copied()
                .collect(),
            skipped_constraints: skipped,
            solve,
        };
        *self = next;
        Ok(report)
    }

    /// Removes constraints that no longer fit their entities, and those that
    /// held before the edit and do not hold after it.
    fn prune(&mut self, held: &BTreeSet<ConstraintId>, tol: &Tol) -> Result<(), SketchError> {
        let unfit: Vec<ConstraintId> = (self.constraints.iter())
            .filter(|(_, c)| self.check_constraint(&c.kind).is_err())
            .map(|(&i, _)| i)
            .collect();
        for id in unfit {
            self.constraints.remove(&id);
        }
        let now = satisfied(self, tol)?;
        self.constraints
            .retain(|id, c| !c.driving || !held.contains(id) || now.contains(id));
        Ok(())
    }

    /// Curves defined by a point.
    fn users(&self, point: EntityId) -> Vec<EntityId> {
        (self.entities.iter())
            .filter(|(_, e)| e.geometry.points().contains(&point))
            .map(|(&i, _)| i)
            .collect()
    }

    /// Removes the points no curve is defined by any more, with their
    /// constraints.
    fn drop_orphans(&mut self, points: &[EntityId]) -> Result<(), SketchError> {
        for &p in points {
            let free = self.entities.get(&p).is_some_and(|e| !e.reference);
            if free && self.users(p).is_empty() {
                self.remove_entity(p)?;
            }
        }
        Ok(())
    }

    /// The geometry of a curve that may be edited.
    fn editable(&self, id: EntityId) -> Result<Geometry, SketchError> {
        let e = self.entity(id)?;
        if matches!(e.geometry, Geometry::Point { .. }) {
            Err(SketchError::WrongKind {
                id,
                expected: "a curve",
            })
        } else if e.reference {
            Err(SketchError::Operation(
                "reference geometry cannot be edited",
            ))
        } else {
            Ok(e.geometry.clone())
        }
    }

    /// Adds a curve with the flags of another entity.
    fn add_like(&mut self, geometry: Geometry, like: EntityId) -> Result<EntityId, SketchError> {
        let construction = self.entity(like)?.construction;
        let id = self.add_geometry(geometry)?;
        self.set_construction(id, construction)?;
        Ok(id)
    }

    fn coincide(&mut self, a: EntityId, b: EntityId) -> Result<(), SketchError> {
        self.add_constraint(ConstraintKind::Coincident { a, b })
            .map(|_| ())
    }

    fn new_point(&mut self, at: DVec2) -> Result<EntityId, SketchError> {
        self.add_point(at)
    }
}
