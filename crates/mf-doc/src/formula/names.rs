//! How parameters are named: tree paths, and which of them a written name
//! means.

use super::index::Index;
use super::{MEMBER_NAME_PREFIX, MEMBER_PREFIX, PARAMETERS_KIND};
use crate::document::Document;
use crate::node::{Node, NodeId};
use crate::value::Value;

/// How a written name matched: `depth` path segments and leaf `leaf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Form {
    pub item: usize,
    pub depth: usize,
    pub leaf: usize,
}

/// Why a written name stands for nothing.
pub(super) enum Missing {
    Unknown,
    Ambiguous,
}

/// Tree names from below the root down to `node`.
pub(super) fn path_of(doc: &Document, node: &Node) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = node;
    while let Some(parent) = at.parent.and_then(|p| doc.node(p)) {
        out.push(at.name.clone());
        at = parent;
    }
    out.reverse();
    out
}

pub(super) fn join(path: &[String], depth: usize, leaf: &str) -> String {
    let mut out = String::new();
    for segment in &path[path.len() - depth.min(path.len())..] {
        out.push_str(segment);
        out.push('\\');
    }
    out.push_str(leaf);
    out
}

impl Index {
    pub(super) fn resolve(&self, written: &str) -> Result<Form, Missing> {
        let forms = self.forms(written);
        let first = *forms.first().ok_or(Missing::Unknown)?;
        if forms.iter().any(|f| f.item != first.item) {
            return Err(Missing::Ambiguous);
        }
        Ok(first)
    }

    /// The name of an item written like `form`, lengthened if that would no
    /// longer mean it alone; `None` if no name would.
    pub(super) fn name(&self, form: Form) -> Option<String> {
        let item = self.item(form.item)?;
        let path = self.path(item.node);
        let leaf = item.leaves.get(form.leaf).or_else(|| item.leaves.first())?;
        (form.depth.min(path.len())..=path.len())
            .map(|depth| join(path, depth, leaf))
            .find(|name| self.resolve(name).is_ok_and(|f| f.item == form.item))
    }

    /// The full path of an item, for messages.
    pub(super) fn label(&self, at: usize) -> String {
        let Some(item) = self.item(at) else {
            return String::new();
        };
        let path = self.path(item.node);
        let leaf = item.leaves.last().map_or(item.key.as_str(), String::as_str);
        join(path, if item.bare { 0 } else { path.len() }, leaf)
    }
}

impl Document {
    /// The full path of a parameter, as a formula may write it.
    pub fn parameter_path(&self, node: NodeId, param: &str) -> String {
        let Some(node) = self.node(node) else {
            return param.to_owned();
        };
        if node.kind == PARAMETERS_KIND {
            return param.to_owned();
        }
        let named = param.strip_prefix(MEMBER_PREFIX).map(|id| {
            match node.params.value(&format!("{MEMBER_NAME_PREFIX}{id}")) {
                Some(Value::Text(name)) => name.clone(),
                _ => id.to_owned(),
            }
        });
        let path = path_of(self, node);
        join(&path, path.len(), named.as_deref().unwrap_or(param))
    }
}
