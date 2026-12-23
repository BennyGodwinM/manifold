//! Dependency index: inputs of each node and the reverse direction.

use crate::node::{Node, NodeId};
use smallvec::SmallVec;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};

/// Inputs of one node.
#[derive(Debug, Clone, Default)]
pub(crate) struct Deps {
    /// Unique ids: order predecessor first, then references in parameter order.
    pub list: SmallVec<[NodeId; 2]>,
    /// Preceding order-dependent sibling.
    pub previous: Option<NodeId>,
}

impl Deps {
    /// Collects the inputs of a node.
    pub fn of(node: &Node, previous: Option<NodeId>) -> Self {
        let mut list: SmallVec<[NodeId; 2]> = previous.into_iter().collect();
        let mut seen: HashSet<NodeId> = list.iter().copied().collect();
        for (_, param) in node.params.iter() {
            for &id in param.value.refs() {
                if seen.insert(id) {
                    list.push(id);
                }
            }
        }
        Self { list, previous }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Graph {
    deps: HashMap<NodeId, Deps>,
    rev: HashMap<NodeId, BTreeSet<NodeId>>,
}

impl Graph {
    pub fn deps(&self, id: NodeId) -> Option<&Deps> {
        self.deps.get(&id)
    }

    pub fn inputs(&self, id: NodeId) -> &[NodeId] {
        self.deps.get(&id).map_or(&[], |d| &d.list)
    }

    pub fn dependents(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.rev.get(&id).into_iter().flatten().copied()
    }

    pub fn has_dependents(&self, id: NodeId) -> bool {
        self.rev.contains_key(&id)
    }

    /// Replaces the inputs of `id`, returning the inputs that are new.
    pub fn link(&mut self, id: NodeId, deps: Deps) -> Vec<NodeId> {
        let old = self.unlink(id);
        let old: HashSet<NodeId> = old.list.into_iter().collect();
        let mut added = Vec::new();
        for &input in &deps.list {
            self.rev.entry(input).or_default().insert(id);
            if !old.contains(&input) {
                added.push(input);
            }
        }
        self.deps.insert(id, deps);
        added
    }

    /// Forgets the inputs of `id`. Nodes depending on `id` are unaffected.
    pub fn unlink(&mut self, id: NodeId) -> Deps {
        let old = self.deps.remove(&id).unwrap_or_default();
        for input in &old.list {
            if let Some(set) = self.rev.get_mut(input) {
                set.remove(&id);
                if set.is_empty() {
                    self.rev.remove(input);
                }
            }
        }
        old
    }

    /// First of `targets` that depends, directly or indirectly, on `from`
    /// (or is `from` itself).
    pub fn reaches(&self, from: NodeId, targets: &[NodeId]) -> Option<NodeId> {
        if targets.contains(&from) {
            return Some(from);
        }
        if !self.has_dependents(from) {
            return None;
        }
        let targets: HashSet<NodeId> = targets.iter().copied().collect();
        let mut seen = HashSet::new();
        let mut stack = vec![from];
        while let Some(x) = stack.pop() {
            for d in self.dependents(x) {
                if targets.contains(&d) {
                    return Some(d);
                }
                if seen.insert(d) {
                    stack.push(d);
                }
            }
        }
        None
    }

    /// Orders `subset` so that inputs come before dependents, ties by id.
    /// Nodes on a cycle are left out.
    pub fn order(&self, subset: impl Iterator<Item = NodeId> + Clone) -> Vec<NodeId> {
        let members: HashSet<NodeId> = subset.clone().collect();
        let mut waiting: HashMap<NodeId, usize> = HashMap::with_capacity(members.len());
        let mut ready = BinaryHeap::new();
        for id in subset {
            let n = self
                .inputs(id)
                .iter()
                .filter(|i| members.contains(i))
                .count();
            if n == 0 {
                ready.push(Reverse(id));
            } else {
                waiting.insert(id, n);
            }
        }
        let mut out = Vec::with_capacity(members.len());
        while let Some(Reverse(id)) = ready.pop() {
            out.push(id);
            for d in self.dependents(id) {
                if let Some(n) = waiting.get_mut(&d) {
                    *n -= 1;
                    if *n == 0 {
                        waiting.remove(&d);
                        ready.push(Reverse(d));
                    }
                }
            }
        }
        out
    }

    /// Builds the whole index from a node table.
    pub fn build(nodes: &BTreeMap<NodeId, Node>, ordered: &BTreeSet<String>) -> Self {
        let mut graph = Graph::default();
        for node in nodes.values() {
            if node.parent.is_none() {
                graph.link(node.id, Deps::of(node, None));
            }
            let mut previous = None;
            for child in node.children.iter().filter_map(|c| nodes.get(c)) {
                let is_ordered = ordered.contains(&child.kind);
                graph.link(child.id, Deps::of(child, previous.filter(|_| is_ordered)));
                if is_ordered && !child.is_suppressed() {
                    previous = Some(child.id);
                }
            }
        }
        graph
    }
}
