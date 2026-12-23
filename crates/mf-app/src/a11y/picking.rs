//! Keyboard picking mode. It starts with `]` or `[` and lasts until Escape (or
//! until the keyboard or the pointer goes elsewhere). While it lasts the arrows
//! step the highlight, Enter selects it and Shift+Enter adds it, so none of
//! them turns the view or walks the tree.

use egui::{Context, Key, Modifiers, Popup};

use super::keys::plain;
use crate::state::{AppState, Invocation};
use crate::strings::tr;

/// Ends the mode and drops the highlight.
pub fn end(state: &mut AppState) {
    state.picks.cycle = None;
    state.picks.hover = None;
    state.focus.picking = false;
    if let Some(sketch) = state.sketch.as_deref_mut() {
        sketch.hover = None;
    }
}

/// Another window has the keys.
fn busy(ctx: &Context, state: &AppState) -> bool {
    Popup::is_any_open(ctx)
        || state.focus.search_open
        || state.tree.renaming.is_some()
        || state.knowledge.is_some()
        || state.confirm.is_some()
        || state.prefs_open
        || state.help_open
        || state.log_open
        || state.request.is_some()
        || !state.recovery.is_empty()
}

/// Before the widgets: takes the keys that belong to the mode.
pub(super) fn begin(ctx: &Context, state: &mut AppState, queue: &mut Vec<Invocation>) {
    if state.picks.cycle.is_none() {
        state.focus.picking = false;
        return;
    }
    let left =
        ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(Key::Tab) || i.key_pressed(Key::F6));
    if left || ctx.text_edit_focused() {
        end(state);
        state.prompt = tr("ui.prompt.idle");
        return;
    }
    if busy(ctx, state) {
        return;
    }
    if !std::mem::replace(&mut state.focus.picking, true)
        && let Some(id) = ctx.memory(|m| m.focused())
    {
        // Whatever had the keyboard would act on the same keys.
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
    if plain(ctx, Key::Escape) > 0 {
        end(state);
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        state.prompt = tr("ui.prompt.idle");
        return;
    }
    let mut invoke = |id: &str, times: usize| {
        for _ in 0..times {
            queue.push((id.to_owned(), Default::default()));
        }
    };
    for (key, command) in [
        (Key::ArrowLeft, "pick.previous"),
        (Key::ArrowUp, "pick.previous"),
        (Key::ArrowRight, "pick.next"),
        (Key::ArrowDown, "pick.next"),
    ] {
        invoke(command, plain(ctx, key));
    }
    let adds = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Enter));
    invoke("pick.choose_add", usize::from(adds));
    invoke("pick.choose", plain(ctx, Key::Enter));
}
