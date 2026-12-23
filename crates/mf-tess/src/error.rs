//! Errors.

use mf_topo::{EdgeId, FaceId};

use crate::cdt::CdtError;

/// Why meshing or decoding failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TessError {
    /// An option is out of range.
    #[error("invalid tessellation option: {0}")]
    InvalidOptions(&'static str),
    /// An edge could not be sampled.
    #[error("cannot tessellate edge {edge}: {reason}")]
    Edge {
        /// The edge.
        edge: EdgeId,
        /// What was wrong.
        reason: &'static str,
    },
    /// A face could not be meshed.
    #[error("cannot tessellate face {face}: {reason}")]
    Face {
        /// The face.
        face: FaceId,
        /// What was wrong.
        reason: &'static str,
    },
    /// The boundary of a face could not be triangulated.
    #[error("cannot triangulate face {face}: {source}")]
    Triangulation {
        /// The face.
        face: FaceId,
        /// Triangulator error.
        source: CdtError,
    },
    /// The mesh does not fit 32-bit indices.
    #[error("mesh exceeds 32-bit index range")]
    TooLarge,
    /// Binary mesh data is damaged or from an unknown version.
    #[error("invalid mesh data: {0}")]
    Decode(&'static str),
}
