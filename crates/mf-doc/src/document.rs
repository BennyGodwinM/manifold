//! The document: tree, dependency index, caches and history.

use crate::error::{DocError, Result};
use crate::formula::Touch;
use crate::graph::Graph;
use crate::history::History;
use crate::node::{Node, NodeId, NodeState, ParamMap};
use crate::rebuild::Output;
use crate::sequence::{IN_WORK, Rules, Sequences, cycle_error};
use crate::units::Units;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

/// What a document describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocKind {
    /// A single part.
    Part,
    /// An assembly of instances.
    Product,
    /// A drawing.
    Drawing,
}

impl DocKind {
    /// Kind key of the root node of such a document.
    pub fn root_kind(self) -> &'static str {
        match self {
            Self::Part => "part",
            Self::Product => "product",
            Self::Drawing => "drawing",
        }
    }
}

/// Modelling tolerance stored with the document.
///
/// Defaults match `mf_math::Tol::default()`: 1e-5 mm and 1e-11 rad.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tolerance {
    /// Linear tolerance in millimetres.
    pub linear: f64,
    /// Angular tolerance in radians.
    pub angular: f64,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self {
            linear: 1e-5,
            angular: 1e-11,
        }
    }
}

impl Tolerance {
    pub(crate) fn validate(&self) -> Result<()> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if ok(self.linear) && ok(self.angular) {
            Ok(())
        } else {
            Err(DocError::InvalidValue(
                "tolerances must be finite and positive".into(),
            ))
        }
    }
}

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
    id: NodeId,
    state: NodeState,
    output: Option<Output>,
}

/// A part, product or drawing.
///
/// Reading is free; changing goes through [`Document::transact`]. Equality
/// compares the design (kind, name, settings and nodes), not caches,
/// history or the revision counter.
#[derive(Clone)]
pub struct Document {
    pub(crate) kind: DocKind,
    pub(crate) name: String,
    pub(crate) units: Units,
    pub(crate) tolerance: Tolerance,
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    pub(crate) root: NodeId,
    pub(crate) next_id: u64,
    /// Kinds whose features depend on the preceding sibling of such a kind.
    pub(crate) ordered: BTreeSet<String>,
    /// Sequence containers and their feature kinds; see [`crate::sequence`].
    pub(crate) sequences: Sequences,
    /// Schema upgrades applied to the stored data, oldest first.
    pub(crate) migration_log: Vec<String>,
    pub(crate) graph: Graph,
    pub(crate) dirty: BTreeSet<NodeId>,
    pub(crate) outputs: HashMap<NodeId, Output>,
    pub(crate) history: History,
    pub(crate) revision: u64,
    pub(crate) formulas: crate::formula::Formulas,
    /// Present while a transaction runs.
    pub(crate) cache_log: Option<Vec<CacheEntry>>,
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("nodes", &self.nodes)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.name == other.name
            && self.units == other.units
            && self.tolerance == other.tolerance
            && self.root == other.root
            && self.ordered == other.ordered
            && self.sequences == other.sequences
            && self.nodes == other.nodes
    }
}

impl Document {
    /// A new document containing only its root node.
    pub fn new(kind: DocKind, name: impl Into<String>) -> Self {
        let name = name.into();
        let root = NodeId(1);
        let node = Node {
            id: root,
            kind: kind.root_kind().to_owned(),
            name: name.clone(),
            params: ParamMap::new(),
            parent: None,
            children: Vec::new(),
            state: NodeState::Dirty,
            visible: true,
        };
        Self::from_parts(
            kind,
            name,
            Units::default(),
            Tolerance::default(),
            BTreeMap::from([(root, node)]),
            root,
            2,
            BTreeSet::new(),
            Sequences::new(),
        )
    }

