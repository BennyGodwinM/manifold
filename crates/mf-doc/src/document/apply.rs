//! Primitive, invertible edits and how they are applied.

use super::*;

/// A primitive, invertible edit. Applying one yields its inverse.
#[derive(Debug, Clone)]
// Almost every change is a parameter; boxing it would only add allocations.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Change {
    /// Insert a childless node below `node.parent`.
    Insert {
        node: Box<Node>,
        index: usize,
    },
    /// Delete a childless node.
    Delete {
        id: NodeId,
    },
    /// Move to a new parent and/or position.
    Move {
        id: NodeId,
        parent: NodeId,
        index: usize,
    },
    Rename {
        id: NodeId,
        name: String,
    },
    /// Set (`Some`) or remove (`None`) a parameter.
    SetParam {
        id: NodeId,
        name: String,
        param: Option<crate::value::Param>,
        index: usize,
    },
    SetVisible {
        id: NodeId,
        visible: bool,
    },
    SetSuppressed {
        id: NodeId,
        suppressed: bool,
    },
    DocName(String),
    DocUnits(Units),
    DocTolerance(Tolerance),
    /// Inverse of a change that had no effect.
    Nothing,
}

/// New dependency edges created by a change: `(node, new inputs)`.
pub(crate) type NewEdges = Vec<(NodeId, Vec<NodeId>)>;

/// Cache values to put back when a transaction is rolled back.
#[derive(Clone)]
pub(crate) struct CacheEntry {
    pub(super) id: NodeId,
    pub(super) state: NodeState,
    pub(super) output: Option<Output>,
}

impl Document {
    /// Applies a change that has already been validated and returns its
    /// inverse. `edges` receives the dependencies it created.
    pub(crate) fn apply(&mut self, change: Change, edges: &mut NewEdges) -> Change {
        match &change {
            Change::Insert { node, .. } => {
                let formula = node.params.iter().any(|(_, p)| p.expr.is_some());
                self.formulas.touch(Touch::Tree(node.id), formula);
            }
            Change::Delete { id } | Change::Move { id, .. } | Change::Rename { id, .. } => {
                self.formulas.touch(Touch::Tree(*id), false);
            }
            Change::SetParam {
                id, name, param, ..
            } => {
                let formula = param.as_ref().is_some_and(|p| p.expr.is_some());
                self.formulas
                    .touch(Touch::Param(*id, name.clone()), formula);
            }
            _ => {}
        }
        match change {
            Change::Insert { node, index } => self.apply_insert(*node, index, edges),
            Change::Delete { id } => self.apply_delete(id, edges),
            Change::Move { id, parent, index } => self.apply_move(id, parent, index, edges),
            Change::Rename { id, name } => match self.nodes.get_mut(&id) {
                Some(n) => {
                    self.records.add_name(&name);
                    let old = std::mem::replace(&mut n.name, name);
                    self.records.remove_name(&old);
                    self.records.touched.insert(id);
                    Change::Rename { id, name: old }
                }
                None => Change::Nothing,
            },
            Change::SetVisible { id, visible } => match self.nodes.get_mut(&id) {
                Some(n) => {
                    self.records.touched.insert(id);
                    Change::SetVisible {
                        id,
                        visible: std::mem::replace(&mut n.visible, visible),
                    }
                }
                None => Change::Nothing,
            },
            Change::SetParam {
                id,
                name,
                param,
                index,
            } => self.apply_param(id, name, param, index, edges),
            Change::SetSuppressed { id, suppressed } => {
                self.apply_suppressed(id, suppressed, edges)
            }
            Change::DocName(name) => Change::DocName(std::mem::replace(&mut self.name, name)),
            Change::DocUnits(u) => Change::DocUnits(std::mem::replace(&mut self.units, u)),
            Change::DocTolerance(t) => {
                let old = std::mem::replace(&mut self.tolerance, t);
                // Results depend on the tolerance they were built with.
                self.dirty_all();
                Change::DocTolerance(old)
            }
            Change::Nothing => Change::Nothing,
        }
    }

    fn apply_insert(&mut self, mut node: Node, index: usize, edges: &mut NewEdges) -> Change {
        let id = node.id;
        let Some(parent_id) = node.parent else {
            return Change::Nothing;
        };
        let Some(parent) = self.nodes.get_mut(&parent_id) else {
            return Change::Nothing;
        };
        let index = index.min(parent.children.len());
        parent.children.insert(index, id);
        let suppressed = node.is_suppressed();
        if !suppressed {
            node.state = NodeState::Dirty;
            self.dirty.insert(id);
        }
        let ordered = self.ordered.contains(&node.kind);
        self.records.add(&node);
        self.records.touched.insert(parent_id);
        self.nodes.insert(id, node);
        let previous = self.predecessor(parent_id, index, id);
        self.relink(id, previous, edges);
        if ordered && !suppressed {
            self.refresh_followers(parent_id, index + 1, edges);
        }
        self.relink_sequence(parent_id, edges);
        self.mark_dirty(id);
        Change::Delete { id }
    }

