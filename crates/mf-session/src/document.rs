//! One open document and the display state derived from it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use mf_diag::msg::Msg;
use mf_doc::{Document, JournalOwner, NodeId, NodeState, Output, Section};
use mf_feat::{FeatureRegistry, NodeDisplay, ShapeCache, ShapeKey};
use serde::Serialize;

use crate::display;
use crate::model::ExternalModel;
use crate::model::Loader;
use crate::options::SessionOptions;
use crate::scene::SceneState;
use crate::session::selection_test;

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

/// Results of following references, by node and the stamp of its result.
pub(crate) type Followings = HashMap<(NodeId, u128), Vec<mf_feat::refs::Followed>>;
/// Followings kept before they are all forgotten.
const MAX_FOLLOWINGS: usize = 4096;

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
    pub(crate) externals: BTreeMap<PathBuf, Result<Arc<ExternalModel>, Msg>>,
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
    pub(crate) warnings: BTreeMap<NodeId, Msg>,
    pub(crate) followings: Followings,
    /// Integrals of faces measured before.
    pub(crate) faces: crate::moments::Faces,
    /// Bytes of meshes kept that nothing shows.
    pub(crate) spare_mesh_bytes: usize,
    /// Nodes whose `shown` entry has an error.
    pub(crate) shown_errors: BTreeSet<NodeId>,
    /// The revision and the steps the walk over the occurrences took then.
    pub(crate) expansion: Option<(u64, usize)>,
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

    /// A message in the words and units of this document.
    pub(crate) fn words(&self, message: &Msg) -> String {
        message.render(&self.document.units().number_format())
    }

    /// The error of placing or reading a node, in words.
    pub(crate) fn scene_error(&self, id: NodeId) -> Option<String> {
        self.scene.errors.get(&id).map(|m| self.words(m))
    }

    /// The stable code of an error or warning text of a node; `node.error`
    /// for one that was read back from a file and not made again.
    pub(crate) fn error_code(&self, id: NodeId, text: &str) -> String {
        let scene = self.scene.errors.get(&id).filter(|m| self.words(m) == text);
        let message = scene.or_else(|| self.document.message_of(text));
        message.map_or("node.error", Msg::code).to_owned()
    }

    /// The warning shown on a node, if any.
    pub fn node_warning(&self, id: NodeId) -> Option<String> {
        self.warnings.get(&id).map(|m| self.words(m))
    }

    /// After a rebuild: collects the warnings of re-attached references and
    /// moves their hints along. With `join_last_step` the new hints are undone
    /// with the edit that caused them.
    pub(crate) fn follow_references(&mut self, features: &FeatureRegistry, join_last_step: bool) {
        let margin = features.reference_margin();
        let mut followed = Vec::new();
        if self.followings.len() > MAX_FOLLOWINGS {
            self.followings.clear();
        }
        for id in self.document.sub_shape_nodes() {
            let Some(stamp) = self.document.result_stamp(id) else {
                followed.extend(mf_feat::refs::follow_node(&self.document, id, margin));
                continue;
            };
            let found = self
                .followings
                .entry((id, stamp))
                .or_insert_with(|| mf_feat::refs::follow_node(&self.document, id, margin));
            followed.extend(found.iter().cloned());
        }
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
    /// tessellating bodies that are new. Only what changed is looked at.
    pub(crate) fn refresh_shapes(&mut self, features: &FeatureRegistry, spare: usize) {
        let touched = self.document.take_touched();
        self.refresh(features, spare, &touched);
    }

    /// [`OpenDocument::refresh_shapes`] for every node.
    pub(crate) fn refresh_all_shapes(&mut self, features: &FeatureRegistry, spare: usize) {
        self.document.take_touched();
        let all = self.document.nodes().map(|n| n.id);
        let all: BTreeSet<NodeId> = all.chain(self.shown.keys().copied()).collect();
        self.refresh(features, spare, &all);
    }

    fn refresh(&mut self, features: &FeatureRegistry, spare: usize, ids: &BTreeSet<NodeId>) {
        let changed = display::refresh(
            &self.document,
            features,
            &mut self.cache,
            &mut self.shown,
            &mut self.shown_errors,
            ids,
        );
        if !changed {
            return;
        }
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
        let bytes = self.spare_mesh_bytes;
        self.cache.retain_within(&used, spare, bytes);
    }

    /// Builds all geometry if the document is lightweight.
    pub(crate) fn ensure_design(&mut self, features: &FeatureRegistry, spare: usize) {
        if self.mode == Mode::Design {
            return;
        }
        self.document.rebuild(&features.evaluators());
        self.follow_references(features, false);
        self.mode = Mode::Design;
        self.refresh_all_shapes(features, spare);
        self.scene.invalidate();
    }

    /// Draws the instance just added at the end of the product into the scene
    /// without computing the rest again; `false` if it has to be.
    pub(crate) fn append_instance(
        &mut self,
        features: &FeatureRegistry,
        options: &SessionOptions,
    ) -> bool {
        let root = self.document.root();
        let added = self.document.node(root).and_then(|r| r.children.last());
        let Some(node) = added.and_then(|&id| self.document.node(id)) else {
            return false;
        };
        if !self.scene.is_valid() || node.kind != mf_doc::product::INSTANCE_KIND {
            return false;
        }
        let shown = &self.shown;
        let keys = |id| {
            shown
                .get(&id)
                .map(|s| s.entry.keys.clone())
                .unwrap_or_default()
        };
        let mut loader = Loader {
            features,
            options,
            cache: &mut self.cache,
            externals: &mut self.externals,
            need_bodies: false,
            units: false,
            stack: Vec::new(),
        };
        let flat = loader.appended(&self.document, &keys, node, &mut self.scene.numbering());
        if self.scene.len() + flat.items.len() > options.max_instances {
            return false;
        }
        let selected = selection_test(&self.document, &self.selection);
        self.scene.append(
            flat,
            &self.cache,
            &selected,
            options.default_color,
            options.delta_history,
        );
        true
    }

    /// Drops selected nodes that no longer exist.
    pub(crate) fn prune_selection(&mut self) {
        let document = &self.document;
        self.selection.retain(|&id| document.node(id).is_some());
    }
}
