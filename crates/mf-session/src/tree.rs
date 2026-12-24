//! The specification tree as plain data.

use mf_doc::{IN_WORK, NodeId, NodeState, Value};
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
    /// Built, but something needs a look; see the message.
    Warning,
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
    /// Whether it counts towards its body: false for what comes after the
    /// in-work object.
    pub active: bool,
    /// Whether it was made the in-work object of its body.
    pub in_work: bool,
    /// Entries below.
    pub children: Vec<TreeNode>,
}

/// Where an entry stands relative to the in-work object of its body.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    active: bool,
    in_work: bool,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            active: true,
            in_work: false,
        }
    }
}

pub(crate) fn build(
    open: &OpenDocument,
    features: &FeatureRegistry,
    id: NodeId,
    depth: usize,
    place: Place,
) -> Option<TreeNode> {
    let node = open.document.node(id)?;
    let error = open
        .node_error(id)
        .map(str::to_owned)
        .or_else(|| open.scene_error(id));
    let warning = open.node_warning(id).filter(|_| !node.is_suppressed());
    let is_error = error.is_some();
    let is_warning = warning.is_some();
    let message = error.or(warning);
    let state = if node.is_suppressed() {
        TreeState::Suppressed
    } else if is_error {
        TreeState::Error
    } else if is_warning {
        TreeState::Warning
    } else if node.state == NodeState::Dirty && open.mode == Mode::Design {
        TreeState::NotBuilt
    } else {
        TreeState::Ok
    };
    let in_work = open
        .document
        .is_sequence(id)
        .then(|| node.params.value(IN_WORK))
        .flatten();
    let in_work = match in_work {
        Some(Value::Ref(c)) => node.children.iter().position(|x| x == c),
        _ => None,
    };
    let children = if depth < MAX_DEPTH {
        node.children
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| {
                let below = Place {
                    active: place.active && in_work.is_none_or(|w| i <= w),
                    in_work: in_work == Some(i),
                };
                build(open, features, c, depth + 1, below)
            })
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
        active: place.active,
        in_work: place.in_work,
        children,
    })
}
