//! The session: open documents and what a UI reads from them.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use mf_cmd::Args;
use mf_diag::msg;
use mf_diag::msg::NumberFormat;
use mf_doc::{Document, NodeId};
use mf_feat::{FeatureRegistry, ShapeCache, lod_fingerprint};
use serde::Serialize;
use serde_json::Value as Json;

use crate::commands::command_table;
use crate::document::{DocId, Mode, OpenDocument};
use crate::error::{SessionError, failed};
use crate::model::{Item, Loader};
use crate::options::SessionOptions;
use crate::scene::{SceneDelta, SceneSnapshot, SceneState};
use crate::tree::{self, TreeNode};

/// A node in error after a command.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodeError {
    /// Node id.
    pub node: NodeId,
    /// Node name.
    pub name: String,
    /// Why, in words.
    pub message: String,
    /// The stable code of the message, for scripts.
    pub code: String,
}

/// What a command did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Report {
    /// The document acted on.
    pub document: Option<DocId>,
    /// The node created by the command.
    pub node: Option<NodeId>,
    /// Nodes in error in that document.
    pub errors: Vec<NodeError>,
    /// Nodes with a warning, such as a re-attached reference.
    pub warnings: Vec<NodeError>,
    /// Command-specific results.
    pub data: Json,
}

/// The open documents of one application instance.
#[derive(Default)]
pub struct Session {
    pub(crate) options: SessionOptions,
    pub(crate) features: FeatureRegistry,
    pub(crate) documents: BTreeMap<DocId, OpenDocument>,
    pub(crate) active: Option<DocId>,
    pub(crate) next_document: u64,
}

impl Session {
    /// A session with these options and the built-in feature kinds.
    pub fn new(options: SessionOptions) -> Self {
        let session = Self {
            options,
            ..Self::default()
        };
        session
            .features
            .set_reference_margin(session.options.reference_margin);
        session
            .features
            .set_boolean_options(session.options.boolean);
        session
            .features
            .set_max_pattern_instances(session.options.max_pattern_instances);
        session
            .features
            .set_modelling_range(session.options.modelling_range);

        session
    }

    /// The options.
    pub fn options(&self) -> &SessionOptions {
        &self.options
    }

    /// The options, to follow settings changed while running. They apply to
    /// documents opened or created afterwards.
    pub fn options_mut(&mut self) -> &mut SessionOptions {
        &mut self.options
    }

    /// The feature kinds and their schemas.
    pub fn features(&self) -> &FeatureRegistry {
        &self.features
    }

    /// For plug-ins to add kinds.
    pub fn features_mut(&mut self) -> &mut FeatureRegistry {
        &mut self.features
    }

    /// Open documents in the order they were opened.
    pub fn documents(&self) -> impl Iterator<Item = &OpenDocument> {
        self.documents.values()
    }

    /// The active document.
    pub fn active(&self) -> Option<&OpenDocument> {
        self.active.and_then(|id| self.documents.get(&id))
    }

    pub(crate) fn active_id(&self) -> Result<DocId, SessionError> {
        self.active.ok_or(SessionError::NoDocument)
    }

