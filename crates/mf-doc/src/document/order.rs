//! Cache log, dirty marking and order dependencies.

use super::*;

impl Document {
    pub(super) fn log_cache(&mut self, id: NodeId) {
        if let Some(log) = &mut self.cache_log
            && let Some(node) = self.nodes.get(&id)
        {
            log.push(CacheEntry {
                id,
                state: node.state.clone(),
                output: self.outputs.get(&id).cloned(),
            });
        }
    }

    pub(crate) fn set_state(&mut self, id: NodeId, state: NodeState) {
        self.log_cache(id);
        if let Some(node) = self.nodes.get_mut(&id) {
            if state == NodeState::Dirty {
                self.dirty.insert(id);
            } else {
                self.dirty.remove(&id);
            }
            self.records.state(id, &state);
            node.state = state;
        }
    }

    /// Restores states and results logged since `mark`.
    pub(crate) fn restore_cache(&mut self, mark: usize) {
        let Some(mut log) = self.cache_log.take() else {
            return;
        };
        while log.len() > mark {
            let Some(entry) = log.pop() else { break };
            if self.nodes.contains_key(&entry.id) {
                self.set_state(entry.id, entry.state);
                match entry.output {
                    Some(o) => self.outputs.insert(entry.id, o),
                    None => self.outputs.remove(&entry.id),
                };
            }
        }
        self.cache_log = Some(log);
    }

    /// Marks a node and everything downstream of it dirty. Traversal stops
    /// at nodes that are already dirty (their dependents are too) and at
    /// suppressed nodes (their dependents cannot see upstream changes).
    pub(crate) fn mark_dirty(&mut self, id: NodeId) {
        if self.nodes.get(&id).is_some_and(|n| !n.is_suppressed()) {
            self.set_state(id, NodeState::Dirty);
        }
        let mut stack = vec![id];
        while let Some(x) = stack.pop() {
            let next: Vec<NodeId> = self.graph.dependents(x).collect();
            for d in next {
                let stale = self
                    .nodes
                    .get(&d)
                    .is_some_and(|n| matches!(n.state, NodeState::UpToDate | NodeState::Error(_)));
                if stale {
                    self.set_state(d, NodeState::Dirty);
                    stack.push(d);
                }
            }
        }
    }

    // ---- applying changes --------------------------------------------------

    pub(super) fn child_index(&self, parent: NodeId, id: NodeId) -> usize {
        self.nodes
            .get(&parent)
            .and_then(|p| p.children.iter().rposition(|&c| c == id))
            .unwrap_or(0)
    }

    pub(super) fn is_ordered(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| self.ordered.contains(&n.kind))
    }

    /// Order predecessor of the child `id` at `index`.
    pub(super) fn predecessor(&self, parent: NodeId, index: usize, id: NodeId) -> Option<NodeId> {
        let kind = &self.nodes.get(&id)?.kind;
        self.rules().previous(parent, index, kind)
    }

    /// Recomputes the inputs of one node and records new edges.
    pub(super) fn relink(
        &mut self,
        id: NodeId,
        previous: Option<NodeId>,
        edges: &mut NewEdges,
    ) -> bool {
        let Some(node) = self.nodes.get(&id) else {
            return false;
        };
        let deps = self.rules().deps(node, previous);
        let changed = self.graph.inputs(id) != deps.list.as_slice();
        let added = self.graph.link(id, deps);
        if !added.is_empty() {
            edges.push((id, added));
        }
        changed
    }

    /// Updates the order-dependent siblings from `start` on, up to and
    /// including the first unsuppressed one.
    pub(super) fn refresh_followers(&mut self, parent: NodeId, start: usize, edges: &mut NewEdges) {
        // A sequence container is relinked as a whole.
        if self.ordered.is_empty() || self.is_sequence(parent) {
            return;
        }
        let mut i = start;
        while let Some(&id) = self.nodes.get(&parent).and_then(|p| p.children.get(i)) {
            if self.is_ordered(id) {
                let previous = self.predecessor(parent, i, id);
                if self.graph.deps(id).and_then(|d| d.previous) != previous
                    && self.relink(id, previous, edges)
                {
                    self.mark_dirty(id);
                }
                if !self.nodes[&id].is_suppressed() {
                    break;
                }
            }
            i += 1;
        }
    }
}