    fn apply_delete(&mut self, id: NodeId, edges: &mut NewEdges) -> Change {
        let Some(parent_id) = self.nodes.get(&id).and_then(|n| n.parent) else {
            return Change::Nothing;
        };
        let index = self.child_index(parent_id, id);
        let ordered = self.is_ordered(id);
        self.log_cache(id);
        if let Some(parent) = self.nodes.get_mut(&parent_id) {
            parent.children.remove(index);
        }
        self.graph.unlink(id);
        self.dirty.remove(&id);
        self.outputs.remove(&id);
        let Some(node) = self.nodes.remove(&id) else {
            return Change::Nothing;
        };
        self.records.remove(&node);
        self.records.touched.insert(parent_id);
        if ordered {
            self.refresh_followers(parent_id, index, edges);
        }
        self.relink_sequence(parent_id, edges);
        // Nodes that still name the deleted one have to say so.
        let users: Vec<NodeId> = self.graph.dependents(id).collect();
        for user in users {
            if self.graph.inputs(user).contains(&id) {
                self.mark_dirty(user);
            }
        }
        Change::Insert {
            node: Box::new(node),
            index,
        }
    }

    fn apply_move(
        &mut self,
        id: NodeId,
        parent: NodeId,
        index: usize,
        edges: &mut NewEdges,
    ) -> Change {
        let Some(old_parent) = self.nodes.get(&id).and_then(|n| n.parent) else {
            return Change::Nothing;
        };
        let old_index = self.child_index(old_parent, id);
        if let Some(p) = self.nodes.get_mut(&old_parent) {
            p.children.remove(old_index);
        }
        let mut new_index = 0;
        if let Some(p) = self.nodes.get_mut(&parent) {
            new_index = index.min(p.children.len());
            p.children.insert(new_index, id);
        }
        if let Some(n) = self.nodes.get_mut(&id) {
            n.parent = Some(parent);
        }
        self.records.touched.extend([id, old_parent, parent]);
        let mut changed = old_parent != parent;
        let previous = self.predecessor(parent, new_index, id);
        changed |= self.relink(id, previous, edges);
        if self.is_ordered(id) {
            // Where the old followers start now that the node is elsewhere.
            let shifted = old_parent == parent && new_index <= old_index;
            self.refresh_followers(old_parent, old_index + usize::from(shifted), edges);
            self.refresh_followers(parent, new_index + 1, edges);
        }
        self.relink_sequence(old_parent, edges);
        self.relink_sequence(parent, edges);
        if changed {
            self.mark_dirty(id);
        }
        Change::Move {
            id,
            parent: old_parent,
            index: old_index,
        }
    }

    fn apply_param(
        &mut self,
        id: NodeId,
        name: String,
        param: Option<crate::value::Param>,
        index: usize,
        edges: &mut NewEdges,
    ) -> Change {
        let Some(node) = self.nodes.get_mut(&id) else {
            return Change::Nothing;
        };
        let new_refers = param.as_ref().is_some_and(|p| !p.value.refs().is_empty());
        let (old, old_index) = match param {
            Some(p) => match node.params.index_of(&name) {
                Some(i) => (node.params.insert(name.clone(), p), i),
                None => {
                    node.params.insert_at(index, name.clone(), p);
                    (None, index)
                }
            },
            None => match node.params.remove(&name) {
                Some((i, p)) => (Some(p), i),
                None => return Change::Nothing,
            },
        };
        self.records.touched.insert(id);
        if new_refers || old.as_ref().is_some_and(|p| !p.value.refs().is_empty()) {
            self.records.references(node);
        }
        // Inputs only move with references; finding them again reads every
        // parameter of the node, which a large parameter set cannot afford.
        if new_refers || old.as_ref().is_some_and(|p| !p.value.refs().is_empty()) {
            let previous = self.graph.deps(id).and_then(|d| d.previous);
            self.relink(id, previous, edges);
            // Which solid the references of its siblings and of itself are
            // looked up in can move with them.
            if let Some(parent) = self.nodes.get(&id).and_then(|n| n.parent) {
                self.relink_sequence(parent, edges);
            }
        }
        if name == IN_WORK {
            self.relink_sequence(id, edges);
        }
        self.mark_dirty(id);
        Change::SetParam {
            id,
            name,
            param: old,
            index: old_index,
        }
    }

    fn apply_suppressed(&mut self, id: NodeId, suppressed: bool, edges: &mut NewEdges) -> Change {
        let Some(node) = self.nodes.get(&id) else {
            return Change::Nothing;
        };
        if node.is_suppressed() == suppressed {
            return Change::Nothing;
        }
        let parent = node.parent;
        if suppressed {
            self.set_state(id, NodeState::Suppressed);
            self.outputs.remove(&id);
            let next: Vec<NodeId> = self.graph.dependents(id).collect();
            for d in next {
                self.mark_dirty(d);
            }
        } else {
            self.set_state(id, NodeState::Dirty);
        }
        if let Some(parent) = parent {
            if self.is_ordered(id) {
                let index = self.child_index(parent, id);
                self.refresh_followers(parent, index + 1, edges);
            }
            self.relink_sequence(parent, edges);
        }
        if !suppressed {
            self.mark_dirty(id);
            let next: Vec<NodeId> = self.graph.dependents(id).collect();
            for d in next {
                self.mark_dirty(d);
            }
        }
        Change::SetSuppressed {
            id,
            suppressed: !suppressed,
        }
    }
}
