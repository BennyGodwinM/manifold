//! Accepting a preview that took several transactions as one undo step: a
//! panel that inserts a feature and then gives it formulas, for instance.

use mf_doc::{Node, NodeId, NodeSpec};

use crate::error::{SessionError, failed};
use crate::instance::Patch;
use crate::session::Session;

impl Session {
    /// Like [`Session::commit_preview`], but whatever was added to nodes,
    /// changed in their parameters or hidden since the preview began becomes a
    /// single undo step named `label`. Removed or moved nodes are not kept.
    ///
    /// # Errors
    /// No document or no preview, or the changes cannot be applied again.
    pub fn commit_preview_as_one_step(&mut self, label: &str) -> Result<(), SessionError> {
        let open = self.open_ref()?;
        let Some(before) = &open.preview else {
            return Err(failed(mf_diag::msg!("session.no_preview")));
        };
        let mut added: Vec<Node> = Vec::new();
        let mut changed: Vec<Node> = Vec::new();
        for node in open.document.nodes() {
            match before.node(node.id) {
                None => added.push(node.clone()),
                Some(old) if old.params != node.params || old.visible != node.visible => {
                    changed.push(node.clone());
                }
                Some(_) => {}
            }
        }
        added.sort_by_key(|n| n.id.0);
        // The place of each new node among its parent's children.
        let places: Vec<Option<usize>> = added
            .iter()
            .map(|n| {
                let parent = open.document.node(n.parent?)?;
                parent.children.iter().position(|&c| c == n.id)
            })
            .collect();
        let removed: Vec<(NodeId, Vec<String>)> = changed
            .iter()
            .map(|n| {
                let gone = before.node(n.id).map_or_else(Vec::new, |old| {
                    let names = old.params.iter().map(|(name, _)| name.to_string());
                    names.filter(|name| n.params.get(name).is_none()).collect()
                });
                (n.id, gone)
            })
            .collect();
        self.reset_preview()?;
        self.apply(label, Patch::Rebuild, true, |tx, _| {
            for (node, place) in added.iter().zip(places) {
                let Some(parent) = node.parent else { continue };
                let mut spec = NodeSpec::new(node.kind.clone(), node.name.clone());
                spec.params = node.params.clone();
                spec.visible = node.visible;
                let id = tx.add(parent, spec)?;
                if let Some(place) = place {
                    tx.reorder(id, place)?;
                }
                debug_assert_eq!(id, node.id);
            }
            for node in &changed {
                for (name, param) in node.params.iter() {
                    tx.set_param(node.id, name.to_string(), param.clone())?;
                }
                tx.set_visible(node.id, node.visible)?;
            }
            for (node, names) in &removed {
                for name in names {
                    tx.remove_param(*node, name)?;
                }
            }
            Ok(())
        })?;
        self.open_mut()?.preview = None;
        Ok(())
    }
}
