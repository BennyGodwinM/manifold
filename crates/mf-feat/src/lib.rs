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

mod combine;
mod context;
mod disp;
pub mod dress;
pub mod dress_faces;
mod error;
pub mod hash;
pub mod hole;
mod kernel;
pub mod kinds;
pub mod knowledge;
mod limits;
pub mod pattern;
mod plane;
mod range;
mod reference_json;
pub mod refs;
mod register;
mod registry;
mod schema;
mod shape;
pub mod sketch;
mod split;
pub mod sweeps;
mod template;
mod tools;

pub use combine::{ASSEMBLE, CombineMode, combine};
pub use disp::{DISP_TAG, DISP_VERSION, DisplayCache, MAX_DISP_BYTES, NodeDisplay};
pub use error::FeatError;
pub use knowledge::{SketchDimensions, dimension_key, dimension_value};
pub use range::DEFAULT_MODELLING_RANGE;
pub use registry::{FeatureEval, FeatureOutput, FeatureRegistry, node_fingerprint};
pub use schema::{FeatureSchema, MAX_COORDINATE, MAX_EDGES, MAX_PROFILE_POINTS};
pub use schema::{ParamSpec, Produces, ShownWhen};
pub use schema::{UnitKind, ValueType, profile_points};
pub use shape::{
    DEFAULT_SKETCH_DASH, FeatureShapes, ShapeCache, ShapeKey, ShapeMeshes, lod_fingerprint,
};
pub use sketch::SKETCH;
pub use sketch::{SketchOutput, read_sketch, sketch_value};
pub use template::{new_part_template, new_product_template};
