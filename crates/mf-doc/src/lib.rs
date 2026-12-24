//! Manifold document model, independent of the geometry kernel.
//!
//! A [`Document`] is a specification tree of [`Node`]s carrying typed
//! [`Param`]s. References between nodes form a dependency graph that drives
//! incremental [rebuild](Document::rebuild). Every mutation goes through
//! [`Document::transact`], which makes it undoable.
//!
//! ```
//! use mf_doc::{DocKind, Document, NodeSpec, Value};
//!
//! # fn main() -> mf_doc::Result<()> {
//! let mut doc = Document::new(DocKind::Part, "bracket");
//! let root = doc.root();
//! let pad = doc.transact("Pad", |tx| {
//!     tx.add(root, NodeSpec::new("pad", "Pad.1").with_param("height", Value::Length(10.0)))
//! })?;
//! assert!(doc.node(pad).is_some());
//! doc.undo();
//! assert!(doc.node(pad).is_none());
//! # Ok(())
//! # }
//! ```
#![warn(missing_docs)]

pub mod autosave;
pub mod container;
pub mod document;
pub mod error;
pub mod formula;
mod graph;
pub mod history;
mod index;
mod memo;
pub mod migrations;
pub mod node;
mod owner;
pub mod product;
pub mod rebuild;
mod said;
pub mod sequence;
pub mod units;
pub mod value;

pub use autosave::{
    DEFAULT_KEPT_RECOVERIES, Recovery, RecoveryTarget, discard_recovery, find_recoveries,
    find_recovery, find_unsaved_recoveries, keep_recovery, recovery_path, unsaved_recovery_path,
    write_recovery,
};
pub use container::{
    Codec, Container, ContainerFile, LoadedDocument, Manifest, Section, atomic_write,
    load_document, load_document_with, save_document,
};
pub use document::{DocKind, Document, Tolerance};
pub use error::{DocError, Result};
pub use formula::{
    FormulaHost, MEMBER_NAME_PREFIX, MEMBER_PREFIX, Member, PARAMETERS_KIND, Relation, expr_value,
    param_type,
};
pub use history::{DEFAULT_UNDO_DEPTH, Transaction};
pub use memo::DEFAULT_CACHE_BUDGET;
pub use migrations::{CURRENT_SCHEMA_VERSION, Migration, Migrations};
pub use node::{Node, NodeId, NodeSpec, NodeState, ParamMap};
pub use owner::{JournalOwner, journal_owner_alive};
pub use product::{
    Instance, InstanceIter, InstanceSource, SourceNode, resolve_source_path, validate_source_path,
};
pub use rebuild::{Cause, Evaluation, Evaluator, EvaluatorRegistry, Inputs, Output, RebuildReport};
pub use sequence::IN_WORK;
pub use units::{AngleUnit, LengthUnit, Units};
pub use value::{IDENTITY, MAX_POINTS, MAX_SUB_NAME, MAX_SUB_REFS, Param, SubList, SubRef, Value};