    /// Assembles a document from already validated parts. Every node that is
    /// not suppressed starts dirty, because results are not stored.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_parts(
        kind: DocKind,
        name: String,
        units: Units,
        tolerance: Tolerance,
        mut nodes: BTreeMap<NodeId, Node>,
        root: NodeId,
        next_id: u64,
        ordered: BTreeSet<String>,
        sequences: Sequences,
    ) -> Self {
        let mut dirty = BTreeSet::new();
        for node in nodes.values_mut() {
            if !node.is_suppressed() {
                node.state = NodeState::Dirty;
                dirty.insert(node.id);
            }
        }
        let graph = Graph::build(Rules {
            nodes: &nodes,
            ordered: &ordered,
            sequences: &sequences,
        });
        Self {
            kind,
            name,
            units,
            tolerance,
            nodes,
            root,
            next_id,
            ordered,
            sequences,
            migration_log: Vec::new(),
            graph,
            dirty,
            outputs: HashMap::new(),
            history: History::default(),
            revision: 0,
            formulas: Default::default(),
            cache_log: None,
        }
    }

    /// What the document describes.
    pub fn kind(&self) -> DocKind {
        self.kind
    }

    /// Document name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Schema upgrades applied to the data this document was loaded from,
    /// oldest first; kept in the file.
    pub fn migration_log(&self) -> &[String] {
        &self.migration_log
    }

    /// Display unit settings.
    pub fn units(&self) -> Units {
        self.units
    }

    /// Modelling tolerance.
    pub fn tolerance(&self) -> Tolerance {
        self.tolerance
    }

    /// Id of the root node.
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The node with this id.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// The node with this id, or an error.
    ///
    /// # Errors
    /// [`DocError::UnknownNode`].
    pub fn get(&self, id: NodeId) -> Result<&Node> {
        self.nodes.get(&id).ok_or(DocError::UnknownNode(id))
    }

    /// All nodes in id order.
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.values()
    }

    /// Number of nodes including the root.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Always false: a document has at least its root.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Counter that increases with every committed change, undo and redo.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Nodes this node depends on.
    pub fn inputs_of(&self, id: NodeId) -> &[NodeId] {
        self.graph.inputs(id)
    }

    /// Nodes that directly depend on this node, in id order.
    pub fn dependents_of(&self, id: NodeId) -> Vec<NodeId> {
        // A node that only names sub-shapes of `id` in its own body finds
        // them again without it.
        self.graph
            .dependents(id)
            .filter(|&d| self.graph.deps(d).is_none_or(|x| !x.soft.contains(&id)))
            .collect()
    }

    /// All nodes ordered so that every input precedes its dependents.
    pub fn topological_order(&self) -> Vec<NodeId> {
        self.graph.order(self.nodes.keys().copied())
    }

    /// Nodes the next rebuild will visit, in id order.
    pub fn dirty_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.dirty.iter().copied()
    }

    /// Cached result of a node from the last rebuild.
    pub fn output(&self, id: NodeId) -> Option<&Output> {
        self.outputs.get(&id)
    }

    /// Cached result of a node, if it has type `T`.
    pub fn output_as<T: Any>(&self, id: NodeId) -> Option<&T> {
        self.outputs.get(&id).and_then(|o| o.downcast_ref())
    }

    /// Forces a node and its dependents to be evaluated again.
    ///
    /// # Errors
    /// [`DocError::UnknownNode`].
    pub fn invalidate(&mut self, id: NodeId) -> Result<()> {
        self.get(id)?;
        self.mark_dirty(id);
        Ok(())
    }

    /// Forces every node to be evaluated again, e.g. after loading a plug-in.
    pub fn invalidate_all(&mut self) {
        let ids: Vec<NodeId> = self.nodes.keys().copied().collect();
        for id in ids {
            if !self.nodes[&id].is_suppressed() {
                self.set_state(id, NodeState::Dirty);
            }
        }
    }

    /// Kinds marked as depending on feature order.
    pub fn order_dependent_kinds(&self) -> impl Iterator<Item = &str> {
        self.ordered.iter().map(String::as_str)
    }

    /// Marks a kind as order dependent: a node of such a kind depends on the
    /// nearest preceding, unsuppressed sibling of an order-dependent kind.
    ///
    /// This is a setup step, not an undoable edit; marking a new kind clears
    /// the undo and redo stacks.
    ///
    /// # Errors
    /// [`DocError::Cycle`] if existing references contradict the order; the
    /// document is then unchanged.
    pub fn mark_order_dependent(&mut self, kind: impl Into<String>) -> Result<()> {
        let mut ordered = self.ordered.clone();
        if !ordered.insert(kind.into()) {
            return Ok(());
        }
        self.adopt_order(ordered, self.sequences.clone())
    }

    /// Switches to new order rules, unless they contradict the references.
    pub(crate) fn adopt_order(
        &mut self,
        ordered: BTreeSet<String>,
        sequences: Sequences,
    ) -> Result<()> {
        let graph = Graph::build(Rules {
            nodes: &self.nodes,
            ordered: &ordered,
            sequences: &sequences,
        });
        let order = graph.order(self.nodes.keys().copied());
        if order.len() != self.nodes.len() {
            return Err(cycle_error(&graph, &self.nodes, order, self.root));
        }
        self.ordered = ordered;
        self.sequences = sequences;
        let old = std::mem::replace(&mut self.graph, graph);
        let changed: Vec<NodeId> = self
            .nodes
            .keys()
            .copied()
            .filter(|&id| old.inputs(id) != self.graph.inputs(id))
            .collect();
        if !changed.is_empty() {
            self.history.clear();
        }
        for id in changed {
            self.mark_dirty(id);
        }
        self.revision += 1;
        Ok(())
    }

    // ---- cache bookkeeping -------------------------------------------------

    fn log_cache(&mut self, id: NodeId) {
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

    fn child_index(&self, parent: NodeId, id: NodeId) -> usize {
        self.nodes
            .get(&parent)
            .and_then(|p| p.children.iter().rposition(|&c| c == id))
            .unwrap_or(0)
    }

    fn is_ordered(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| self.ordered.contains(&n.kind))
    }

    /// Order predecessor of the child `id` at `index`.
    fn predecessor(&self, parent: NodeId, index: usize, id: NodeId) -> Option<NodeId> {
        let kind = &self.nodes.get(&id)?.kind;
        self.rules().previous(parent, index, kind)
    }

    /// Recomputes the inputs of one node and records new edges.
    fn relink(&mut self, id: NodeId, previous: Option<NodeId>, edges: &mut NewEdges) -> bool {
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
    fn refresh_followers(&mut self, parent: NodeId, start: usize, edges: &mut NewEdges) {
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
                Some(n) => Change::Rename {
                    id,
                    name: std::mem::replace(&mut n.name, name),
                },
                None => Change::Nothing,
            },
            Change::SetVisible { id, visible } => match self.nodes.get_mut(&id) {
                Some(n) => Change::SetVisible {
                    id,
                    visible: std::mem::replace(&mut n.visible, visible),
                },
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
                self.invalidate_all();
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
        if ordered {
            self.refresh_followers(parent_id, index, edges);
        }
        self.relink_sequence(parent_id, edges);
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
