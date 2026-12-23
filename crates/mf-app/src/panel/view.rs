//! The floating window of the feature panel.

use egui::{Align, Align2, Grid, Key, Layout, TextEdit, Ui, Window};
use mf_feat::{UnitKind, ValueType};

use super::{FeaturePanel, Field};
use crate::doc::units::symbol;
use crate::layout::Ctx;
use crate::strings::tr;

/// What the typing in one field asks for.
#[derive(Default)]
struct Typed {
    changed: bool,
    entered: bool,
}

fn input(ui: &mut Ui, text: &mut String, name: &str, width: f32, typed: &mut Typed) {
    let height = ui.spacing().interact_size.y;
    let response = ui.add_sized([width, height], TextEdit::singleline(text));
    let label = name.to_owned();
    let value = text.clone();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, true, label.clone());
        info.current_text_value = Some(value.clone());
        info
    });
    typed.changed |= response.changed();
    typed.entered |= response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
}

/// A row of X, Y and Z fields.
fn triple(ui: &mut Ui, field: &mut Field, at: usize, name: &str, width: f32, typed: &mut Typed) {
    ui.horizontal(|ui| {
        for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
            if let Some(text) = field.texts.get_mut(at + i) {
                input(ui, text, &format!("{name} {axis}"), width, typed);
            }
        }
    });
}

fn rows(ui: &mut Ui, cx_width: f32, field: &mut Field, units: mf_doc::Units, typed: &mut Typed) {
    let narrow = cx_width / 5.0;
    let label = field.label.clone();
    let length = symbol(units, UnitKind::Length);
    match field.spec.ty {
        ValueType::Transform => {
            for (at, key, unit) in [
                (0, "panel.origin", length),
                (3, "panel.z_direction", ""),
                (6, "panel.x_direction", ""),
            ] {
                let name = tr(key);
                ui.label(&name);
                triple(ui, field, at, &name, narrow, typed);
                ui.label(unit);
                ui.end_row();
            }
        }
        ValueType::Point | ValueType::Vector => {
            ui.label(&label);
            triple(ui, field, 0, &label, narrow, typed);
            ui.label(if field.spec.ty == ValueType::Point {
                length
            } else {
                ""
            });
            ui.end_row();
        }
        ValueType::Bool => {
            ui.label(&label);
            let mut on = field.texts.first().is_some_and(|t| t == "true");
            if ui.checkbox(&mut on, "").changed() {
                field.texts = vec![on.to_string()];
                typed.changed = true;
            }
            ui.end_row();
        }
        ty => {
            ui.label(&label);
            let width = if ty == ValueType::Profile {
                cx_width * 0.6
            } else {
                narrow * 2.0
            };
            if let Some(text) = field.texts.first_mut() {
                input(ui, text, &label, width, typed);
            }
            ui.label(if ty == ValueType::Profile {
                length
            } else {
                symbol(units, field.spec.unit)
            });
            ui.end_row();
        }
    }
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    let look = *cx.look;
    let units = cx.state.units();
    let debounce = cx
        .state
        .config
        .settings
        .get_int("ui.preview_debounce_ms")
        .unwrap_or(0) as f64
        / 1000.0;
    let Some(panel) = &mut cx.state.panel else {
        return;
    };
    let mut command = None;
    let mut typed = Typed::default();
    let mut open = true;
    Window::new(&panel.title)
        .id(egui::Id::unique("feature_panel"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .pivot(Align2::RIGHT_TOP)
        .default_pos(
            ctx.content_rect().right_top()
                + egui::vec2(
                    -look.s.margin,
                    look.s.topbar + look.s.tabbar + look.s.margin,
                ),
        )
        .show(ctx, |ui| {
            Grid::new("fields").num_columns(3).show(ui, |ui| {
                for field in &mut panel.fields {
                    rows(ui, look.s.panel_width, field, units, &mut typed);
                }
            });
            if let Some(error) = &panel.error {
                ui.set_max_width(look.s.panel_width);
                ui.add(egui::Label::new(egui::RichText::new(error).color(look.c.error)).wrap());
            }
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                for (key, id) in [
                    ("ui.preview", "panel.preview"),
                    ("ui.cancel", "panel.cancel"),
                    ("ui.ok", "panel.ok"),
                ] {
                    if ui.button(tr(key)).clicked() {
                        command = Some(id);
                    }
                }
            });
        });
    if !open {
        command = Some("panel.cancel");
    }
    schedule(ctx, panel, &typed, debounce, &mut command);
    if let Some(command) = command {
        cx.invoke(command);
    }
}

/// Previews once typing has paused, or at once on Enter.
fn schedule(
    ctx: &egui::Context,
    panel: &mut FeaturePanel,
    typed: &Typed,
    debounce: f64,
    command: &mut Option<&'static str>,
) {
    let now = ctx.input(|i| i.time);
    if typed.changed {
        panel.due = Some(now + debounce);
    }
    if typed.entered {
        panel.due = Some(now);
    }
    let Some(due) = panel.due else { return };
    if command.is_some() {
        panel.due = None;
    } else if now >= due {
        panel.due = None;
        if panel.stale() {
            *command = Some("panel.preview");
        }
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - now));
    }
}
