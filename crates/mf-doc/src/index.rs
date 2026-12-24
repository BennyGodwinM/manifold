//! Records kept beside the node table so that the cost of a command does not
//! grow with the document: names in use, nodes in error, nodes holding
//! sub-shape references and nodes touched since the reader last asked.

use std::collections::{BTreeSet, HashMap};

use crate::node::{Node, NodeId, NodeState};

#[derive(Debug, Clone, Default)]
pub(crate) struct Records {
    /// How many nodes have each name.
    names: HashMap<String, u32>,
    /// For `base.n` names: every number below this one is in use.
    floors: HashMap<String, u64>,
    pub errored: BTreeSet<NodeId>,
    pub sub_shapes: BTreeSet<NodeId>,
    pub touched: BTreeSet<NodeId>,
}

/// `base.n` as its parts.
fn numbered(name: &str) -> Option<(&str, u64)> {
    let (base, n) = name.rsplit_once('.')?;
    let number: u64 = n.parse().ok()?;
    // Only the form `unique_name` writes.
    (number > 0 && !n.starts_with(['0', '+'])).then_some((base, number))
}

fn holds_sub_shapes(node: &Node) -> bool {
    node.params.iter().any(|(_, p)| p.value.names_sub_shapes())
}

impl Records {
    pub fn add_name(&mut self, name: &str) {
        *self.names.entry(name.to_owned()).or_insert(0) += 1;
        if let Some((base, n)) = numbered(name) {
            let mut floor = self.floor(base);
            if n == floor {
                floor += 1;
                while self.names.contains_key(&format!("{base}.{floor}")) {
                    floor += 1;
                }
                self.floors.insert(base.to_owned(), floor);
            }
        }
    }

    pub fn remove_name(&mut self, name: &str) {
        let Some(count) = self.names.get_mut(name) else {
            return;
        };
        *count -= 1;
        if *count > 0 {
            return;
        }
        self.names.remove(name);
        if let Some((base, n)) = numbered(name)
            && n < self.floor(base)
        {
            self.floors.insert(base.to_owned(), n);
        }
    }

    fn floor(&self, base: &str) -> u64 {
        self.floors.get(base).copied().unwrap_or(1)
    }

    /// `base.n` with the smallest unused `n`.
    pub fn unique_name(&self, base: &str) -> String {
        format!("{base}.{}", self.floor(base))
    }

    pub fn add(&mut self, node: &Node) {
        self.add_name(&node.name);
        self.state(node.id, &node.state);
        self.references(node);
    }

    pub fn remove(&mut self, node: &Node) {
        self.remove_name(&node.name);
        self.errored.remove(&node.id);
        self.sub_shapes.remove(&node.id);
        self.touched.insert(node.id);
    }

    pub fn state(&mut self, id: NodeId, state: &NodeState) {
        if matches!(state, NodeState::Error(_)) {
            self.errored.insert(id);
        } else {
            self.errored.remove(&id);
        }
        self.touched.insert(id);
    }

    pub fn references(&mut self, node: &Node) {
        if holds_sub_shapes(node) {
            self.sub_shapes.insert(node.id);
        } else {
            self.sub_shapes.remove(&node.id);
        }
    }
}
