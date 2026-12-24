//! Changes to the active document. Each is one undoable transaction followed
//! by an incremental rebuild.

use mf_diag::msg;
use std::collections::HashSet;

use mf_doc::product::{INSTANCE_KIND, PLACEMENT};
use mf_doc::{DocError, Document, NodeId, Transaction, Value};
use mf_feat::{FeatureRegistry, SKETCH, ValueType};
use mf_math::{DMat4, Tol, Transform};
use serde_json::{Value as Json, json};

use crate::document::Mode;
use crate::error::{SessionError, failed};
use crate::insert::needs_model;
use crate::instance::Patch;
use crate::refs;
use crate::session::{Report, Session, selection_test};

const MAX_NAME: usize = 256;

/// The sketch a new value of a parameter makes a feature consume.
pub(crate) fn consumed_by(doc: &Document, name: &str, value: &Value) -> Option<NodeId> {
    match value {
        Value::Ref(id) if name == "profile" || name == "position" => doc
            .node(*id)
            .is_some_and(|n| n.kind == SKETCH)
            .then_some(*id),
        _ => None,
    }
}

pub(crate) fn check_name(name: &str) -> Result<(), SessionError> {
    if name.trim().is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(failed(msg!("session.name.unusable", limit = MAX_NAME)));
    }
    Ok(())
}

/// Placements must be rigid so that shapes keep their size and handedness.
pub(crate) fn check_rigid(doc: &Document, value: &Value) -> Result<(), SessionError> {
    let Value::Transform(m) = value else {
        return Ok(());
    };
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let rigid =
        Transform::from_mat4(DMat4::from_cols_array(m), &tol).is_ok_and(|t| t.is_rigid(&tol));
    if rigid {
        Ok(())
    } else {
        Err(failed(msg!("session.placement_rigid")))
    }
}

pub(crate) fn get(doc: &Document, id: NodeId) -> Result<&mf_doc::Node, SessionError> {
    Ok(doc.get(id)?)
}

/// Most users of a node that a refusal names.
const NAMED_USERS: usize = 5;

