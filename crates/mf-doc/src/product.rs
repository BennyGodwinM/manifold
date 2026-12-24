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

pub use walk::InstanceIter;
mod walk;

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
        return reject("doc.path.relative");
    }
    if path.chars().any(char::is_control) {
        return reject("doc.path.control");
    }
    let mut depth = 0usize;
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return reject("doc.path.leaves"),
            },
            _ if part.ends_with(['.', ' ']) => return reject("doc.path.trailing"),
            _ if is_device_name(part) => return reject("doc.path.device"),
            _ => depth += 1,
        }
    }
    if depth == 0 {
        return reject("doc.path.no_file");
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
                i64::try_from(i)
                    .map_err(|_| DocError::InvalidValue(mf_diag::msg!("doc.value.id_large")))?,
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
