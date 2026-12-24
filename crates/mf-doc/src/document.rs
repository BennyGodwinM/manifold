//! The document: tree, dependency index, caches and history.

pub(crate) use apply::{CacheEntry, Change, NewEdges};
mod apply;
mod order;
mod records;

use crate::error::{DocError, Result};
use crate::formula::Touch;
use crate::graph::Graph;
use crate::history::History;
use crate::index::Records;
use crate::memo::EvalCache;
use crate::node::{Node, NodeId, NodeState, ParamMap};
use crate::rebuild::Output;
use crate::rebuild::{Evaluation, KeyParts};
use crate::said::Said;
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

/// The tolerance of a new document, the same as `mf_math::Tol::default()`. It
/// is stored with each document, which is where another value belongs.
const NEW_DOCUMENT: Tolerance = Tolerance {
    linear: 1e-5,
    angular: 1e-11,
};

impl Default for Tolerance {
    fn default() -> Self {
        NEW_DOCUMENT
    }
}

impl Tolerance {
    pub(crate) fn validate(&self) -> Result<()> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if ok(self.linear) && ok(self.angular) {
            Ok(())
        } else {
            Err(DocError::InvalidValue(mf_diag::msg!("doc.value.tolerance")))
        }
    }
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
    pub(crate) records: Records,
    pub(crate) memo: EvalCache,
    /// What each current result was computed from.
    pub(crate) keys: HashMap<NodeId, KeyParts>,
    pub(crate) evaluations: Vec<Evaluation>,
    pub(crate) said: Said,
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
        let mut records = Records::default();
        for node in nodes.values_mut() {
            if !node.is_suppressed() {
                node.state = NodeState::Dirty;
                dirty.insert(node.id);
            }
            records.add(node);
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
            records,
            memo: EvalCache::default(),
            keys: HashMap::new(),
            evaluations: Vec::new(),
            said: Said::default(),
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
        self.memo.clear();
        self.mark_dirty(id);
        Ok(())
    }

    /// Forces every node to be evaluated again, e.g. after loading a plug-in.
    pub fn invalidate_all(&mut self) {
        self.memo.clear();
        self.dirty_all();
    }

    /// Marks every node dirty; cached results may still answer.
    pub(crate) fn dirty_all(&mut self) {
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
}