/// Adds the names of the nodes to errors that only know ids.
fn explain(doc: &Document, e: DocError) -> SessionError {
    let name = |id: NodeId| {
        doc.node(id)
            .map_or_else(|| id.to_string(), |n| n.name.clone())
    };
    match e {
        DocError::HasDependents { node, dependents } => failed(msg!(
            "session.used_by",
            name = name(node),
            users = dependents
                .iter()
                .take(NAMED_USERS)
                .map(|&d| format!("'{}'", name(d)))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        DocError::Cycle { from, to } => {
            failed(msg!("session.cycle", from = name(from), to = name(to)))
        }
        other => other.into(),
    }
}

impl Session {
    /// One transaction, rebuild and display refresh. `patch` says how the
    /// scene can be brought up to date without computing all of it again.
    pub(crate) fn apply<T>(
        &mut self,
        label: &str,
        patch: Patch,
        geometry: bool,
        f: impl FnOnce(&mut Transaction<'_>, &FeatureRegistry) -> mf_doc::Result<T>,
    ) -> Result<T, SessionError> {
        let id = self.active_id()?;
        let spare = self.options.spare_shapes;
        let history = self.options.delta_history;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        if geometry {
            open.ensure_design(&self.features, spare);
        }
        let features = &self.features;
        let before = open.document.revision();
        let result = open.document.transact(label, |tx| f(tx, features));
        let value = result.map_err(|e| explain(&open.document, e))?;
        if open.document.revision() == before {
            return Ok(value);
        }
        if open.mode == Mode::Design {
            open.document.rebuild(&self.features.evaluators());
            open.follow_references(&self.features, true);
            open.refresh_shapes(&self.features, spare);
        }
        open.prune_selection();
        let patched = match patch {
            Patch::Rebuild => false,
            Patch::Moved(node) => {
                // A placement changes nothing about which occurrences exist.
                if let Some(expansion) = &mut open.expansion
                    && expansion.0 == before
                {
                    expansion.0 = open.document.revision();
                }
                open.scene.patch_instance(&open.document, node, history)
            }
            Patch::Appended => open.append_instance(&self.features, &self.options),
        };
        if !patched {
            open.scene.invalidate();
        }
        Ok(value)
    }

    /// Changes one parameter.
    ///
    /// # Errors
    /// Unknown node or parameter, or a value the schema rejects.
    pub fn set_parameter(
        &mut self,
        node: NodeId,
        name: &str,
        value: &Json,
    ) -> Result<Report, SessionError> {
        let kind = get(&self.open_ref()?.document, node)?.kind.clone();
        let spec = self
            .features
            .schema(&kind)
            .and_then(|s| s.param(name))
            .cloned()
            .ok_or_else(|| failed(msg!("session.no_parameter", kind = &kind, name = name)))?;
        if needs_model(&spec) {
            self.ensure_design_mode()?;
        }
        let doc = &self.open_ref()?.document;
        let value = spec
            .parse_json(&refs::complete(
                doc,
                refs::container(doc, node),
                &spec,
                value,
            )?)
            .map_err(|e| failed(msg!("session.parameter", name = name, cause = e)))?;
        crate::knowledge::check_not_driven(doc, node, name)?;
        let instance = kind == INSTANCE_KIND && name == PLACEMENT;
        if spec.ty == ValueType::Transform {
            check_rigid(doc, &value)?;
        }
        let patch = if instance {
            Patch::Moved(node)
        } else {
            Patch::Rebuild
        };
        // An instance placement does not touch geometry, so a lightweight
        // product stays lightweight.
        let consumed = consumed_by(doc, name, &value);
        self.apply("set parameter", patch, !instance, |tx, _| {
            tx.set_param(node, name, value)?;
            consumed.map_or(Ok(()), |s| tx.set_visible(s, false))
        })?;
        Ok(self.report())
    }

    /// Renames a node; renaming the root renames the document.
    ///
    /// # Errors
    /// Unknown node or unusable name.
    pub fn rename(&mut self, node: NodeId, name: &str) -> Result<Report, SessionError> {
        check_name(name)?;
        self.apply("rename", Patch::Rebuild, false, |tx, _| {
            tx.rename(node, name)?;
            if node == tx.document().root() {
                tx.set_document_name(name)?;
            }
            Ok(())
        })?;
        Ok(self.report())
    }

    /// Switches a feature off or on.
    ///
    /// # Errors
    /// The root or an unknown node.
    pub fn suppress(&mut self, node: NodeId, suppressed: bool) -> Result<Report, SessionError> {
        get(&self.open_ref()?.document, node)?;
        self.apply("suppress", Patch::Rebuild, true, |tx, _| {
            tx.set_suppressed(node, suppressed)
        })?;
        Ok(self.report())
    }

    /// Shows or hides a node. Does not need geometry.
    ///
    /// # Errors
    /// Unknown node.
    pub fn set_visible(&mut self, node: NodeId, visible: bool) -> Result<Report, SessionError> {
        let instance = get(&self.open_ref()?.document, node)?.kind == INSTANCE_KIND;
        let patch = if instance {
            Patch::Moved(node)
        } else {
            Patch::Rebuild
        };
        self.apply("visibility", patch, false, |tx, _| {
            tx.set_visible(node, visible)
        })?;
        Ok(self.report())
    }

    /// Reads referenced files again.
    ///
    /// # Errors
    /// No document.
    pub fn refresh_links(&mut self) -> Result<Report, SessionError> {
        let open = self.open_mut()?;
        open.externals.clear();
        open.scene.invalidate();
        self.update_scene()?;
        Ok(self.report())
    }

    fn history(&mut self, redo: bool) -> Result<Report, SessionError> {
        let id = self.active_id()?;
        let spare = self.options.spare_shapes;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        let available = if redo {
            !open.document.redo_stack_names().is_empty()
        } else {
            !open.document.undo_stack_names().is_empty()
        };
        let mut step = None;
        if available {
            open.ensure_design(&self.features, spare);
            step = if redo {
                open.document.redo()
            } else {
                open.document.undo()
            };
            open.document.rebuild(&self.features.evaluators());
            open.follow_references(&self.features, false);
            open.refresh_shapes(&self.features, spare);
            open.prune_selection();
            open.scene.invalidate();
        }
        Ok(Report {
            data: json!({ "step": step }),
            ..self.report()
        })
    }

    /// Undoes the latest step; `data.step` is its name, or null.
    ///
    /// # Errors
    /// No document.
    pub fn undo(&mut self) -> Result<Report, SessionError> {
        self.history(false)
    }

    /// Redoes the latest undone step.
    ///
    /// # Errors
    /// No document.
    pub fn redo(&mut self) -> Result<Report, SessionError> {
        self.history(true)
    }

    /// Replaces or extends the selection (not an undoable change).
    ///
    /// # Errors
    /// Unknown node.
    pub fn select(&mut self, nodes: &[NodeId], add: bool) -> Result<Report, SessionError> {
        let history = self.options.delta_history;
        let open = self.open_mut()?;
        for &n in nodes {
            open.document.get(n)?;
        }
        if !add {
            open.selection.clear();
        }
        let mut have: HashSet<NodeId> = open.selection.iter().copied().collect();
        open.selection
            .extend(nodes.iter().copied().filter(|&n| have.insert(n)));
        {
            let selected = selection_test(&open.document, &open.selection);
            open.scene.reselect(&selected, history);
        }
        Ok(self.report())
    }
}
