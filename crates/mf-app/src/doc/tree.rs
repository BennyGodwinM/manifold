//! The specification tree as the layout shows it: the session's tree, which
//! branches are open and the flat list of visible rows.

use std::collections::{BTreeMap, HashSet};

use mf_doc::NodeId;
use mf_feat::kinds;
use mf_session::{DocId, Session, TreeNode, TreeState};

/// One visible line.
pub struct Row<'a> {
    pub node: &'a TreeNode,
    pub depth: usize,
    pub open: bool,
    /// For each level of the indent, whether a later sibling continues its
    /// connector line.
    pub lines: Vec<bool>,
}

#[derive(Default)]
pub struct TreeView {
    root: Option<TreeNode>,
    document: Option<DocId>,
    epoch: Option<u64>,
    /// Branches the user has toggled away from their default, per document.
    toggled: BTreeMap<DocId, HashSet<NodeId>>,
    /// Node being renamed and the text so far.
    pub renaming: Option<(NodeId, String)>,
    pub rename_focused: bool,
    /// Bring this row into view.
    pub reveal: Option<NodeId>,
    /// The row under the pointer.
    pub hovered: Option<NodeId>,
}

fn open_by_default(node: &TreeNode, depth: usize) -> bool {
    depth == 0 || node.kind == kinds::PART_BODY
}

fn find(node: &TreeNode, id: NodeId, depth: usize) -> Option<(&TreeNode, usize)> {
    if node.id == id {
        return Some((node, depth));
    }
    node.children.iter().find_map(|c| find(c, id, depth + 1))
}

impl TreeView {
    /// Rebuild when the document or its content (`epoch`) changed.
    pub fn sync(&mut self, session: &mut Session, epoch: u64) {
        let document = session.active().map(|d| d.id());
        if self.document == document && self.epoch == Some(epoch) {
            return;
        }
        if self.document != document {
            self.renaming = None;
        }
        self.document = document;
        self.epoch = Some(epoch);
        self.root = match document {
            Some(_) => session.tree().map_err(|e| log::warn!("tree: {e}")).ok(),
            None => None,
        };
    }

    #[cfg(test)]
    pub fn root(&self) -> Option<&TreeNode> {
        self.root.as_ref()
    }

    pub fn node(&self, id: NodeId) -> Option<&TreeNode> {
        find(self.root.as_ref()?, id, 0).map(|f| f.0)
    }

    pub fn is_open(&self, node: &TreeNode, depth: usize) -> bool {
        let toggled = self
            .document
            .and_then(|d| self.toggled.get(&d))
            .is_some_and(|t| t.contains(&node.id));
        open_by_default(node, depth) != toggled
    }

    pub fn toggle(&mut self, id: NodeId) {
        if let Some(document) = self.document {
            let toggled = self.toggled.entry(document).or_default();
            if !toggled.remove(&id) {
                toggled.insert(id);
            }
        }
    }

    /// Opens every branch above a node.
    pub fn open_to(&mut self, id: NodeId) {
        fn path(node: &TreeNode, id: NodeId, depth: usize, out: &mut Vec<(NodeId, usize)>) -> bool {
            if node.id == id {
                return true;
            }
            out.push((node.id, depth));
            let found = node.children.iter().any(|c| path(c, id, depth + 1, out));
            if !found {
                out.pop();
            }
            found
        }
        let mut above = Vec::new();
        if !self
            .root
            .as_ref()
            .is_some_and(|r| path(r, id, 0, &mut above))
        {
            return;
        }
        for (node, depth) in above {
            let shut = self.node(node).is_some_and(|n| !self.is_open(n, depth));
            if shut {
                self.toggle(node);
            }
        }
    }

    pub fn begin_rename(&mut self, id: NodeId) {
        if let Some(node) = self.node(id) {
            self.renaming = Some((id, node.label.clone()));
            self.rename_focused = false;
        }
    }

    /// The visible rows from the top.
    pub fn rows(&self) -> Vec<Row<'_>> {
        let mut out = Vec::new();
        let Some(root) = &self.root else { return out };
        let mut stack = vec![(root, 0, Vec::new())];
        while let Some((node, depth, lines)) = stack.pop() {
            let open = !node.children.is_empty() && self.is_open(node, depth);
            if open {
                for (i, child) in node.children.iter().enumerate().rev() {
                    let mut below = lines.clone();
                    below.push(i + 1 < node.children.len());
                    stack.push((child, depth + 1, below));
                }
            }
            out.push(Row {
                node,
                depth,
                open,
                lines,
            });
        }
        out
    }
}

/// Whether the tree shows the badge of a failed feature.
pub fn failed(node: &TreeNode) -> bool {
    node.state == TreeState::Error
}
