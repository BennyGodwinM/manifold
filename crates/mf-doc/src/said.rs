//! The messages behind the error texts of a document.
//!
//! A node's state and a failed formula keep their words as text, as files
//! always have. The message each text was made from is remembered beside it, so
//! that a report can give its stable code and the interface can write its
//! numbers afresh. Looking up by text stays right when a rollback puts an
//! earlier state back.

use std::collections::{BTreeMap, HashMap, HashSet};

use mf_diag::msg::Msg;

use crate::document::Document;
use crate::node::{NodeId, NodeState};

/// Most messages kept before those no longer shown are dropped.
const MOST: usize = 4096;

#[derive(Debug, Clone, Default)]
pub(crate) struct Said(HashMap<String, Msg>);

impl Document {
    /// The words of a message in the units of this document, remembered so that
    /// [`Document::message_of`] finds it again.
    pub(crate) fn say(&mut self, message: &Msg) -> String {
        let text = message.render(&self.units.number_format());
        if self.said.0.len() >= MOST {
            // Those still shown on a node are needed when the file is saved.
            let nodes = &self.nodes;
            let shown: HashSet<&String> = nodes
                .values()
                .filter_map(|n| match &n.state {
                    NodeState::Error(text) => Some(text),
                    _ => None,
                })
                .collect();
            self.said.0.retain(|text, _| shown.contains(text));
        }
        self.said.0.insert(text.clone(), message.clone());
        text
    }

    /// The messages of the nodes in error, as a file stores them.
    pub(crate) fn error_messages(&self) -> BTreeMap<NodeId, &Msg> {
        self.nodes
            .values()
            .filter_map(|n| match &n.state {
                NodeState::Error(text) => Some((n.id, self.said.0.get(text)?)),
                _ => None,
            })
            .collect()
    }

    /// Puts the stored errors of a file back on their nodes: in the words and
    /// units of this reader, or as the stored text if the string table lacks a
    /// key. The nodes stay to be evaluated.
    pub(crate) fn restore_errors(&mut self, errors: Vec<(NodeId, String, Msg)>) {
        for (id, stored, mut message) in errors {
            message.rename_nodes(&|id| self.node(NodeId(id)).map(|n| n.name.clone()));
            let text = if message.known() {
                message.render(&self.units.number_format())
            } else {
                stored
            };
            self.said.0.insert(text.clone(), message);
            // Not `set_state`: the node stays dirty.
            let state = NodeState::Error(text);
            self.records.state(id, &state);
            if let Some(node) = self.nodes.get_mut(&id) {
                node.state = state;
            }
        }
    }

    /// The message an error text of this document was made from.
    pub fn message_of(&self, text: &str) -> Option<&Msg> {
        self.said.0.get(text)
    }
}
