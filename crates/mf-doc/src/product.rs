//! Product structure: instance nodes and their world placements.
//!
//! An instance node has kind [`INSTANCE_KIND`] and the parameters
//! [`SOURCE`] (relative file path, empty when the source is embedded),
//! [`SOURCE_NODE`] (a `Ref` for embedded sources, an `Int` node id inside an
//! external file) and [`PLACEMENT`] (transform relative to the enclosing
//! instance).
//!
//! A shared sub-assembly is any node holding instances; keep it below a
//! [`DEFINITIONS_KIND`] node so it is not itself part of the product, and
//! point embedded instances at it.

use crate::document::Document;
use crate::error::{DocError, Result};
use crate::history::Transaction;
use crate::node::{Node, NodeId, NodeSpec};
use crate::value::{IDENTITY, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Kind key of containers for shared sub-assembly definitions.
pub const DEFINITIONS_KIND: &str = "definitions";
/// Default step budget of [`InstanceIter`].
pub const DEFAULT_EXPANSION_LIMIT: usize = 10_000_000;
/// Kind key of instance nodes.
pub const INSTANCE_KIND: &str = "instance";
/// Parameter holding the source file path.
pub const SOURCE: &str = "source";
/// Parameter holding the node instantiated from the source.
pub const SOURCE_NODE: &str = "source_node";
/// Parameter holding the placement.
pub const PLACEMENT: &str = "placement";

/// The node an instance shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceNode {
    /// A node of this document.
    Embedded(NodeId),
    /// A node id inside the external source file.
    External(u64),
}

/// Where an instance takes its geometry from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceSource<'a> {
    /// Relative path of the source file; empty when embedded.
    pub path: &'a str,
    /// Instantiated node, if set.
    pub node: Option<SourceNode>,
}

/// Product of two column-major transforms (`a` applied after `b`).
pub fn compose(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum();
        }
    }
    out
}

/// A translation transform.
pub fn translation(x: f64, y: f64, z: f64) -> [f64; 16] {
    let mut m = IDENTITY;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// Checks that a source path stays inside the folder of the document that
/// names it. The check is textual and the same on every platform; an empty
/// path means "embedded". Symbolic links are not followed or inspected.
///
/// # Errors
/// [`DocError::UnsafePath`] for absolute, drive or UNC paths, `..` that
/// leaves the folder, device names, and names Windows would silently alter.
pub fn validate_source_path(path: &str) -> Result<()> {
    let reject = |reason| {
        Err(DocError::UnsafePath {
            node: None,
            path: path.to_owned(),
            reason,
        })
    };
    if path.is_empty() {
        return Ok(());
    }
    if path.starts_with(['/', '\\']) || path.contains(':') {
        return reject("path must be relative");
    }
    if path.chars().any(char::is_control) {
        return reject("control character");
    }
    let mut depth = 0usize;
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return reject("leaves the document folder"),
            },
            _ if part.ends_with(['.', ' ']) => return reject("name ends in a dot or space"),
            _ if is_device_name(part) => return reject("reserved device name"),
            _ => depth += 1,
        }
    }
    if depth == 0 {
        return reject("names no file");
    }
    Ok(())
}

fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end();
    let stem = stem.to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()))
}

/// Joins a validated source path onto the folder of the referring document.
///
/// # Errors
/// As [`validate_source_path`].
pub fn resolve_source_path(folder: &Path, path: &str) -> Result<PathBuf> {
    validate_source_path(path)?;
    let mut out = folder.to_path_buf();
    let mut added = 0usize;
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if added > 0 => {
                out.pop();
                added -= 1;
            }
            _ => {
                out.push(part);
                added += 1;
            }
        }
    }
    Ok(out)
}

/// Applies [`validate_source_path`] to the source parameter of instances.
pub(crate) fn check_instance_path(
    kind: &str,
    name: &str,
    value: &Value,
    node: Option<NodeId>,
) -> Result<()> {
    match value {
        Value::Text(path) if kind == INSTANCE_KIND && name == SOURCE => validate_source_path(path)
            .map_err(|e| match e {
                DocError::UnsafePath { path, reason, .. } => {
                    DocError::UnsafePath { node, path, reason }
                }
                other => other,
            }),
        _ => Ok(()),
    }
}

/// One occurrence of an instance node in the product.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance<'a> {
    /// The instance node. A node inside a shared definition occurs once per
    /// use of the definition.
    pub node: &'a Node,
    /// Placement in the coordinates of the document root.
    pub world: [f64; 16],
    /// Number of enclosing instances.
    pub depth: usize,
    /// Position, in iteration order, of the enclosing occurrence. Following
    /// these links gives the unique path of an occurrence.
    pub parent: Option<usize>,
    /// False if the node or any ancestor is hidden.
    pub visible: bool,
    /// Geometry source.
    pub source: InstanceSource<'a>,
}

