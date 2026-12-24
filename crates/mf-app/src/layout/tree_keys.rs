//! Arrow keys, Home and End move the selection through the specification tree.

use egui::{Context, Id, Key};
use mf_cmd::Args;
use mf_doc::NodeId;
use serde_json::json;

use super::Ctx;
use crate::a11y::Region;
use crate::doc::tree::Step;

const KEYS: [(Key, Step); 6] = [
    (Key::ArrowUp, Step::Up),
    (Key::ArrowDown, Step::Down),
    (Key::ArrowLeft, Step::Left),
    (Key::ArrowRight, Step::Right),
    (Key::Home, Step::Home),
    (Key::End, Step::End),
];

/// The identity of a row, for keyboard focus.
pub fn row_id(node: NodeId) -> Id {
    Id::unique(("tree_row", node.0))
}

/// The keys belong to the tree unless a text field, a dialog, a menu or some
/// other control with the keyboard wants them. With a definition panel open they
/// move the focus from a row that has it, and select nothing: a selection would
/// be taken by the panel.
fn free(ctx: &Context, cx: &Ctx) -> bool {
    let state = &*cx.state;
    let busy = state.confirm.is_some()
        || state.prefs_open
        || state.help_open
        || state.log_open
        || state.request.is_some()
        || !state.recovery.is_empty()
        || state.tree.renaming.is_some()
        || egui::Popup::is_any_open(ctx);
    let focused = ctx.memory(|m| m.focused());
    let on_row = focused.is_none_or(|f| state.focus.in_region(Region::Tree, f));
    let panel = state.panel.is_some() && focused.is_none();
    !busy && !panel && on_row && !ctx.text_edit_focused()
}

/// Handles this frame's presses, selecting the node arrived at.
pub fn pressed(ctx: &Context, cx: &mut Ctx) {
    if !free(ctx, cx) {
        return;
    }
    let focused = ctx.memory(|m| m.focused());
    // Arrows move from the row with the keyboard, else from the selection.
    let on_row = cx
        .state
        .tree
        .visible_nodes()
        .find(|&n| focused == Some(row_id(n)));
    let start = on_row
        .or(cx.state.tree.chosen)
        .or_else(|| cx.state.selection().last().copied());
    let mut cursor = start;
    for (key, step) in KEYS {
        let times = crate::a11y::plain(ctx, key);
        for _ in 0..times {
            cursor = cx.state.tree.step(cursor, step).or(cursor);
        }
    }
    let Some(node) = cursor.filter(|_| cursor != start) else {
        return;
    };
    if focused.is_some() {
        cx.state.focus.want(row_id(node));
    }
    cx.state.tree.reveal = Some(node);
    if cx.state.panel.is_some() {
        return;
    }
    // Parameters and relations are chosen, not selected in the document.
    if crate::knowledge::synthetic(node) {
        cx.state.tree.chosen = Some(node);
        cx.queue.push(("select.clear".to_owned(), Args::new()));
        return;
    }
    cx.state.tree.chosen = None;
    let args = Args::from([("nodes".to_owned(), json!([node.0]))]);
    cx.queue.push(("select.set".to_owned(), args));
}
