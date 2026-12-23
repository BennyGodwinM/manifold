//! What the specification tree shows. Integration implements [`TreeModel`]
//! over the document; [`DemoTree`] stands in until then.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    pub id: u64,
    pub label: String,
    /// Icon name.
    pub icon: &'static str,
    pub children: Vec<u64>,
    pub visible: bool,
    pub error: bool,
}

pub trait TreeModel {
    fn roots(&self) -> Vec<u64>;
    fn node(&self, id: u64) -> Option<&TreeNode>;
    fn is_selected(&self, id: u64) -> bool;
    fn selection(&self) -> Vec<u64>;
    /// Select a node, replacing the selection unless `additive` (which toggles).
    fn select(&mut self, id: u64, additive: bool);
    fn clear_selection(&mut self);
    fn is_expanded(&self, id: u64) -> bool;
    fn set_expanded(&mut self, id: u64, expanded: bool);
    /// Returns false if the node does not exist or the name is blank.
    fn rename(&mut self, id: u64, label: &str) -> bool;
    fn set_visible(&mut self, id: u64, visible: bool);
}

/// A part with its reference planes and a body holding a few features.
#[derive(Debug, Default)]
pub struct DemoTree {
    nodes: HashMap<u64, TreeNode>,
    roots: Vec<u64>,
    selected: Vec<u64>,
    expanded: HashSet<u64>,
}

impl DemoTree {
    pub fn new() -> Self {
        let mut tree = Self::default();
        let rows: [(u64, &str, &str, &[u64]); 11] = [
            (1, "Part1", "part", &[2, 3, 4, 5]),
            (2, "xy plane", "plane", &[]),
            (3, "yz plane", "plane", &[]),
            (4, "zx plane", "plane", &[]),
            (5, "PartBody", "body", &[6, 7, 9, 10, 11]),
            (6, "Sketch.1", "sketch", &[]),
            (7, "Pad.1", "pad", &[8]),
            (8, "Sketch.2", "sketch", &[]),
            (9, "Pocket.1", "pocket", &[]),
            (10, "Hole.1", "hole", &[]),
            (11, "EdgeFillet.1", "fillet", &[]),
        ];
        for (id, label, icon, children) in rows {
            let node = TreeNode {
                id,
                label: label.to_owned(),
                icon,
                children: children.to_vec(),
                visible: id != 6,
                error: id == 11,
            };
            tree.nodes.insert(id, node);
        }
        tree.roots = vec![1];
        tree.expanded = HashSet::from([1, 5, 7]);
        tree
    }
}

impl TreeModel for DemoTree {
    fn roots(&self) -> Vec<u64> {
        self.roots.clone()
    }

    fn node(&self, id: u64) -> Option<&TreeNode> {
        self.nodes.get(&id)
    }

    fn is_selected(&self, id: u64) -> bool {
        self.selected.contains(&id)
    }

    fn selection(&self) -> Vec<u64> {
        self.selected.clone()
    }

    fn select(&mut self, id: u64, additive: bool) {
        if !self.nodes.contains_key(&id) {
            return;
        }
        if !additive {
            self.selected = vec![id];
        } else if let Some(at) = self.selected.iter().position(|&s| s == id) {
            self.selected.remove(at);
        } else {
            self.selected.push(id);
        }
    }

    fn clear_selection(&mut self) {
        self.selected.clear();
    }

    fn is_expanded(&self, id: u64) -> bool {
        self.expanded.contains(&id)
    }

    fn set_expanded(&mut self, id: u64, expanded: bool) {
        if expanded {
            self.expanded.insert(id);
        } else {
            self.expanded.remove(&id);
        }
    }

    fn rename(&mut self, id: u64, label: &str) -> bool {
        let label = label.trim();
        match self.nodes.get_mut(&id) {
            Some(node) if !label.is_empty() => {
                node.label = label.to_owned();
                true
            }
            _ => false,
        }
    }

    fn set_visible(&mut self, id: u64, visible: bool) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.visible = visible;
        }
    }
}
