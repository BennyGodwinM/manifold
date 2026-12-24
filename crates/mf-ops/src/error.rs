//! Error type of the crate.

use mf_geom::GeomError;
use mf_topo::TopoError;
use thiserror::Error;

use crate::reason::Reason;

/// Errors from modelling operations.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OpsError {
    /// An input is out of range.
    #[error("{operation}: {reason}")]
    InvalidInput {
        /// Operation that rejected it.
        operation: &'static str,
        /// What is wrong.
        reason: Reason,
    },
    /// The request is valid but this case is not implemented.
    #[error("{operation}: not supported: {reason}")]
    Unsupported {
        /// Operation that declined it.
        operation: &'static str,
        /// What is not supported.
        reason: Reason,
    },
    /// The result of the operation would hold no material.
    #[error("{operation}: empty result: {reason}")]
    EmptyResult {
        /// Operation that produced nothing.
        operation: &'static str,
        /// Why.
        reason: Reason,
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
