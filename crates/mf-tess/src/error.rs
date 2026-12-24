//! Errors.

use mf_diag::{msg, msg::Msg};
use mf_topo::{EdgeId, FaceId};

use crate::cdt::CdtError;

/// Why meshing or decoding failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TessError {
    /// An option is out of range.
    #[error("{}", msg!("tess.error.option", cause = Msg::new(*.0)))]
    InvalidOptions(&'static str),
    /// An edge could not be sampled.
    #[error("{}", msg!("tess.error.edge", edge = edge.to_string(), cause = Msg::new(*reason)))]
    Edge {
        /// The edge.
        edge: EdgeId,
        /// What was wrong.
        reason: &'static str,
    },
    /// A face could not be meshed.
    #[error("{}", msg!("tess.error.face", face = face.to_string(), cause = Msg::new(*reason)))]
    Face {
        /// The face.
        face: FaceId,
        /// What was wrong.
        reason: &'static str,
    },
    /// The boundary of a face could not be triangulated.
    #[error("{}", msg!("tess.error.triangulate", face = face.to_string(), cause = Msg::verbatim(source)))]
    Triangulation {
        /// The face.
        face: FaceId,
        /// Triangulator error.
        source: CdtError,
    },
    /// The mesh does not fit 32-bit indices.
    #[error("{}", msg!("tess.error.too_large"))]
    TooLarge,
    /// Binary mesh data is damaged or from an unknown version.
    #[error("{}", msg!("tess.error.decode", cause = Msg::new(*.0)))]
    Decode(&'static str),
}
