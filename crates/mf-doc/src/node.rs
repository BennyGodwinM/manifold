//! Nodes of the specification tree.

use crate::value::{Param, Value};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

/// Stable node identifier, never reused within a document.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct NodeId(pub u64);

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Parameters by name, kept in insertion order.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ParamMap {
    entries: Vec<(String, Param)>,
    /// Positions by name, made when a large map is first searched and dropped
    /// when entries shift.
    #[serde(skip)]
    index: OnceLock<HashMap<String, usize>>,
}

/// Below this size searching the list is as quick as hashing.
const INDEXED_FROM: usize = 32;

impl PartialEq for ParamMap {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl ParamMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of parameters.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no parameters.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The parameter of this name.
    pub fn get(&self, name: &str) -> Option<&Param> {
        self.index_of(name).map(|i| &self.entries[i].1)
    }

    /// The value of the parameter of this name.
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.get(name).map(|p| &p.value)
    }

    /// Position of a parameter in insertion order.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        if self.entries.len() < INDEXED_FROM {
            return self.entries.iter().position(|(n, _)| n == name);
        }
        let index = self.index.get_or_init(|| {
            let mut index = HashMap::with_capacity(self.entries.len());
            for (i, (n, _)) in self.entries.iter().enumerate() {
                index.entry(n.clone()).or_insert(i);
            }
            index
        });
        index.get(name).copied()
    }

    /// Adds a name known to be new at the end.
    fn push(&mut self, name: String, param: Param) {
        if let Some(index) = self.index.get_mut() {
            index.insert(name.clone(), self.entries.len());
        }
        self.entries.push((name, param));
    }

    /// Parameters in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Param)> {
        self.entries.iter().map(|(n, p)| (n.as_str(), p))
    }

    /// Replaces a parameter in place, or appends it. Returns the old one.
    pub fn insert(&mut self, name: impl Into<String>, param: Param) -> Option<Param> {
        let name = name.into();
        match self.index_of(&name) {
            Some(i) => Some(std::mem::replace(&mut self.entries[i].1, param)),
            None => {
                self.push(name, param);
                None
            }
        }
    }

    /// Inserts a new parameter at a position (clamped to the length).
    pub(crate) fn insert_at(&mut self, index: usize, name: String, param: Param) {
        if index >= self.entries.len() {
            self.push(name, param);
        } else {
            self.index.take();
            self.entries.insert(index, (name, param));
        }
    }

    /// Removes a parameter, returning its position and value.
    pub fn remove(&mut self, name: &str) -> Option<(usize, Param)> {
        let i = self.index_of(name)?;
        if i + 1 == self.entries.len() {
            if let Some(index) = self.index.get_mut() {
                index.remove(name);
            }
        } else {
            self.index.take();
        }
        Some((i, self.entries.remove(i).1))
    }
}

/// Rebuild state of a node. Only `Suppressed` is user intent; the other
/// states are derived by the rebuild engine.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NodeState {
    /// The cached result matches the inputs.
    UpToDate,
    /// Must be evaluated at the next rebuild.
    #[default]
    Dirty,
    /// Evaluation failed, or an input failed.
    Error(String),
    /// Switched off by the user; not evaluated.
    Suppressed,
}

/// One entry of the specification tree.
///
/// Equality compares what the user designed: the derived states
/// `UpToDate`, `Dirty` and `Error` are considered equal to each other.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Stable identifier.
    pub id: NodeId,
    /// Feature kind key, e.g. `"pad"`.
    pub kind: String,
    /// Name shown in the tree.
    pub name: String,
    /// Parameters.
    #[serde(default)]
    pub params: ParamMap,
    /// Containing node; `None` only for the root.
    #[serde(default)]
    pub parent: Option<NodeId>,
    /// Contained nodes in tree order.
    #[serde(default)]
    pub children: Vec<NodeId>,
    /// Rebuild state.
    #[serde(default)]
    pub state: NodeState,
    /// Whether the node is shown.
    #[serde(default = "default_visible")]
    pub visible: bool,
}

fn default_visible() -> bool {
    true
}

impl Node {
    /// Whether the user switched this node off.
    pub fn is_suppressed(&self) -> bool {
        self.state == NodeState::Suppressed
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.kind == other.kind
            && self.name == other.name
            && self.params == other.params
            && self.parent == other.parent
            && self.children == other.children
            && self.visible == other.visible
            && self.is_suppressed() == other.is_suppressed()
    }
}

/// Description of a node to be added.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeSpec {
    /// Feature kind key.
    pub kind: String,
    /// Tree name.
    pub name: String,
    /// Initial parameters.
    pub params: ParamMap,
    /// Position among the parent's children; `None` appends.
    pub index: Option<usize>,
    /// Initial visibility.
    pub visible: bool,
}

impl NodeSpec {
    /// A visible node without parameters, appended to its parent.
    pub fn new(kind: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            params: ParamMap::new(),
            index: None,
            visible: true,
        }
    }

    /// Adds a parameter.
    #[must_use]
    pub fn with_param(mut self, name: impl Into<String>, param: impl Into<Param>) -> Self {
        self.params.insert(name, param.into());
        self
    }

    /// Sets the position among the parent's children.
    #[must_use]
    pub fn at(mut self, index: usize) -> Self {
        self.index = Some(index);
        self
    }
}