    pub(crate) fn open_mut(&mut self) -> Result<&mut OpenDocument, SessionError> {
        let id = self.active_id()?;
        self.documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))
    }

    pub(crate) fn open_ref(&self) -> Result<&OpenDocument, SessionError> {
        self.active().ok_or(SessionError::NoDocument)
    }

    /// Runs the command with this id.
    ///
    /// # Errors
    /// Unknown id, bad arguments or the operation failed; nothing changed.
    pub fn execute(&mut self, id: &str, args: &Args) -> Result<Report, SessionError> {
        let command = command_table()
            .into_iter()
            .find(|c| c.meta.id == id)
            .ok_or_else(|| SessionError::UnknownCommand(id.to_owned()))?;
        (command.run)(self, args)
    }

    /// The units and decimals messages about the active document are written in.
    pub fn number_format(&self) -> NumberFormat {
        self.active().map_or_else(NumberFormat::default, |open| {
            open.document().units().number_format()
        })
    }

    /// [`Session::execute`] with the arguments as a JSON object.
    ///
    /// # Errors
    /// As [`Session::execute`], or `args` is not an object.
    pub fn execute_json(&mut self, id: &str, args: &Json) -> Result<Report, SessionError> {
        let args: Args = match args {
            Json::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            Json::Null => Args::new(),
            _ => return Err(failed(msg!("session.not_json_object"))),
        };
        self.execute(id, &args)
    }

    /// Adds a document and makes it active.
    pub(crate) fn adopt(&mut self, mut document: Document, mode: Mode) -> DocId {
        self.next_document += 1;
        let id = DocId(self.next_document);
        document.set_undo_depth(self.options.undo_depth);
        document.set_cache_budget(self.options.result_cache_mb.saturating_mul(1 << 20));
        let mut cache = ShapeCache::new(self.options.lods.clone());
        cache.set_sketch_dash(self.options.sketch_dash);
        let open = OpenDocument {
            id,
            lod_fingerprint: lod_fingerprint(cache.lods()).unwrap_or_default(),
            saved_revision: Some(document.revision()),
            document,
            path: None,
            selection: Vec::new(),
            mode,
            cache,
            extra: Vec::new(),
            shown: BTreeMap::new(),
            externals: BTreeMap::new(),
            scene: SceneState::default(),
            journaled_revision: None,
            last_autosave: None,
            journal: None,
            owner: None,
            pending_recovery: false,
            preview: None,
            warnings: BTreeMap::new(),
            followings: Default::default(),
            faces: Default::default(),
            spare_mesh_bytes: self.options.result_cache_mb.saturating_mul(1 << 20),
            shown_errors: Default::default(),
            expansion: None,
        };
        self.documents.insert(id, open);
        self.active = Some(id);
        id
    }

    /// Makes an open document the active one.
    ///
    /// # Errors
    /// [`SessionError::UnknownDocument`].
    pub fn activate(&mut self, id: DocId) -> Result<(), SessionError> {
        if !self.documents.contains_key(&id) {
            return Err(SessionError::UnknownDocument(id));
        }
        self.active = Some(id);
        Ok(())
    }

    /// Builds the geometry of the active document if it was opened
    /// lightweight.
    ///
    /// # Errors
    /// No document.
    pub fn ensure_design_mode(&mut self) -> Result<(), SessionError> {
        let (id, spare) = (self.active_id()?, self.options.spare_shapes);
        if let Some(open) = self.documents.get_mut(&id) {
            open.ensure_design(&self.features, spare);
        }
        Ok(())
    }

    /// Recomputes the scene of the active document if it is out of date.
    pub(crate) fn update_scene(&mut self) -> Result<(), SessionError> {
        let id = self.active_id()?;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        if open.scene.is_valid() {
            return Ok(());
        }
        let folder = open.path.as_ref().and_then(|p| p.parent().map(Into::into));
        let folder: Option<std::path::PathBuf> = folder;
        let shown = &open.shown;
        let keys = |node| {
            shown
                .get(&node)
                .map(|s| s.entry.keys.clone())
                .unwrap_or_default()
        };
        let mut loader = Loader {
            features: &self.features,
            options: &self.options,
            cache: &mut open.cache,
            externals: &mut open.externals,
            need_bodies: false,
            units: false,
            stack: open.path.clone().into_iter().collect(),
        };
        let flat = loader.flatten(
            &open.document,
            &keys,
            folder.as_deref(),
            &mut open.scene.numbering(),
        );
        open.expansion = Some((open.document.revision(), flat.steps));
        let selected = selection_test(&open.document, &open.selection);
        open.scene.replace(
            flat,
            &open.cache,
            &selected,
            self.options.default_color,
            self.options.delta_history,
        );
        Ok(())
    }

    /// Everything to draw for the active document.
    ///
    /// # Errors
    /// No document.
    pub fn scene(&mut self) -> Result<SceneSnapshot, SessionError> {
        self.update_scene()?;
        Ok(self.open_ref()?.scene.snapshot())
    }

    /// What changed since a revision returned by [`Session::scene`] or an
    /// earlier delta of the same document.
    ///
    /// # Errors
    /// No document.
    pub fn scene_delta(&mut self, since_revision: u64) -> Result<SceneDelta, SessionError> {
        self.update_scene()?;
        Ok(self.open_ref()?.scene.delta(since_revision))
    }

    /// The node picked in the last scene of the active document.
    pub fn node_for_pick(&self, pick_id: u32) -> Option<NodeId> {
        self.active()?.scene.node_for_pick(pick_id)
    }

    /// The specification tree of the active document.
    ///
    /// # Errors
    /// No document.
    pub fn tree(&mut self) -> Result<TreeNode, SessionError> {
        self.update_scene()?;
        let open = self.open_ref()?;
        tree::build(
            open,
            &self.features,
            open.document.root(),
            0,
            Default::default(),
        )
        .ok_or_else(|| failed(msg!("session.no_root")))
    }

    /// A report for the active document listing nodes in error.
    pub(crate) fn report(&self) -> Report {
        let Some(open) = self.active() else {
            return Report::default();
        };
        let mut errors = crate::knowledge::formula_errors(open);
        // Only the nodes that can have something to say.
        let ids: BTreeSet<NodeId> = open
            .document
            .errored_nodes()
            .chain(open.shown_errors.iter().copied())
            .chain(open.scene.errors.keys().copied())
            .collect();
        errors.extend(ids.iter().filter_map(|&id| {
            let n = open.document.node(id)?;
            let message = open
                .build_error(n.id)
                .map(str::to_owned)
                .or_else(|| open.scene_error(n.id))?;
            Some(NodeError {
                node: n.id,
                name: n.name.clone(),
                code: open.error_code(n.id, &message),
                message,
            })
        }));
        let warnings = open
            .warnings
            .iter()
            .filter_map(|(&node, message)| {
                Some(NodeError {
                    node,
                    name: open.document.node(node)?.name.clone(),
                    code: message.code().to_owned(),
                    message: open.words(message),
                })
            })
            .collect();
        Report {
            document: Some(open.id),
            errors,
            warnings,
            ..Report::default()
        }
    }
}

/// Whether an item is, or is inside, a selected node.
pub(crate) fn selection_test<'a>(
    doc: &'a Document,
    selection: &[NodeId],
) -> impl Fn(&Item) -> bool + 'a {
    let selection: HashSet<NodeId> = selection.iter().copied().collect();
    move |item| {
        if selection.is_empty() {
            return false;
        }
        item.chain
            .iter()
            .chain(std::iter::once(&item.feature))
            .any(|&from| {
                let mut at = Some(from);
                while let Some(id) = at {
                    // The root contains everything and selects nothing.
                    if id != doc.root() && selection.contains(&id) {
                        return true;
                    }
                    at = doc.node(id).and_then(|n| n.parent);
                }
                false
            })
    }
}
