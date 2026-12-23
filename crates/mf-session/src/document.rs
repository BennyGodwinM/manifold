//! One open document and the display state derived from it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use mf_doc::{Document, JournalOwner, NodeId, NodeState, Output, Section};
use mf_feat::{FeatureRegistry, NodeDisplay, ShapeCache, ShapeKey};
use serde::Serialize;

use crate::display;
use crate::model::ExternalModel;
use crate::scene::SceneState;

/// Identity of an open document within a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct DocId(pub u64);

impl fmt::Display for DocId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// How much of a document is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Mode {
    /// Tree and display cache only; no evaluator has run.
    Lightweight,
    /// Geometry is built.
    Design,
}

/// What a node shows, and the result it was derived from.
#[derive(Clone, Default)]
pub(crate) struct Shown {
    pub(crate) entry: NodeDisplay,
    pub(crate) source: Option<Output>,
    /// For a body: the shapes of its solid by the feature they show.
    pub(crate) groups: Vec<(NodeId, ShapeKey)>,
}

/// An open part or product.
pub struct OpenDocument {
    pub(crate) id: DocId,
    pub(crate) document: Document,
    pub(crate) path: Option<PathBuf>,
    pub(crate) saved_revision: Option<u64>,
    pub(crate) selection: Vec<NodeId>,
    pub(crate) mode: Mode,
    pub(crate) cache: ShapeCache,
    /// Thumbnail and unknown sections, written back on save.
    pub(crate) extra: Vec<Section>,
    pub(crate) shown: BTreeMap<NodeId, Shown>,
    /// Detail-level fingerprint of the meshes in a lightweight document.
    pub(crate) lod_fingerprint: u128,
    pub(crate) externals: BTreeMap<PathBuf, Result<Arc<ExternalModel>, String>>,
    pub(crate) scene: SceneState,
    pub(crate) journaled_revision: Option<u64>,
    pub(crate) last_autosave: Option<Instant>,
    /// Journal written by this session.
    pub(crate) journal: Option<PathBuf>,
    /// The lock that tells other instances this document's journal is live.
    pub(crate) owner: Option<JournalOwner>,
    /// A journal of an earlier session that must not be overwritten.
    pub(crate) pending_recovery: bool,
    /// The document before a preview began.
    pub(crate) preview: Option<Box<Document>>,
    /// Warnings of the last rebuild.
    pub(crate) warnings: BTreeMap<NodeId, String>,
}

impl OpenDocument {
    /// Identity in the session.
    pub fn id(&self) -> DocId {
        self.id
    }

    /// The document model.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// File it was opened from or saved to.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether there are changes that are not in the file.
    pub fn is_dirty(&self) -> bool {
        self.saved_revision != Some(self.document.revision())
    }

    /// Selected nodes in selection order.
    pub fn selection(&self) -> &[NodeId] {
        &self.selection
    }

    /// Lightweight or design.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The shape cache.
    pub fn shapes(&self) -> &ShapeCache {
        &self.cache
    }

    /// The error shown on a node, if any: a failed formula, else a failed
    /// rebuild.
    pub fn node_error(&self, id: NodeId) -> Option<&str> {
        let formula = self
            .document
            .node_formula_error(id)
            .filter(|_| !self.document.node(id).is_some_and(|n| n.is_suppressed()));
        formula.or_else(|| self.build_error(id))
    }

    /// The error of building a node, if any.
    pub(crate) fn build_error(&self, id: NodeId) -> Option<&str> {
        let node = self.document.node(id)?;
        match (&node.state, self.mode) {
            (NodeState::Suppressed, _) => None,
            (NodeState::Error(e), _) => Some(e),
            (NodeState::UpToDate | NodeState::Dirty, _) => {
                self.shown.get(&id).and_then(|s| s.entry.error.as_deref())
            }
        }
    }

    /// The warning shown on a node, if any.
    pub fn node_warning(&self, id: NodeId) -> Option<&str> {
        self.warnings.get(&id).map(String::as_str)
    }

    /// After a rebuild: collects the warnings of re-attached references and
    /// moves their hints along. With `join_last_step` the new hints are undone
    /// with the edit that caused them.
    pub(crate) fn follow_references(&mut self, features: &FeatureRegistry, join_last_step: bool) {
        let followed =
            mf_feat::refs::follow_references(&self.document, features.reference_margin());
        self.warnings.clear();
        let mut hints = Vec::new();
        for f in followed {
            if let Some(warning) = f.warning {
                self.warnings.insert(f.node, warning);
            }
            if let Some(hint) = f.hint {
                hints.push((f.node, f.param, f.item, hint));
            }
        }
        self.document.refresh_hints(&hints, join_last_step);
    }

    /// Brings `shown` in line with the results of the last rebuild,
    /// tessellating bodies that are new.
    pub(crate) fn refresh_shapes(&mut self, features: &FeatureRegistry, spare: usize) {
        let old = std::mem::take(&mut self.shown);
        self.shown = display::refresh(&self.document, features, &mut self.cache, old);
        let mut used: BTreeSet<_> = self
            .shown
            .values()
            .flat_map(|s| {
                let groups = s.groups.iter().map(|g| g.1);
                s.entry.keys.iter().copied().chain(groups)
            })
            .collect();
        for external in self.externals.values().flatten() {
            used.extend(external.items.iter().map(|i| i.shape));
        }
        self.cache.retain(&used, spare);
    }

    /// Builds all geometry if the document is lightweight.
    pub(crate) fn ensure_design(&mut self, features: &FeatureRegistry, spare: usize) {
        if self.mode == Mode::Design {
            return;
        }
        self.document.rebuild(&features.evaluators());
        self.follow_references(features, false);
        self.mode = Mode::Design;
        self.refresh_shapes(features, spare);
        self.scene.invalidate();
    }

    /// Drops selected nodes that no longer exist.
    pub(crate) fn prune_selection(&mut self) {
        let document = &self.document;
        self.selection.retain(|&id| document.node(id).is_some());
    }
}
