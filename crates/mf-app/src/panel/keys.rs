//! Enter and the arrows while a definition panel is open. Enter is OK wherever
//! the keyboard is in the panel or the view (Space activates a button). A
//! reference field with the keyboard also takes a tree row: arrows choose it,
//! Enter puts it in.

use egui::{Context, Key, Popup};

use super::FeaturePanel;
use crate::a11y::{Overlay, Region, plain};
use crate::doc::tree::Step;
use crate::state::AppState;
use crate::strings::tr;

const ROWS: [(Key, Step); 6] = [
    (Key::ArrowUp, Step::Up),
    (Key::ArrowDown, Step::Down),
    (Key::ArrowLeft, Step::Left),
    (Key::ArrowRight, Step::Right),
    (Key::Home, Step::Home),
    (Key::End, Step::End),
];

/// Before the widgets.
pub(crate) fn begin(ctx: &Context, state: &mut AppState) {
    let Some(mut panel) = state.panel.take() else {
        return;
    };
    let free = state.focus.top() == Some(Overlay::Panel)
        && !Popup::is_any_open(ctx)
        && !state.focus.search_open
        && state.tree.renaming.is_none()
        && state.knowledge.is_none();
    let focused = ctx.memory(|m| m.focused());
    let field = panel
        .references
        .iter()
        .find(|r| Some(r.0) == focused)
        .map(|r| r.1);
    if field.is_none() {
        drop_row(state, &mut panel);
    }
    let here = focused.is_none_or(|f| {
        state.focus.in_region(Region::Panel, f) || state.focus.in_region(Region::Viewport, f)
    });
    if !free || !here {
        state.panel = Some(panel);
        return;
    }
    if let Some(at) = field {
        panel.active = Some(at);
        walk(ctx, state, &mut panel);
        if panel.row.is_some() && plain(ctx, Key::Escape) > 0 {
            drop_row(state, &mut panel);
        }
    }
    if let Some(row) = panel.row.filter(|_| plain(ctx, Key::Enter) > 0) {
        drop_row(state, &mut panel);
        state.panel = Some(panel);
        if !super::take_node(state, row)
            && let Some(panel) = &mut state.panel
        {
            panel.error = Some(tr("panel.error.not_taken"));
        }
        return;
    }
    // A field with a value that cannot be read keeps Enter to itself.
    let invalid = ctx.text_edit_focused() && panel.params(state).is_err();
    state.panel = Some(panel);
    if !invalid && plain(ctx, Key::Enter) > 0 {
        accept(state);
    }
}

/// Moves the tree row that a reference field would take.
fn walk(ctx: &Context, state: &mut AppState, panel: &mut FeaturePanel) {
    let start = panel.row.or_else(|| state.selection().last().copied());
    let mut cursor = start;
    let mut moved = false;
    for (key, step) in ROWS {
        for _ in 0..plain(ctx, key) {
            cursor = state.tree.step(cursor, step).or(cursor);
            moved = true;
        }
    }
    let Some(node) = cursor.filter(|_| moved) else {
        return;
    };
    panel.row = Some(node);
    state.tree.chosen = Some(node);
    state.tree.reveal = Some(node);
}

fn drop_row(state: &mut AppState, panel: &mut FeaturePanel) {
    if panel.row.take().is_some() {
        state.tree.chosen = None;
    }
}

/// OK, if the values give a feature that works; otherwise the panel says why.
fn accept(state: &mut AppState) {
    if state.panel.as_ref().is_some_and(FeaturePanel::stale) {
        super::apply(state);
    }
    if state.panel.as_ref().is_some_and(|p| p.error.is_none()) {
        super::ok(state);
    }
}
