//! The keyboard gets to every control: Tab, and the arrows inside the groups
//! that are one Tab stop or move among themselves.

use std::collections::HashSet;

use accesskit::{Action, ActionRequest, NodeId, Role, TreeId};

use super::*;

/// More stops than any surface has.
const STOPS: usize = 1500;

/// The enabled controls the last frame holds. Scroll bars are not operated by
/// keyboard: lists follow the focused control.
fn wanted(h: &Harness) -> Vec<NodeId> {
    let nodes = h.update().nodes.iter();
    nodes
        .filter(|(_, n)| {
            (n.supports_action(Action::Click) || n.supports_action(Action::Focus))
                && !matches!(n.role(), Role::Window | Role::ScrollBar)
                && !n.is_disabled()
                // The expand arrow of a tree row: Left and Right on the row.
                && !expand_arrow(h, n)
        })
        .map(|(id, _)| *id)
        .collect()
}

fn expand_arrow(h: &Harness, node: &accesskit::Node) -> bool {
    let name = h.name_of(node);
    let folds = ["Expand ", "Collapse "].iter().any(|w| name.starts_with(w));
    node.role() == Role::Button && folds && !name.ends_with("the action bar")
}

fn focus_on(h: &mut Harness, id: NodeId) {
    let request = ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: id,
        data: None,
    };
    h.frame(vec![Event::AccessKitActionRequest(request)]);
    h.frame(Vec::new());
}

/// Presses `key` while it leads somewhere new.
fn walk_on(h: &mut Harness, key: Key, reached: &mut HashSet<NodeId>) {
    let mut here = HashSet::new();
    for _ in 0..STOPS {
        h.tap(key);
        let id = h.update().focus;
        reached.insert(id);
        // A field takes the arrows for itself.
        let field = h.focus().is_some_and(|n| n.role() == Role::TextInput);
        if !here.insert(id) || field {
            break;
        }
    }
}

/// The arrow keys of the group the focused control belongs to.
fn arrows(h: &mut Harness, reached: &mut HashSet<NodeId>) {
    let Some(role) = h.focus().map(accesskit::Node::role) else {
        return;
    };
    let at = h.update().focus;
    let keys: &[Key] = match role {
        // Left would fold the tree away.
        Role::TreeItem => &[Key::Home, Key::ArrowDown],
        Role::Tab => &[Key::ArrowRight, Key::ArrowDown],
        Role::Button | Role::ListBoxOption | Role::MenuItem => &[Key::ArrowRight, Key::ArrowDown],
        _ => return,
    };
    for &key in keys {
        walk_on(h, key, reached);
        focus_on(h, at);
    }
}

/// Every control of the main window, taken before a dialog opens over it.
pub(super) fn behind(h: &Harness) -> HashSet<NodeId> {
    h.update().nodes.iter().map(|(id, _)| *id).collect()
}

/// Where Tab stops, until it comes round again.
fn tab_stops(h: &mut Harness, reached: &mut HashSet<NodeId>) -> Vec<NodeId> {
    let mut stops = Vec::new();
    for _ in 0..STOPS {
        h.tap(Key::Tab);
        let id = h.update().focus;
        reached.insert(id);
        if h.focus().is_none() {
            continue;
        }
        if stops.contains(&id) {
            break;
        }
        stops.push(id);
    }
    stops
}

/// Fails if a control of the surface cannot be given the keyboard. A modal
/// dialog keeps the keyboard from what is `behind` it.
pub(super) fn reachable(h: &mut Harness, surface: &str, behind: &HashSet<NodeId>) {
    let wanted: Vec<NodeId> = wanted(h)
        .into_iter()
        .filter(|id| !behind.contains(id))
        .collect();
    let mut reached = HashSet::new();
    reached.insert(h.update().focus);
    // Tab alone first; the arrows only for what Tab does not stop on.
    let stops = tab_stops(h, &mut reached);
    let left = |reached: &HashSet<NodeId>| wanted.iter().any(|id| !reached.contains(id));
    if left(&reached) {
        arrows(h, &mut reached);
    }
    for stop in stops {
        if !left(&reached) {
            break;
        }
        focus_on(h, stop);
        arrows(h, &mut reached);
    }
    let still: HashSet<NodeId> = self::wanted(h).into_iter().collect();
    let missed: Vec<_> = wanted
        .iter()
        .filter(|id| !reached.contains(id) && still.contains(id))
        .filter_map(|&id| h.node(id).map(|n| (n.role(), h.name_of(n), n.bounds())))
        .collect();
    assert!(
        missed.is_empty(),
        "{surface}: not reached by keyboard: {missed:#?}"
    );
}
