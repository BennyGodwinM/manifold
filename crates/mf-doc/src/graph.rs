//! Dependency index: inputs of each node and the reverse direction.

use crate::node::{Node, NodeId};
use crate::sequence::Rules;
use smallvec::SmallVec;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet};

/// Inputs of one node.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Deps {
    /// Unique ids: order predecessor first, then the result feature, then
    /// references in parameter order.
    pub list: SmallVec<[NodeId; 2]>,
    /// Preceding order-dependent sibling.
    pub previous: Option<NodeId>,
    /// Result feature of a sequence container.
    pub result: Option<NodeId>,
    /// Nodes named only by sub-shape references into the node's own body:
    /// not inputs; their sub-shapes are looked up in `previous`.
    pub soft: SmallVec<[NodeId; 1]>,
}

impl Deps {
    /// Collects the inputs of a node; the parameter `skip` is not an input,
    /// and neither is a sub-shape's node for which `is_soft` holds.
    pub fn of(
        node: &Node,
        previous: Option<NodeId>,
        result: Option<NodeId>,
        skip: Option<&str>,
        is_soft: impl Fn(NodeId) -> bool,
    ) -> Self {
        let mut list: SmallVec<[NodeId; 2]> = previous.into_iter().chain(result).collect();
        let mut seen: HashSet<NodeId> = list.iter().copied().collect();
        let mut soft: SmallVec<[NodeId; 1]> = SmallVec::new();
        let mut hard = HashSet::new();
        for (_, param) in node.params.iter().filter(|p| Some(p.0) != skip) {
            let named = param.value.names_sub_shapes();
            for &id in param.value.refs() {
                if named && is_soft(id) {
                    if !soft.contains(&id) {
                        soft.push(id);
                    }
                    continue;
                }
                hard.insert(id);
                if seen.insert(id) {
                    list.push(id);
                }
            }
        }
        soft.retain(|id| !hard.contains(id));
        Self {
            list,
            previous,
            result,
            soft,
        }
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
    pub(crate) fn build(rules: Rules<'_>) -> Self {
        let mut graph = Graph::default();
        for node in rules.nodes.values() {
            if node.parent.is_none() {
                graph.link(node.id, rules.deps(node, None));
            }
            for (index, child) in node.children.iter().enumerate() {
                if let Some(child) = rules.nodes.get(child) {
                    let previous = rules.previous(node.id, index, &child.kind);
                    graph.link(child.id, rules.deps(child, previous));
                }
            }
        }
        graph
    }
}
