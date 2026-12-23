//! The specification tree as plain data.

use mf_doc::{NodeId, NodeState};
use mf_feat::FeatureRegistry;
use serde::Serialize;

use crate::document::{Mode, OpenDocument};

/// Levels below which the tree view is cut off (guards against hostile files).
const MAX_DEPTH: usize = 256;

/// State shown beside a tree entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TreeState {
    /// Fine.
    Ok,
    /// Geometry not built yet.
    NotBuilt,
    /// Failed; see the message.
    Error,
    /// Switched off.
    Suppressed,
}

/// One tree entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TreeNode {
    /// Node id.
    pub id: NodeId,
    /// Kind key.
    pub kind: String,
    /// Text to show.
    pub label: String,
    /// Icon name.
    pub icon: String,
    /// State.
    pub state: TreeState,
    /// Error text.
    pub message: Option<String>,
    /// Whether the node is shown in the scene.
    pub visible: bool,
    /// Whether it is selected.
    pub selected: bool,
    /// Entries below.
    pub children: Vec<TreeNode>,
}

pub(crate) fn build(
    open: &OpenDocument,
    features: &FeatureRegistry,
    id: NodeId,
    depth: usize,
) -> Option<TreeNode> {
    let node = open.document.node(id)?;
    let message = open
        .node_error(id)
        .or_else(|| open.scene.errors.get(&id).map(String::as_str))
        .map(str::to_owned);
    let state = if node.is_suppressed() {
        TreeState::Suppressed
    } else if message.is_some() {
        TreeState::Error
    } else if node.state == NodeState::Dirty && open.mode == Mode::Design {
        TreeState::NotBuilt
    } else {
        TreeState::Ok
    };
    let children = if depth < MAX_DEPTH {
        node.children
            .iter()
            .filter_map(|&c| build(open, features, c, depth + 1))
            .collect()
    } else {
        Vec::new()
    };
    Some(TreeNode {
        id,
        kind: node.kind.clone(),
        label: node.name.clone(),
        icon: features
            .schema(&node.kind)
            .map_or_else(|| node.kind.clone(), |s| s.icon.clone()),
        state,
        message,
        visible: node.visible,
        selected: open.selection.contains(&id),
        children,
    })
}
