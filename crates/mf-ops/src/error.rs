//! Error type of the crate.

use mf_geom::GeomError;
use mf_topo::TopoError;
use thiserror::Error;

/// Errors from modelling operations.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OpsError {
    /// An input is out of range.
    #[error("{operation}: {reason}")]
    InvalidInput {
        /// Operation that rejected it.
        operation: &'static str,
        /// What is wrong.
        reason: String,
    },
    /// Building or querying the body failed.
    #[error("{operation}: {source}")]
    Topology {
        /// Operation that failed.
        operation: &'static str,
        /// Cause.
        source: TopoError,
    },
    /// A geometric construction failed.
    #[error("{operation}: {source}")]
    Geometry {
        /// Operation that failed.
        operation: &'static str,
        /// Cause.
        source: GeomError,
    },
}
