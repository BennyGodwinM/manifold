//! Modelling operations of the Manifold CAD kernel. Stage 1: primitive solids
//! ([`primitives`]) and exact mass properties ([`mass`]).

mod error;
pub mod mass;
pub mod primitives;

pub use error::OpsError;
pub use mass::{MassProps, edge_length, face_area, mass_properties};
