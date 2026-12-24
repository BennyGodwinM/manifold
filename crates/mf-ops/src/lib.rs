//! Modelling operations of the Manifold CAD kernel: primitive solids
//! ([`primitives`]), extrusion and revolution of profiles ([`sweep`]), boolean
//! operations on solids ([`boolean`]), edge fillets and chamfers ([`blend`]),
//! thickness, shell and draft ([`offset`]) and exact mass properties
//! ([`mass`]).

pub mod blend;
pub mod boolean;
mod error;
mod limits;
pub mod mass;
pub mod offset;
pub mod primitives;
mod reason;
#[doc(hidden)]
pub mod route;
pub mod sweep;

pub use blend::{BlendOptions, ChamferSpec, chamfer_edges, fillet_edges, tangent_chain};
pub use boolean::{BooleanOptions, intersect, subtract, union};
pub use error::OpsError;
pub use mass::{MassProps, edge_length, face_area, mass_properties};
pub use offset::{NeutralPlane, OffsetOptions, ShellDirection, draft_faces, offset_faces, shell};
pub use reason::{Blends, Cause, Face, Faces, Quantity, Reason};
pub use sweep::{Profile, ProfileCurve, extrude, revolve};
