//! Live preview and the multi-value edits a panel needs.
//!
//! A preview is a snapshot of the document taken before the first tentative
//! change. Each new tentative value restores it and applies one transaction,
//! so cancelling leaves the document (and its undo and redo steps) exactly as
//! it was, and accepting leaves exactly one undo step.

use mf_doc::NodeId;
use serde_json::{Map, Value as Json};

use crate::document::Mode;
use crate::error::{SessionError, failed};
use crate::session::{Report, Session};

impl Session {
    /// Whether the active document has a preview under way.
    pub fn previewing(&self) -> bool {
        self.active().is_some_and(|d| d.preview.is_some())
    }

    /// Remembers the active document as it is. Does nothing during a preview.
    ///
    /// # Errors
    /// No document.
    pub fn begin_preview(&mut self) -> Result<(), SessionError> {
        self.ensure_design_mode()?;
        let open = self.open_mut()?;
        if open.preview.is_none() {
            open.preview = Some(Box::new(open.document.clone()));
        }
        Ok(())
    }

    /// Puts the remembered document back and keeps previewing.
    ///
    /// # Errors
    /// No document, or no preview under way.
    pub fn reset_preview(&mut self) -> Result<(), SessionError> {
        let spare = self.options.spare_shapes;
        let id = self.active_id()?;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        let Some(before) = &open.preview else {
            return Err(failed("there is no preview"));
        };
        if open.document.revision() == before.revision() {
            return Ok(());
        }
        open.document = before.as_ref().clone();
        // Revisions are reused after a restore, so a journal cannot be trusted
        // to hold what the number says.
        open.journaled_revision = None;
        if open.mode == Mode::Design {
            open.follow_references(&self.features, false);
            open.refresh_shapes(&self.features, spare);
        }
        open.prune_selection();
        open.scene.invalidate();
        Ok(())
    }

    /// Ends a preview, discarding its changes.
    ///
    /// # Errors
    /// No document.
    pub fn cancel_preview(&mut self) -> Result<(), SessionError> {
        if self.previewing() {
            self.reset_preview()?;
            self.open_mut()?.preview = None;
        }
        Ok(())
    }

    /// Ends a preview, keeping its changes.
    ///
    /// # Errors
    /// No document.
    pub fn commit_preview(&mut self) -> Result<(), SessionError> {
        self.open_mut()?.preview = None;
        Ok(())
    }

    /// Changes several parameters of a node as one undo step.
    ///
    /// # Errors
    /// Unknown node or parameter, or a value the schema rejects; nothing changed.
    pub fn set_parameters(
        &mut self,
        node: NodeId,
        params: &Map<String, Json>,
    ) -> Result<Report, SessionError> {
        self.ensure_design_mode()?;
        let doc = &self.open_ref()?.document;
        let kind = doc.get(node)?.kind.clone();
        let mut consumed = Vec::new();
        let mut values = Vec::with_capacity(params.len());
        for (name, json) in params {
            let spec = self
                .features
                .schema(&kind)
                .and_then(|s| s.param(name))
                .ok_or_else(|| failed(format!("{kind} has no parameter '{name}'")))?;
            let value = spec
                .parse_json(&crate::refs::complete(
                    doc,
                    crate::refs::container(doc, node),
                    spec,
                    json,
                )?)
                .map_err(|e| failed(format!("parameter '{name}': {e}")))?;
            // An unchanged value keeps its formula; a new one is refused.
            let param = doc.get(node)?.params.get(name);
            if param.is_some_and(|p| p.expr.is_some() && p.value == value) {
                continue;
            }
            crate::knowledge::check_not_driven(doc, node, name)?;
            crate::edit::check_rigid(doc, &value)?;
            consumed.extend(crate::edit::consumed_by(doc, name, &value));
            values.push((name.clone(), value));
        }
        self.apply("set parameter", None, true, |tx, _| {
            values
                .into_iter()
                .try_for_each(|(name, value)| tx.set_param(node, &name, value))?;
            consumed
                .into_iter()
                .try_for_each(|s| tx.set_visible(s, false))
        })?;
        Ok(self.report())
    }

    /// Removes several nodes, with everything below them, as one undo step.
    /// References among the removed nodes do not block.
    ///
    /// # Errors
    /// The root, an unknown node, or a node that a remaining node uses.
    pub fn delete_many(&mut self, nodes: &[NodeId]) -> Result<Report, SessionError> {
        let doc = &self.open_ref()?.document;
        for &node in nodes {
            doc.get(node)?;
        }
        self.apply("delete", None, true, |tx, _| tx.remove_many(nodes))?;
        Ok(self.report())
    }
}
