//! The pointer and the keys of the viewport while a sketch is edited.

use egui::{Key, PointerButton, Response, Ui};

use super::constrain::Command;
use super::extra::{Extra, Hit, LabelDrag, Mode};
use super::model::{Model, ORIGIN};
use super::select::{self, Drag};
use super::{Projector, Tool, click, edit_args, finish, hover, tolerance};
use crate::layout::Ctx;

/// Queues the operations as one `sketch.edit`.
pub(super) fn queue(cx: &mut Ctx, ops: Vec<serde_json::Value>) {
    if let Some(k) = &cx.state.sketch
        && !ops.is_empty()
    {
        cx.queue
            .push(("sketch.edit".to_owned(), edit_args(k.node, ops)));
    }
}

/// Queues the command of a tool click, or says why there is none.
pub(super) fn queue_click(cx: &mut Ctx, result: Result<Option<Command>, String>) {
    match result {
        Ok(Some(command)) => cx.queue.push(command),
        Ok(None) => {}
        Err(why) => cx.state.notify_error(why),
    }
}

/// The constraint drawn under the pointer: its value or glyph first, else one
/// of its lines.
fn constraint_hit(extra: &Extra, at: egui::Pos2, reach: f32, lines: bool) -> Option<&Hit> {
    let on_line = |hit: &&Hit| {
        hit.lines.iter().any(|[a, b]| {
            let along = *b - *a;
            let t = ((at - *a).dot(along) / along.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
            at.distance(*a + along * t) <= reach
        })
    };
    extra
        .hits
        .iter()
        .rev()
        .find(|h| h.rect.contains(at))
        .or_else(|| extra.hits.iter().rev().filter(|_| lines).find(on_line))
}

/// The element under the pointer, the origin among them.
fn element_hit(
    model: &Model,
    projector: &Projector,
    at: egui::Pos2,
    reach: f32,
) -> Option<mf_sketch::EntityId> {
    let found = select::hit(model, projector, at, reach);
    if found.is_some_and(|id| model.sketch.point(id).is_ok()) || model.origin.is_some() {
        return found;
    }
    let origin = projector.screen(mf_math::DVec2::ZERO);
    origin
        .filter(|o| o.distance(at) <= reach)
        .map(|_| ORIGIN)
        .or(found)
}

/// `taken` is true while the pointer belongs to view navigation.
pub fn viewport(ui: &Ui, cx: &mut Ctx, response: &Response, projector: &Projector, taken: bool) {
    let suspend = cx
        .state
        .config
        .settings
        .get_str("sketch.snap.suspend")
        .map(str::to_owned);
    let toggle = cx
        .state
        .config
        .settings
        .get_str("select.toggle_modifier")
        .map(str::to_owned);
    let (modifiers, pointer, press) = ui.input(|i| {
        (
            i.modifiers,
            i.pointer.latest_pos(),
            i.pointer.press_origin(),
        )
    });
    let suspended = match suspend.as_deref() {
        Some("ctrl") => modifiers.command || modifiers.ctrl,
        Some("alt") => modifiers.alt,
        _ => modifiers.shift,
    };
    let pick = cx.look.s.sketch.pick;
    let over = response.contains_pointer();
    let here = pointer.filter(|_| over);
    let primary_click = response.clicked_by(PointerButton::Primary);
    let primary_start = response.drag_started_by(PointerButton::Primary);
    let primary_stop = response.drag_stopped_by(PointerButton::Primary);
    let tol = tolerance(cx.state);
    // While the keyboard picks, a resting pointer leaves the highlight alone.
    let keyboard = cx.state.picks.cycle.is_some();
    let Some(k) = cx.state.sketch.as_deref_mut() else {
        return;
    };
    k.scale = projector.scale();
    if let Some(at) = here.and_then(|p| projector.sketch(p)) {
        k.cursor = Some(at);
    }
    if k.extra.mode.is_some() {
        k.hover = here.and_then(|p| element_hit(&k.model, projector, p, pick));
        k.extra.hover_constraint = None;
        let constraining = matches!(k.extra.mode, Some(Mode::Constrain(_)));
        let at = response
            .interact_pointer_pos()
            .or(here)
            .and_then(|p| projector.sketch(p));
        let clicked = !taken && (primary_click || primary_stop);
        if clicked && let Some(at) = at {
            let result = click(cx.state, at, suspended);
            queue_click(cx, result);
            response.request_focus();
        }
        let enter = response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter && let Some(at) = cx.state.sketch.as_deref().and_then(|k| k.cursor) {
            let result = click(cx.state, at, suspended);
            queue_click(cx, result);
        }
        if constraining {
            super::windows::constraint_menu(cx, response);
        }
        return;
    }
    if let Some(tool) = k.tool.as_ref().map(|a| a.tool) {
        k.hover = None;
        let cursor = k.cursor;
        if let Some(at) = cursor {
            hover(cx.state, at, suspended);
        }
        // A slow click counts too.
        let clicked = !taken && (primary_click || primary_stop);
        let at = response
            .interact_pointer_pos()
            .or(here)
            .and_then(|p| projector.sketch(p));
        if clicked && let Some(at) = at {
            let result = click(cx.state, at, suspended);
            queue_click(cx, result);
            response.request_focus();
        }
        let idle_focus = response.has_focus() || ui.memory(|m| m.focused()).is_none();
        let enter = idle_focus && ui.input(|i| i.key_pressed(Key::Enter));
        let double = response.double_clicked_by(PointerButton::Primary);
        if matches!(tool, Tool::Spline | Tool::Profile) && (double || enter) {
            let ops = finish(cx.state);
            queue(cx, ops);
        }
        return;
    }
    if let Some(drag) = &mut k.drag {
        if primary_stop {
            let ops = drag.ops(&k.model.sketch, &tol);
            k.drag = None;
            queue(cx, ops);
        } else if let Some(at) = pointer.and_then(|p| projector.sketch(p)) {
            drag.step(&k.model.sketch, at, &tol);
            k.drag_ms = drag.step_ms;
            log::debug!("sketch drag step: {:.2} ms", drag.step_ms);
            ui.ctx().request_repaint();
        }
        return;
    }
    if let Some((from, to)) = k.marquee {
        if primary_stop {
            let found = select::boxed(&k.model, projector, from, to);
            let adds = crate::viewport::select::toggling(toggle.as_deref(), modifiers);
            if !adds {
                k.selection.clear();
            }
            k.selection.extend(found);
            k.marquee = None;
        } else if let Some(p) = pointer {
            k.marquee = Some((from, p));
        }
        return;
    }
    if let Some(drag) = k.extra.label_drag {
        let to = pointer.and_then(|p| projector.sketch(p));
        if let Some(to) = to {
            // Shown where it is being taken; stored on release.
            let c = k.model.sketch.constraint(drag.id).ok();
            let anchor = c.and_then(|c| super::measure::anchor(&k.model.sketch, &c.kind));
            if let Some(anchor) = anchor {
                let place = to + drag.grip - anchor;
                k.model.notes.places.insert(drag.id, place);
                if primary_stop {
                    k.extra.label_drag = None;
                    let place = serde_json::json!(
                        {"constraint": drag.id, "at": [place.x, place.y]}
                    );
                    let command = super::constrain::annotate(k, Vec::new(), vec![place]);
                    // Read back from the document once stored.
                    cx.queue.push(command);
                }
            }
        } else if primary_stop {
            k.extra.label_drag = None;
        }
        return;
    }
    let labelled = here
        .and_then(|p| constraint_hit(&k.extra, p, pick, false))
        .map(|h| h.id);
    let element = here.and_then(|p| element_hit(&k.model, projector, p, pick));
    let lined = here
        .filter(|_| element.is_none())
        .and_then(|p| constraint_hit(&k.extra, p, pick, true))
        .map(|h| h.id);
    if !keyboard {
        k.extra.hover_constraint = labelled.or(lined);
        k.hover = element.filter(|_| labelled.is_none());
    }
    if taken {
        return;
    }
    if response.double_clicked_by(PointerButton::Primary)
        && let Some(id) = k.extra.hover_constraint
        && let Some(at) = here
    {
        k.extra.chosen = [id].into();
        k.selection.clear();
        k.extra.editor_at = Some(at);
        cx.invoke("sketch.edit_dimension");
        return;
    }
    if primary_start && let Some(origin) = press.or(here) {
        let grabbed = constraint_hit(&k.extra, origin, pick, false)
            .filter(|h| h.dimension)
            .map(|h| (h.id, h.rect.center()));
        if let Some((id, centre)) = grabbed {
            let written = projector.sketch(centre);
            let from = projector.sketch(origin);
            if let (Some(written), Some(from)) = (written, from) {
                k.extra.label_drag = Some(LabelDrag {
                    id,
                    grip: written - from,
                });
                k.extra.chosen = [id].into();
                k.selection.clear();
            }
            return;
        }
        match element_hit(&k.model, projector, origin, pick) {
            Some(id) => {
                let grab = projector.sketch(origin);
                k.drag = grab.and_then(|g| Drag::new(&k.model, id, g));
            }
            None => k.marquee = Some((origin, here.unwrap_or(origin))),
        }
    } else if primary_click {
        response.request_focus();
        let adds = crate::viewport::select::toggling(toggle.as_deref(), modifiers);
        match (k.hover, k.extra.hover_constraint) {
            (Some(id), _) if adds => {
                if !k.selection.remove(&id) {
                    k.selection.insert(id);
                }
            }
            (Some(id), _) => {
                k.selection = [id].into();
                k.extra.chosen.clear();
            }
            (None, Some(id)) => {
                if !adds {
                    k.selection.clear();
                    k.extra.chosen.clear();
                    k.extra.chosen.insert(id);
                } else if !k.extra.chosen.remove(&id) {
                    k.extra.chosen.insert(id);
                }
            }
            (None, None) if !adds => {
                k.selection.clear();
                k.extra.chosen.clear();
            }
            (None, None) => {}
        }
        k.extra.follow(&k.selection);
    }
}
