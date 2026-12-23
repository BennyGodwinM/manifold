//! Arrow keys, Home and End move the selection through the specification tree.

use egui::{Context, Id, Key, Modifiers};
use mf_cmd::Args;
use mf_doc::NodeId;
use serde_json::json;

use super::Ctx;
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
/// other control with the keyboard wants them.
fn free(ctx: &Context, cx: &Ctx) -> bool {
    let state = &*cx.state;
    let busy = state.confirm.is_some()
        || state.panel.is_some()
        || state.prefs_open
        || state.help_open
        || state.log_open
        || state.request.is_some()
        || !state.recovery.is_empty()
        || state.tree.renaming.is_some()
        || egui::Popup::is_any_open(ctx);
    let focused = ctx.memory(|m| m.focused());
    let on_row = focused.is_none_or(|f| state.selection().iter().any(|&n| row_id(n) == f));
    !busy && on_row && !ctx.text_edit_focused()
}

/// Handles this frame's presses, selecting the node arrived at.
pub fn pressed(ctx: &Context, cx: &mut Ctx) {
    if !free(ctx, cx) {
        return;
    }
    let start = cx.state.selection().last().copied();
    let mut cursor = start;
    for (key, step) in KEYS {
        let times = ctx.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key));
        for _ in 0..times {
            cursor = cx.state.tree.step(cursor, step).or(cursor);
        }
    }
    let Some(node) = cursor.filter(|_| cursor != start) else {
        return;
    };
    // Otherwise the arrows would also move egui's focus from row to row.
    if let Some(focused) = ctx.memory(|m| m.focused()) {
        ctx.memory_mut(|m| m.surrender_focus(focused));
    }
    cx.state.tree.reveal = Some(node);
    let args = Args::from([("nodes".to_owned(), json!([node.0]))]);
    cx.queue.push(("select.set".to_owned(), args));
}
