//! Error type of the crate.

use thiserror::Error;

use crate::constraint::ConstraintId;
use crate::entity::EntityId;

/// Errors from building, loading and querying sketches.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SketchError {
    /// No entity has this id.
    #[error("sketch has no entity {0}")]
    UnknownEntity(EntityId),
    /// No constraint has this id.
    #[error("sketch has no constraint {0}")]
    UnknownConstraint(ConstraintId),
    /// The entity is not of a kind the operation accepts.
    #[error("entity {id} is not {expected}")]
    WrongKind {
        /// The offending entity.
        id: EntityId,
        /// What was needed.
        expected: &'static str,
    },
    /// A number is not finite or out of range, or a combination makes no sense.
    #[error("invalid input: {0}")]
    Invalid(&'static str),
    /// An editing operation has no result for this input.
    #[error("operation not possible: {0}")]
    Operation(&'static str),
    /// The result of an editing operation would not solve.
    #[error("the result would not satisfy its constraints (conflicting: {0:?})")]
    Conflict(Vec<ConstraintId>),
    /// An intersection could not be decided.
    #[error("intersection of {a} and {b} failed: {reason}")]
    Intersection {
        /// First curve.
        a: EntityId,
        /// Second curve.
        b: EntityId,
        /// What the geometry kernel reported.
        reason: String,
    },
    /// Two records of a loaded sketch share an id, or an id counter is stale.
    #[error("duplicate or unissued id {0}")]
    DuplicateId(u64),
}
