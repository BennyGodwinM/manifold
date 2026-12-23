//! Feature kinds of Manifold: schemas and evaluators that bind `mf-doc` nodes
//! to `mf-ops` operations, the content-addressed shape cache and the encoding
//! of the `DISP` display-cache section.
//!
//! * [`FeatureRegistry`] holds one [`FeatureSchema`] per kind, so a UI builds
//!   parameter panels from data and plug-ins add kinds with
//!   [`FeatureRegistry::register`].
//! * [`FeatureRegistry::evaluators`] produces the `mf-doc` evaluator table;
//!   evaluators see the tolerance of the document being rebuilt.
//! * [`ShapeCache`] turns bodies into shared level-of-detail meshes keyed by
//!   their content, which is what makes instancing work.
//! * [`DisplayCache`] is stored in files so that a product opens without
//!   running a single evaluator.
#![warn(missing_docs)]

mod disp;
mod error;
pub mod hash;
pub mod kinds;
mod registry;
mod schema;
mod shape;
mod template;

pub use disp::{DISP_TAG, DISP_VERSION, DisplayCache, MAX_DISP_BYTES, NodeDisplay};
pub use error::FeatError;
pub use registry::{FeatureEval, FeatureOutput, FeatureRegistry, node_fingerprint};
pub use schema::{FeatureSchema, MAX_COORDINATE, MAX_PROFILE_POINTS, ParamSpec, Produces};
pub use schema::{UnitKind, ValueType, profile_points};
pub use shape::{ShapeCache, ShapeKey, ShapeMeshes, lod_fingerprint};
pub use template::{new_part_template, new_product_template};
