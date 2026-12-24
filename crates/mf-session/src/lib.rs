//! The headless Manifold application: open documents, every document command,
//! rebuild, selection, autosave and recovery, and a scene snapshot for a
//! renderer. No UI toolkit: a UI, a script and a test drive it the same way.
//!
//! ```
//! use mf_session::Session;
//! use serde_json::json;
//!
//! # fn main() -> Result<(), mf_session::SessionError> {
//! let mut session = Session::default();
//! session.execute_json("doc.new_part", &json!({}))?;
//! let block = session.execute_json("feature.insert", &json!({"kind": "prim.block"}))?;
//! assert!(block.errors.is_empty());
//! let scene = session.scene()?;
//! assert_eq!(scene.instances.len(), 1);
//! assert_eq!(session.node_for_pick(scene.instances[0].pick_id), block.node);
//! # Ok(())
//! # }
//! ```
//!
//! [`command_table`] lists every operation by id; [`Session::tree`] and
//! [`Session::scene`] / [`Session::scene_delta`] are what a UI draws.
#![warn(missing_docs)]

mod args;
mod commands;
mod dependents;
mod display;
mod document;
mod edit;
mod error;
mod files;
mod hole;
mod insert;
mod instance;
mod knowledge;
mod measure;
mod model;
mod moments;
mod options;
mod part;
mod preview;
mod preview_merge;
mod refs;
mod scene;
mod session;
mod sketch;
mod sketch_annotate;
mod sketch_driven;
mod sketch_ops;
mod sketch_support;
mod stress;
mod tree;

pub use commands::{CommandFn, SessionCommand, command_registry, command_table};
pub use dependents::Dependents;
pub use document::{DocId, Mode, OpenDocument};
pub use error::SessionError;
pub use files::AutosaveReport;
pub use measure::Mass;
pub use options::SessionOptions;
pub use scene::{SceneDelta, SceneInstance, SceneSnapshot, ShapeMap};
pub use session::{NodeError, Report, Session};
pub use sketch_annotate::{PLACE_PREFIX, preview_sketch_ops};
pub use tree::{TreeNode, TreeState};

pub use mf_cmd::Args;
pub use mf_doc::{NodeId, Recovery};
pub use mf_feat::{ShapeKey, ShapeMeshes};