fn source_of(node: &Node) -> InstanceSource<'_> {
    let path = match node.params.value(SOURCE) {
        Some(Value::Text(t)) => t.as_str(),
        _ => "",
    };
    let target = match node.params.value(SOURCE_NODE) {
        Some(&Value::Ref(id)) => Some(SourceNode::Embedded(id)),
        Some(&Value::Int(i)) => u64::try_from(i).ok().map(SourceNode::External),
        _ => None,
    };
    InstanceSource { path, node: target }
}

/// The definition an instance node expands, if it is embedded.
fn embedded(node: &Node) -> Option<NodeId> {
    match source_of(node) {
        InstanceSource {
            path: "",
            node: Some(SourceNode::Embedded(id)),
        } if node.kind == INSTANCE_KIND => Some(id),
        _ => None,
    }
}

/// The edge of the product structure an edit may have added.
#[derive(Debug, Clone, Copy)]
pub(crate) enum StructuralEdit {
    /// A node was added, or what an instance shows changed.
    Instance(NodeId),
    /// A node has a new parent or position.
    Moved(NodeId),
}

impl Document {
    /// Whether the edge added by `edit` makes something contain itself,
    /// through the tree and embedded instances, whether or not anything
    /// instantiates it. Returns `(instance, definition)`. Suppressed nodes
    /// count, so that reactivating one can never create a loop.
    pub(crate) fn self_instantiation(&self, edit: StructuralEdit) -> Option<(NodeId, NodeId)> {
        // The new edge leads from `holder` to `held`; it closes a loop if
        // `held` already shows something that contains `holder`.
        let (instance, holder, held) = match edit {
            StructuralEdit::Instance(id) => (id, id, embedded(self.node(id)?)?),
            StructuralEdit::Moved(id) => {
                let node = self.node(id)?;
                if node.kind == DEFINITIONS_KIND {
                    return None;
                }
                (id, node.parent?, id)
            }
        };
        // Everything that contains `holder`. A definitions container is not
        // part of what its parent shows, so the walk up stops there.
        let mut containers = HashSet::new();
        let mut up = self.node(holder);
        while let Some(node) = up {
            containers.insert(node.id);
            if node.kind == DEFINITIONS_KIND {
                break;
            }
            up = node.parent.and_then(|p| self.node(p));
        }
        // Cheap answer for the usual case: a container can only be reached
        // from outside through an instance that shows it.
        if !containers.contains(&held) && !containers.iter().any(|&c| self.graph.has_dependents(c))
        {
            return None;
        }
        let mut seen = HashSet::new();
        let mut stack = vec![held];
        while let Some(id) = stack.pop() {
            if containers.contains(&id) {
                return Some((instance, id));
            }
            if !seen.insert(id) {
                continue;
            }
            let Some(node) = self.node(id) else { continue };
            stack.extend(
                node.children
                    .iter()
                    .copied()
                    .filter(|&c| self.node(c).is_some_and(|c| c.kind != DEFINITIONS_KIND)),
            );
            stack.extend(embedded(node));
        }
        None
    }
}

/// The children of one node still to be visited.
#[derive(Debug, Clone, Copy)]
struct Level {
    owner: NodeId,
    next: usize,
    world: [f64; 16],
    depth: usize,
    parent: Option<usize>,
    visible: bool,
    /// Instance that expanded `owner` as its definition.
    expanded_by: Option<NodeId>,
    entered: bool,
}

/// Pre-order walk over the occurrences of a product, using an explicit stack.
///
/// An instance yields itself, then the instances below it in the tree, then
/// those of its embedded definition. External sources are not opened.
/// Suppressed nodes hide their whole subtree. Iteration ends after the first
/// error.
#[derive(Debug, Clone)]
pub struct InstanceIter<'a> {
    doc: &'a Document,
    /// Children that are, or contain, instance nodes.
    children: HashMap<NodeId, Vec<NodeId>>,
    stack: Vec<Level>,
    /// Definitions currently being expanded.
    active: HashSet<NodeId>,
    yielded: usize,
    steps: usize,
    limit: usize,
}

impl<'a> InstanceIter<'a> {
    fn new(doc: &'a Document) -> Self {
        let mut relevant = HashSet::new();
        for node in doc.nodes().filter(|n| n.kind == INSTANCE_KIND) {
            let mut up = Some(node.id);
            while let Some(id) = up {
                if !relevant.insert(id) {
                    break;
                }
                up = doc.node(id).and_then(|n| n.parent);
            }
        }
        let mut children = HashMap::new();
        for node in doc.nodes() {
            let kept: Vec<NodeId> = node
                .children
                .iter()
                .copied()
                .filter(|c| relevant.contains(c))
                .collect();
            if !kept.is_empty() {
                children.insert(node.id, kept);
            }
        }
        let root = Level {
            owner: doc.root(),
            next: 0,
            world: IDENTITY,
            depth: 0,
            parent: None,
            visible: true,
            expanded_by: None,
            entered: true,
        };
        Self {
            doc,
            children,
            stack: vec![root],
            active: HashSet::new(),
            yielded: 0,
            steps: 0,
            limit: DEFAULT_EXPANSION_LIMIT,
        }
    }

