//! Feature sequences: containers whose children form an ordered list, each
//! feature building on the one before it.
//!
//! A *sequence container* kind (a part body) is declared with the kinds that
//! are its features. Then, for the children of such a container:
//!
//! * a feature depends on the nearest preceding, unsuppressed feature;
//! * the container depends on its *result feature*: the last unsuppressed
//!   feature at or before the child named by its [`IN_WORK`] parameter (the
//!   last of all when there is no such parameter).
//!
//! [`IN_WORK`] names a position, not an input: it creates no dependency, so a
//! suppressed in-work child does not block the container. A value that is not
//! a child of the container gives no result feature; the evaluator reports it.

use crate::document::{Document, NewEdges};
use crate::error::{DocError, Result};
use crate::graph::Deps;
use crate::history::Transaction;
use crate::node::{Node, NodeId};
use crate::value::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Parameter of a sequence container naming its in-work child (a `Ref`).
pub const IN_WORK: &str = "in_work";

/// Which kinds are features of which container kind.
pub(crate) type Sequences = BTreeMap<String, BTreeSet<String>>;

/// The rules that decide the order dependencies of a node.
#[derive(Clone, Copy)]
pub(crate) struct Rules<'a> {
    pub nodes: &'a BTreeMap<NodeId, Node>,
    pub ordered: &'a BTreeSet<String>,
    pub sequences: &'a Sequences,
}

impl Rules<'_> {
    /// Kinds that chain with `kind` below `parent`, if it is chained at all.
    fn chain(&self, parent: &Node, kind: &str) -> Option<&BTreeSet<String>> {
        self.sequences
            .get(&parent.kind)
            .filter(|features| features.contains(kind))
            .or_else(|| self.ordered.contains(kind).then_some(self.ordered))
    }

    /// Order predecessor of a node of `kind` at `index` below `parent`.
    pub fn previous(&self, parent: NodeId, index: usize, kind: &str) -> Option<NodeId> {
        let parent = self.nodes.get(&parent)?;
        let chain = self.chain(parent, kind)?;
        parent.children[..index.min(parent.children.len())]
            .iter()
            .rev()
            .filter_map(|c| self.nodes.get(c))
            .find(|n| !n.is_suppressed() && chain.contains(&n.kind))
            .map(|n| n.id)
    }

    /// The result feature of a sequence container.
    pub fn result(&self, node: &Node) -> Option<NodeId> {
        let features = self.sequences.get(&node.kind)?;
        let end = match node.params.value(IN_WORK) {
            None => node.children.len(),
            Some(Value::Ref(id)) => node.children.iter().position(|c| c == id)? + 1,
            Some(_) => return None,
        };
        node.children[..end]
            .iter()
            .rev()
            .filter_map(|c| self.nodes.get(c))
            .find(|n| !n.is_suppressed() && features.contains(&n.kind))
            .map(|n| n.id)
    }

    /// All inputs of a node whose order predecessor is `previous`.
    pub fn deps(&self, node: &Node, previous: Option<NodeId>) -> Deps {
        let skip = self.sequences.contains_key(&node.kind).then_some(IN_WORK);
        Deps::of(node, previous, self.result(node), skip)
    }
}

