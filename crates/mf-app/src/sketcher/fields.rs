//! The bar at the top of the viewport while a tool is active: its name and the
//! fields for typing coordinates and sizes.

use egui::text::{CCursor, CCursorRange};
use egui::{Align2, Area, Event, Id, Key, Order, Rect, TextEdit, Vec2, WidgetInfo};

use super::extra::Mode;
use super::input::queue_click;
use super::{Tool, click, escape, hover, interact};
use crate::a11y::node;
use crate::doc::units::symbol;
use crate::layout::Ctx;
use crate::strings::tr;

fn field_id(at: usize) -> Id {
    Id::unique(("sketch_field", at))
}

/// Typing a number while no field has the keyboard starts the first one.
fn start_typing(ctx: &egui::Context, cx: &mut Ctx) {
    let Some(k) = cx.state.sketch.as_deref_mut() else {
        return;
    };
    let working = k.tool.is_some() || matches!(k.extra.mode, Some(Mode::Operate(_)));
    if ctx.text_edit_focused() || !working || k.typed.texts.is_empty() {
        return;
    }
    let number = |t: &str| {
        t.chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '.')
    };
    let typed = ctx.input_mut(|i| {
        let at = i
            .events
            .iter()
            .position(|e| matches!(e, Event::Text(t) if number(t)))?;
        match i.events.remove(at) {
            Event::Text(t) => Some(t),
            _ => None,
        }
    });
    let Some(text) = typed else { return };
    let id = field_id(0);
    let end = CCursor::new(text.chars().count());
    if let Some(first) = k.typed.texts.first_mut() {
        first.1 = text;
    }
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(end)));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx, viewport: Rect) {
    if cx.state.sketch.is_none() {
        return;
    }
    start_typing(ctx, cx);
    let look = *cx.look;
    let units = cx.state.units();
    let choices = interact::choices(cx.state);
    let Some(k) = cx.state.sketch.as_deref_mut() else {
        return;
    };
    let (name, tool, tangent, fields, op) = match (&k.tool, &k.extra.mode) {
        (Some(a), _) => (
            format!("cmd.sketch.tool.{}.label", a.tool.id()),
            Some(a.tool),
            a.tangent_arc,
            a.fields(),
            None,
        ),
        (None, Some(Mode::Operate(o))) => (
            format!("cmd.sketch.op.{}.label", o.op.id()),
            None,
            false,
            o.fields(&choices),
            Some(o.op),
        ),
        (None, Some(Mode::Constrain(_))) => (
            "cmd.sketch.tool.constraint.label".to_owned(),
            None,
            false,
            &[][..],
            None,
        ),
        _ => return,
    };
    k.typed.show(fields);
    let mut entered = false;
    let mut cancelled = false;
    let mut changed = false;
    let mut switch = false;
    let top = viewport.center_top() + Vec2::new(0.0, look.s.margin);
    Area::new(Id::unique("sketch_fields"))
        .order(Order::Middle)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(top)
        .show(ctx, |ui| {
            look.floating_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr(&name)).strong());
                    if k.construction && tool.is_some() {
                        ui.label(
                            egui::RichText::new(tr("sketch.construction_on"))
                                .color(look.c.sketch.construction),
                        );
                    }
                    ui.separator();
                    for (at, (field, text)) in k.typed.texts.iter_mut().enumerate() {
                        let label = tr(field.key());
                        let unit = symbol(units, field.unit());
                        let name = format!("{label} ({unit})");
                        if at > 0 {
                            ui.add_space(look.s.margin);
                        }
                        ui.label(&label);
                        let edit = TextEdit::singleline(text)
                            .id(field_id(at))
                            .desired_width(look.s.action_width);
                        let response = ui.add(edit);
                        let value = text.clone();
                        response.widget_info(|| {
                            let mut info =
                                WidgetInfo::labeled(egui::Role::TextInput, true, name.clone());
                            info.current_text_value = Some(value.clone());
                            info
                        });
                        changed |= response.changed();
                        if response.lost_focus() {
                            entered |= ui.input(|i| i.key_pressed(Key::Enter));
                            cancelled |= ui.input(|i| i.key_pressed(Key::Escape));
                        }
                        ui.label(egui::RichText::new(unit).color(look.c.text_dim));
                    }
                    if let Some(op) = op {
                        super::windows::choices(ui, &mut cx.state.config.settings, op);
                    }
                    if tool == Some(Tool::Profile) {
                        let toggle =
                            ui.selectable_label(tangent, tr("cmd.sketch.tangent_arc.label"));
                        node::edit(&toggle, |n| n.set_selected(tangent));
                        switch = toggle.clicked();
                    }
                });
            });
        });
    if cancelled {
        escape(cx.state);
        return;
    }
    if switch {
        cx.invoke("sketch.tangent_arc");
    }
    let Some(cursor) = cx
        .state
        .sketch
        .as_deref()
        .map(|k| k.cursor.unwrap_or_default())
    else {
        return;
    };
    if entered {
        let result = click(cx.state, cursor, false);
        queue_click(cx, result);
        ctx.request_repaint();
    } else if changed {
        hover(cx.state, cursor, false);
        ctx.request_repaint();
    }
}
