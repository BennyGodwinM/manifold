//! One open document and the display state derived from it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use mf_doc::{Document, JournalOwner, NodeId, NodeState, Output, Section};
use mf_feat::{
    FeatureOutput, FeatureRegistry, NodeDisplay, Produces, ShapeCache, node_fingerprint,
};
use serde::Serialize;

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
}

fn same(a: Option<&Output>, b: Option<&Output>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b)),
        (None, None) => true,
        _ => false,
    }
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

    /// The error shown on a node, if any.
    pub fn node_error(&self, id: NodeId) -> Option<&str> {
        let node = self.document.node(id)?;
        match (&node.state, self.mode) {
            (NodeState::Suppressed, _) => None,
            (NodeState::Error(e), _) => Some(e),
            (NodeState::UpToDate | NodeState::Dirty, _) => {
                self.shown.get(&id).and_then(|s| s.entry.error.as_deref())
            }
        }
    }

    /// Brings `shown` in line with the results of the last rebuild,
    /// tessellating bodies that are new.
    pub(crate) fn refresh_shapes(&mut self, features: &FeatureRegistry, spare: usize) {
        let tolerance = self.document.tolerance();
        let mut old = std::mem::take(&mut self.shown);
        let mut fresh = Vec::new();
        let mut bodies = Vec::new();
        for node in self.document.nodes() {
            if node.is_suppressed() {
                continue;
            }
            let fingerprint = || node_fingerprint(node, tolerance).unwrap_or_default();
            let Some(schema) = features.schema(&node.kind) else {
                // A plug-in kind that is not loaded keeps its cached shapes.
                if let Some(s) = old.remove(&node.id)
                    && s.entry.fingerprint == fingerprint()
                {
                    self.shown.insert(node.id, s);
                }
                continue;
            };
            let error = match &node.state {
                NodeState::Error(e) => Some(e.clone()),
                _ => None,
            };
            if schema.produces != Produces::Solid && error.is_none() {
                continue;
            }
            let output = self.document.output(node.id);
            if let Some(s) = old.remove(&node.id)
                && output.is_some()
                && same(s.source.as_ref(), output)
            {
                self.shown.insert(node.id, s);
                continue;
            }
            let solids = output
                .filter(|_| schema.produces == Produces::Solid)
                .and_then(|o| o.downcast_ref::<FeatureOutput>())
                .map(FeatureOutput::solids)
                .unwrap_or_default();
            fresh.push((node.id, bodies.len(), solids.len()));
            bodies.extend_from_slice(solids);
            let entry = NodeDisplay {
                fingerprint: fingerprint(),
                keys: Vec::new(),
                error,
            };
            self.shown.insert(
                node.id,
                Shown {
                    entry,
                    source: output.cloned(),
                },
            );
        }
        let mut keys = self.cache.ensure(&bodies).into_iter();
        for (id, _, count) in fresh {
            for key in keys.by_ref().take(count) {
                let Some(shown) = self.shown.get_mut(&id) else {
                    continue;
                };
                match key {
                    Ok(key) => shown.entry.keys.push(key),
                    Err(e) => {
                        let name = self.document.node(id).map_or("", |n| n.name.as_str());
                        shown.entry.error = Some(format!("{name}: {e}"));
                    }
                }
            }
        }
        let mut used: BTreeSet<_> = self
            .shown
            .values()
            .flat_map(|s| s.entry.keys.iter().copied())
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