    /// Sets the step budget that guards against structures which multiply
    /// without bound. A step is one node visit or definition expansion.
    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    fn step(&mut self) -> Result<()> {
        self.steps += 1;
        if self.steps > self.limit {
            Err(DocError::TooManyInstances { limit: self.limit })
        } else {
            Ok(())
        }
    }

    /// Queues the definition of an instance (and, if the definition is
    /// itself an instance, of that one) below `inner`.
    fn expand(&mut self, node: &Node, inner: Level) -> Result<()> {
        let doc = self.doc;
        let (mut user, mut target) = (node.id, embedded(node));
        while let Some(id) = target {
            self.step()?;
            let Some(definition) = doc.node(id).filter(|n| !n.is_suppressed()) else {
                break;
            };
            if self.children.contains_key(&id) {
                self.stack.push(Level {
                    owner: id,
                    expanded_by: Some(user),
                    entered: false,
                    ..inner
                });
            }
            user = id;
            target = embedded(definition);
        }
        Ok(())
    }

    fn advance(&mut self) -> Result<Option<Instance<'a>>> {
        let doc = self.doc;
        while let Some(top) = self.stack.last_mut() {
            if !top.entered {
                top.entered = true;
                let (owner, by) = (top.owner, top.expanded_by);
                if !self.active.insert(owner) {
                    return Err(DocError::InstanceCycle {
                        instance: by.unwrap_or(owner),
                        definition: owner,
                    });
                }
                continue;
            }
            let level = *top;
            let Some(&id) = self
                .children
                .get(&level.owner)
                .and_then(|c| c.get(level.next))
            else {
                if level.expanded_by.is_some() {
                    self.active.remove(&level.owner);
                }
                self.stack.pop();
                continue;
            };
            top.next += 1;
            self.step()?;
            let Some(node) = doc.node(id) else { continue };
            if node.is_suppressed() || node.kind == DEFINITIONS_KIND {
                continue;
            }
            let is_instance = node.kind == INSTANCE_KIND;
            let visible = level.visible && node.visible;
            let world = match node.params.value(PLACEMENT) {
                Some(Value::Transform(m)) if is_instance => compose(&level.world, m),
                _ => level.world,
            };
            let inner = Level {
                owner: id,
                next: 0,
                world,
                depth: level.depth + usize::from(is_instance),
                parent: if is_instance {
                    Some(self.yielded)
                } else {
                    level.parent
                },
                visible,
                expanded_by: None,
                entered: true,
            };
            if is_instance {
                // Pushed first so that it is walked after the own children.
                self.expand(node, inner)?;
            }
            self.stack.push(inner);
            if is_instance {
                self.yielded += 1;
                return Ok(Some(Instance {
                    node,
                    world,
                    depth: level.depth,
                    parent: level.parent,
                    visible,
                    source: source_of(node),
                }));
            }
        }
        Ok(None)
    }
}

impl<'a> Iterator for InstanceIter<'a> {
    type Item = Result<Instance<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        let next = self.advance();
        if next.is_err() {
            self.stack.clear();
        }
        next.transpose()
    }
}

impl Document {
    /// All occurrences in tree order with accumulated world placements.
    /// Nodes of kind [`DEFINITIONS_KIND`] are only reached through the
    /// instances that use their contents.
    pub fn instances(&self) -> InstanceIter<'_> {
        InstanceIter::new(self)
    }

    /// Number of unsuppressed occurrences.
    ///
    /// # Errors
    /// [`DocError::InstanceCycle`] or [`DocError::TooManyInstances`].
    pub fn instance_count(&self) -> Result<usize> {
        self.instances()
            .try_fold(0, |n, instance| instance.map(|_| n + 1))
    }
}

impl Transaction<'_> {
    /// Adds an instance node.
    ///
    /// # Errors
    /// As [`Transaction::add`]; also if an external node id exceeds `i64`.
    pub fn add_instance(
        &mut self,
        parent: NodeId,
        name: impl Into<String>,
        path: impl Into<String>,
        source: SourceNode,
        placement: [f64; 16],
    ) -> Result<NodeId> {
        let source = match source {
            SourceNode::Embedded(id) => Value::Ref(id),
            SourceNode::External(i) => Value::Int(
                i64::try_from(i).map_err(|_| DocError::InvalidValue("node id too large".into()))?,
            ),
        };
        self.add(
            parent,
            NodeSpec::new(INSTANCE_KIND, name)
                .with_param(SOURCE, Value::Text(path.into()))
                .with_param(SOURCE_NODE, source)
                .with_param(PLACEMENT, Value::Transform(placement)),
        )
    }
}
