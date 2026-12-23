//! The keys that move the focus: Escape, arrows in a group and the region
//! shortcut.

use egui::{Context, Id, Key, Modifiers, Popup};

use super::{Focus, GROUPS, Group, Overlay, REGIONS, Region};
use crate::diag;
use crate::state::{AppState, Invocation};

/// Presses of `key` with no modifier held, taken from the input.
pub(crate) fn plain(ctx: &Context, key: Key) -> usize {
    ctx.input_mut(|i| {
        if i.modifiers.any() {
            0
        } else {
            i.count_and_consume_key(Modifiers::NONE, key)
        }
    })
}

/// Closes the top-most window. Menus, the search list, the rename field and the
/// file browser deal with Escape themselves.
pub(super) fn escape(ctx: &Context, state: &mut AppState, queue: &mut Vec<Invocation>) {
    let busy = Popup::is_any_open(ctx) || state.focus.search_open || state.tree.renaming.is_some();
    let Some(&(top, _)) = state.focus.stack.last() else {
        return;
    };
    if busy || top == Overlay::Browser || plain(ctx, Key::Escape) == 0 {
        return;
    }
    let mut invoke = |id: &str| queue.push((id.to_owned(), Default::default()));
    match top {
        Overlay::Panel => invoke("panel.cancel"),
        Overlay::Properties => invoke("app.close_properties"),
        Overlay::Confirm => invoke("app.confirm_cancel"),
        Overlay::Help => state.help_open = false,
        Overlay::Log => state.log_open = false,
        Overlay::Preferences => state.prefs_open = false,
        Overlay::Recovery => state.recovery.clear(),
        Overlay::Crash => {
            if let (Some(dir), Some(notice)) = (&state.config_dir, &state.crash) {
                diag::mark_seen(dir, &notice.path);
            }
            state.crash = None;
        }
        Overlay::Browser => {}
    }
}

const GROUP_LIST: [Group; GROUPS] = [
    Group::DocumentTabs,
    Group::Sections,
    Group::Actions,
    Group::Pages,
    Group::Files,
];

/// Arrows, Home and End among the members of the focused widget's group.
pub(super) fn arrows(ctx: &Context, focus: &mut Focus) {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    let drawn = &focus.last;
    let found = GROUP_LIST.into_iter().find_map(|g| {
        let at = drawn.groups[g as usize].iter().position(|&m| m == id)?;
        Some((g, at))
    });
    let Some((group, at)) = found else { return };
    let members = &drawn.groups[group as usize];
    let (count, per_row) = (members.len(), drawn.per_row.max(1));
    let first = |g: Group| drawn.groups[g as usize].first().copied();
    let current = |g: Group| drawn.current[g as usize].or_else(|| first(g));
    let step = |by: isize| {
        let next = (at as isize + by).rem_euclid(count as isize);
        members.get(next as usize).copied()
    };
    let vertical = matches!(group, Group::Pages | Group::Files);
    let (back, forward) = if vertical {
        (Key::ArrowUp, Key::ArrowDown)
    } else {
        (Key::ArrowLeft, Key::ArrowRight)
    };
    let mut to: Option<Id> = None;
    if plain(ctx, back) > 0 {
        to = step(-1);
    } else if plain(ctx, forward) > 0 {
        to = step(1);
    } else if plain(ctx, Key::Home) > 0 {
        to = members.first().copied();
    } else if plain(ctx, Key::End) > 0 {
        to = members.last().copied();
    } else if group == Group::Sections && plain(ctx, Key::ArrowDown) > 0 {
        to = first(Group::Actions);
    } else if group == Group::Actions && plain(ctx, Key::ArrowUp) > 0 {
        to = at
            .checked_sub(per_row)
            .and_then(|i| members.get(i).copied())
            .or_else(|| current(Group::Sections));
    } else if group == Group::Actions && plain(ctx, Key::ArrowDown) > 0 {
        to = members.get(at + per_row).copied();
    }
    if let Some(to) = to {
        ctx.memory_mut(|m| m.request_focus(to));
    }
}

/// Moves to the next or previous region that is on screen.
pub(super) fn regions(ctx: &Context, state: &mut AppState) {
    let by = std::mem::take(&mut state.focus.cycle);
    if by == 0 {
        return;
    }
    let drawn = &state.focus.last;
    let shown: Vec<(usize, Id)> = (0..REGIONS)
        .filter_map(|r| {
            let first = drawn.regions[r].first().copied();
            Some((r, drawn.entry[r].or(first)?))
        })
        .collect();
    let Ok(count) = i32::try_from(shown.len()) else {
        return;
    };
    if count == 0 {
        return;
    }
    let focused = ctx.memory(|m| m.focused());
    let here = focused.and_then(|id| {
        let region = (0..REGIONS).find(|&r| drawn.regions[r].contains(&id))?;
        shown.iter().position(|(r, _)| *r == region)
    });
    let from = match here {
        Some(at) => i32::try_from(at).unwrap_or(0),
        None if by > 0 => -1,
        None => 0,
    };
    let next = (from + by).rem_euclid(count);
    let Some(&(region, id)) = usize::try_from(next).ok().and_then(|n| shown.get(n)) else {
        return;
    };
    if region == Region::Tree as usize {
        state.tree.reveal = state.selection().last().copied();
    }
    state.focus.want(id);
}
