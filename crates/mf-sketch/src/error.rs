//! Error type of the crate.

use mf_diag::msg;
use mf_diag::msg::Msg;
use thiserror::Error;

use crate::constraint::ConstraintId;
use crate::entity::EntityId;

/// Errors from building, loading and querying sketches.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SketchError {
    /// No entity has this id.
    #[error("{}", self.msg())]
    UnknownEntity(EntityId),
    /// No constraint has this id.
    #[error("{}", self.msg())]
    UnknownConstraint(ConstraintId),
    /// The entity is not of a kind the operation accepts.
    #[error("{}", self.msg())]
    WrongKind {
        /// The offending entity.
        id: EntityId,
        /// String key of what was needed.
        expected: &'static str,
    },
    /// A number is not finite or out of range, or a combination makes no sense.
    /// Holds the string key of the reason.
    #[error("{}", self.msg())]
    Invalid(&'static str),
    /// An editing operation has no result for this input. Holds the string key of
    /// the reason.
    #[error("{}", self.msg())]
    Operation(&'static str),
    /// The result of an editing operation would not solve.
    #[error("{}", self.msg())]
    Conflict(Vec<ConstraintId>),
    /// An intersection could not be decided.
    #[error("{}", self.msg())]
    Intersection {
        /// First curve.
        a: EntityId,
        /// Second curve.
        b: EntityId,
        /// What the geometry kernel reported.
        reason: String,
    },
    /// Two records of a loaded sketch share an id, or an id counter is stale.
    #[error("{}", self.msg())]
    DuplicateId(u64),
}

impl SketchError {
    /// The message, with its stable code: that of the reason, where there is one.
    pub fn msg(&self) -> Msg {
        match self {
            Self::UnknownEntity(id) => msg!("sketch.unknown_entity", id = id.to_string()),
            Self::UnknownConstraint(id) => msg!("sketch.unknown_constraint", id = id.to_string()),
            Self::WrongKind { id, expected } => msg!(
                "sketch.wrong_kind",
                id = id.to_string(),
                expected = Msg::new(*expected)
            ),
            Self::Invalid(reason) => msg!("sketch.invalid", cause = Msg::new(*reason)),
            Self::Operation(reason) => msg!("sketch.operation", cause = Msg::new(*reason)),
            Self::Conflict(ids) => {
                let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
                msg!("sketch.conflict", ids = ids.join(", "))
            }
            Self::Intersection { a, b, reason } => msg!(
                "sketch.intersection",
                a = a.to_string(),
                b = b.to_string(),
                reason = reason
            ),
            Self::DuplicateId(id) => msg!("sketch.duplicate_id", id = *id),
        }
    }
}