impl Document {
    pub(crate) fn rules(&self) -> Rules<'_> {
        Rules {
            nodes: &self.nodes,
            ordered: &self.ordered,
            sequences: &self.sequences,
        }
    }

    /// Whether the node is a sequence container.
    pub fn is_sequence(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| self.sequences.contains_key(&n.kind))
    }

    /// Declared sequence containers with their feature kinds.
    pub fn sequence_kinds(&self) -> impl Iterator<Item = (&str, &BTreeSet<String>)> {
        self.sequences.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// The result feature of a sequence container: the last unsuppressed
    /// feature at or before its in-work child.
    pub fn result_feature(&self, id: NodeId) -> Option<NodeId> {
        self.rules().result(self.nodes.get(&id)?)
    }

    /// Declares `container` as a sequence container whose features are the
    /// children of the kinds `features` (added to any declared before).
    ///
    /// This is a setup step, not an undoable edit; if it changes a dependency
    /// the undo and redo stacks are cleared.
    ///
    /// # Errors
    /// [`DocError::Cycle`] if existing references contradict the order; the
    /// document is then unchanged.
    pub fn mark_sequence<'a>(
        &mut self,
        container: &str,
        features: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        let mut sequences = self.sequences.clone();
        sequences
            .entry(container.to_owned())
            .or_default()
            .extend(features.into_iter().map(str::to_owned));
        if sequences == self.sequences {
            return Ok(());
        }
        self.adopt_order(self.ordered.clone(), sequences)
    }

    /// Recomputes the inputs of one node; dirties it if they changed.
    fn refresh_node(&mut self, id: NodeId, previous: Option<NodeId>, edges: &mut NewEdges) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        let deps = self.rules().deps(node, previous);
        if self.graph.deps(id) == Some(&deps) {
            return;
        }
        let added = self.graph.link(id, deps);
        if !added.is_empty() {
            edges.push((id, added));
        }
        self.mark_dirty(id);
    }

    /// Recomputes the inputs of a container's children and of itself after
    /// its list or in-work child changed.
    pub(crate) fn relink_sequence(&mut self, container: NodeId, edges: &mut NewEdges) {
        let Some(node) = self.nodes.get(&container) else {
            return;
        };
        if !self.sequences.contains_key(&node.kind) {
            return;
        }
        for (index, child) in node.children.clone().into_iter().enumerate() {
            let Some(kind) = self.nodes.get(&child).map(|n| n.kind.as_str()) else {
                continue;
            };
            let previous = self.rules().previous(container, index, kind);
            self.refresh_node(child, previous, edges);
        }
        let previous = self.graph.deps(container).and_then(|d| d.previous);
        self.refresh_node(container, previous, edges);
    }
}

impl Transaction<'_> {
    /// Before the nodes in `gone` leave their containers: a container whose
    /// in-work child is one of them moves it to the nearest child before it
    /// that stays, else the nearest after it, else clears it.
    pub(crate) fn retarget_in_work(&mut self, gone: &HashSet<NodeId>) -> Result<()> {
        let doc = self.document();
        let mut changes: Vec<(NodeId, Option<NodeId>)> = Vec::new();
        for &id in gone {
            let Some(parent) = doc.node(id).and_then(|n| n.parent) else {
                continue;
            };
            if gone.contains(&parent) || !doc.is_sequence(parent) {
                continue;
            }
            let container = doc.get(parent)?;
            if container.params.value(IN_WORK) != Some(&Value::Ref(id)) {
                continue;
            }
            let children = &container.children;
            let Some(at) = children.iter().position(|&c| c == id) else {
                continue;
            };
            let stays = |c: &&NodeId| !gone.contains(c);
            let next = children[..at]
                .iter()
                .rev()
                .find(stays)
                .or_else(|| children[at + 1..].iter().find(stays));
            changes.push((parent, next.copied()));
        }
        changes.sort_unstable();
        for (container, next) in changes {
            match next {
                Some(id) => self.set_param(container, IN_WORK, Value::Ref(id))?,
                None => self.remove_param(container, IN_WORK)?,
            }
        }
        Ok(())
    }
}

/// Reports a dependency cycle found while adopting new order rules.
pub(crate) fn cycle_error(
    graph: &crate::graph::Graph,
    nodes: &BTreeMap<NodeId, Node>,
    order: Vec<NodeId>,
    root: NodeId,
) -> DocError {
    let placed: HashSet<NodeId> = order.into_iter().collect();
    let from = nodes.keys().copied().find(|id| !placed.contains(id));
    let from = from.unwrap_or(root);
    let to = graph.inputs(from).iter().find(|i| !placed.contains(i));
    DocError::Cycle {
        from,
        to: to.copied().unwrap_or(from),
    }
}
