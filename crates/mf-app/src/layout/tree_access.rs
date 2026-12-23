//! What a screen reader is told about a row of the specification tree.

use mf_session::TreeState;

use crate::a11y::node;
use crate::doc::tree::{Row, TreeView, failed};
use crate::strings::{tr, tr_args};

/// What a screen reader is told about a row.
pub fn describe(tree: &TreeView, row: &Row, response: &egui::Response, selected: bool) {
    let data = row.node;
    node::describe(response, egui::Role::TreeItem, &data.label);
    let mut states = Vec::new();
    if !data.visible {
        states.push(tr("ui.a11y.hidden"));
    }
    if data.state == TreeState::Suppressed {
        states.push(tr("ui.a11y.suppressed"));
    }
    if !data.active {
        states.push(tr("ui.a11y.inactive"));
    }
    if data.in_work {
        states.push(tr("ui.a11y.in_work"));
    }
    let error = failed(data);
    if error {
        let message = data.message.clone().unwrap_or_default();
        states.push(tr_args("ui.a11y.error", &[("message", &message)]));
    } else if let Some(message) = &data.message {
        states.push(message.clone());
    }
    let (position, size) = tree.place(data.id);
    node::edit(response, |n| {
        n.set_level(row.depth + 1);
        n.set_position_in_set(position);
        n.set_size_of_set(size);
        n.set_selected(selected);
        if row.has_children {
            n.set_expanded(row.open);
        }
        if error {
            n.set_invalid(egui::accesskit::Invalid::True);
        }
        if !states.is_empty() {
            n.set_description(states.join(", "));
        }
    });
}
