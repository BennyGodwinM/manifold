//! Error type of the crate.

use mf_geom::GeomError;
use thiserror::Error;

use crate::check::Defect;
use crate::ids::Entity;
use crate::reason::Reason;

/// Errors from building, loading, transforming and integrating bodies.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum TopoError {
    /// An index or cross-reference is inconsistent.
    #[error("broken structure at {entity}: {reason}")]
    Structure {
        /// Offending entity.
        entity: Entity,
        /// What is wrong.
        reason: Reason,
    },
    /// The body fails the validity check.
    #[error("invalid body ({} defects), first: {}", .0.len(), first(.0))]
    Invalid(Vec<Defect>),
    /// The transform shears or scales unevenly.
    #[error("transform must be rigid, uniform scale or mirror")]
    NotSimilarity,
    /// No body was given to merge.
    #[error("nothing to merge")]
    NothingToMerge,
    /// Solid and sheet bodies cannot be merged into one.
    #[error("cannot merge solid and sheet bodies")]
    MixedKinds,
    /// A geometric operation failed.
    #[error("geometry of {entity}: {source}")]
    Geometry {
        /// Entity whose geometry failed.
        entity: Entity,
        /// Cause.
        source: GeomError,
    },
    /// A surface integral did not converge or is not finite.
    #[error("integration over {0} failed")]
    Integration(Entity),
}

fn first(d: &[Defect]) -> String {
    d.first().map(ToString::to_string).unwrap_or_default()
}
