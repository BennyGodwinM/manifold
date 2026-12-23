//! The rows of the feature panel: typed values with their formulas, and
//! references filled by picking.

use egui::{Key, TextEdit, Ui};
use mf_feat::{UnitKind, ValueType};

use super::reference::reference;
use super::{FeaturePanel, Field};
use crate::a11y::node;
use crate::doc::units::symbol;
use crate::layout::Ctx;
use crate::strings::{tr, tr_args};

/// What the typing in one field asks for.
#[derive(Default)]
pub(super) struct Typed {
    pub changed: bool,
    pub entered: bool,
    /// The fields, in the order drawn.
    pub fields: Vec<egui::Response>,
    /// Why the field being drawn cannot be used.
    invalid: Option<String>,
    /// How such a field is outlined.
    outline: egui::Stroke,
    /// The reference field to sketch a profile for.
    pub sketch_for: Option<usize>,
}

fn input(ui: &mut Ui, id: egui::Id, text: &mut String, name: &str, width: f32, typed: &mut Typed) {
    let height = ui.spacing().interact_size.y;
    let response = ui.add_sized([width, height], TextEdit::singleline(text).id(id));
    let label = name.to_owned();
    let value = text.clone();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, true, label.clone());
        info.current_text_value = Some(value.clone());
        info
    });
    if let Some(error) = &typed.invalid {
        ui.painter().rect_stroke(
            response.rect,
            ui.visuals().widgets.inactive.corner_radius,
            typed.outline,
            egui::StrokeKind::Outside,
        );
        node::edit(&response, |n| {
            n.set_invalid(egui::accesskit::Invalid::True);
            n.set_description(error.as_str());
        });
    }
    typed.changed |= response.changed();
    typed.entered |= response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    typed.fields.push(response);
}

/// The accessible name of a field: its label and unit.
fn named(label: &str, unit: &str) -> String {
    if unit.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({unit})")
    }
}

fn field_id(at: usize, part: usize) -> egui::Id {
    egui::Id::unique(("panel_field", at, part))
}

/// A row of X, Y and Z fields.
fn triple(
    ui: &mut Ui,
    field: &mut Field,
    at: (usize, usize),
    name: &str,
    width: f32,
    typed: &mut Typed,
) {
    ui.horizontal(|ui| {
        for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
            if let Some(text) = field.texts.get_mut(at.1 + i) {
                let id = field_id(at.0, at.1 + i);
                input(ui, id, text, &format!("{name} {axis}"), width, typed);
            }
        }
    });
}

/// A numeric value: the field shows the formula while it has the keyboard and
/// the value otherwise, and `f(x)` starts a formula.
fn number(ui: &mut Ui, cx: &mut Ctx, field: &mut Field, at: usize, width: f32, typed: &mut Typed) {
    let units = cx.state.units();
    let unit = symbol(units, field.spec.unit);
    let label = field.label.clone();
    let id = field_id(at, 0);
    let focused = ui.memory(|m| m.has_focus(id));
    let mut text = match &field.formula {
        Some(formula) if focused => format!("={formula}"),
        _ => field.texts.first().cloned().unwrap_or_default(),
    };
    let before = text.clone();
    input(ui, id, &mut text, &named(&label, unit), width, typed);
    if text != before {
        field.type_in(text);
    }
    let response = typed.fields.last().cloned();
    let mut edit = false;
    let mut clear = false;
    if let Some(response) = response {
        node::context_menu(ui, &mut cx.state.focus, &response, |ui, focus| {
            let button = ui.button(tr("panel.formula.edit"));
            focus.menu_entry(&button);
            if button.clicked() {
                edit = true;
                ui.close();
            }
            if field.formula.is_some() {
                let button = ui.button(tr("panel.formula.clear"));
                focus.menu_entry(&button);
                if button.clicked() {
                    clear = true;
                    ui.close();
                }
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label(unit);
        let mark = egui::Button::selectable(field.formula.is_some(), "f(x)");
        let button = ui.add(mark);
        let name = tr_args("panel.formula.button", &[("name", &label)]);
        node::button(&button, &name);
        cx.state.focus.region(crate::a11y::Region::Panel, button.id);
        edit |= button.clicked();
    });
    if edit {
        if field.formula.is_none() {
            field.formula = Some(field.texts.first().cloned().unwrap_or_default());
        }
        ui.memory_mut(|m| m.request_focus(id));
    }
    if clear {
        field.formula = None;
        ui.memory_mut(|m| m.surrender_focus(id));
        typed.changed = true;
        typed.entered = true;
    }
}

/// The words of a choice in the string table, else as the schema has them.
fn word(value: &str) -> String {
    let key = format!("panel.choice.{value}");
    let text = mf_diag::i18n::tr(&key);
    if text == key {
        let text = value.replace('_', " ");
        let mut letters = text.chars();
        let first = letters.next().map(|c| c.to_uppercase().collect::<String>());
        first.unwrap_or_default() + letters.as_str()
    } else {
        text
    }
}

fn choice(ui: &mut Ui, cx: &mut Ctx, field: &mut Field, typed: &mut Typed) {
    let held = field.texts.first().cloned().unwrap_or_default();
    let mut chosen = held.clone();
    let shown = egui::ComboBox::from_id_salt(("panel_choice", &field.spec.name))
        .selected_text(word(&held))
        .show_ui(ui, |ui| {
            for value in &field.spec.choices {
                ui.selectable_value(&mut chosen, value.clone(), word(value));
            }
        });
    let name = tr_args(
        "panel.ref.field",
        &[("name", &field.label), ("value", &word(&held))],
    );
    node::edit(&shown.response, |n| n.set_label(name.as_str()));
    cx.state
        .focus
        .region(crate::a11y::Region::Panel, shown.response.id);
    typed.fields.push(shown.response);
    if chosen != held {
        field.texts = vec![chosen];
        typed.changed = true;
        typed.entered = true;
    }
}

pub(super) fn rows(
    ui: &mut Ui,
    cx: &mut Ctx,
    panel: &mut FeaturePanel,
    at: usize,
    typed: &mut Typed,
) {
    let units = cx.state.units();
    let panel_width = cx.look.s.panel_width;
    let narrow = panel_width / 5.0;
    if let Some(kind) = panel.fields[at].reference() {
        ui.label(&panel.fields[at].label);
        reference(ui, cx, panel, at, kind, typed);
        return;
    }
    // A failure that names the parameter marks its field too.
    let blamed = panel.error.clone().filter(|_| panel.blames(at));
    let field = &mut panel.fields[at];
    typed.outline = egui::Stroke::new(cx.look.s.line * 2.0, cx.look.c.error);
    let unreadable = field.json(units).err().filter(|_| field.formula.is_none());
    typed.invalid = unreadable.or(blamed);
    let label = field.label.clone();
    let length = symbol(units, UnitKind::Length);
    match field.spec.ty {
        ValueType::Transform => {
            for (start, key, unit) in [
                (0, "panel.origin", length),
                (3, "panel.z_direction", ""),
                (6, "panel.x_direction", ""),
            ] {
                let name = tr(key);
                ui.label(&name);
                triple(ui, field, (at, start), &named(&name, unit), narrow, typed);
                ui.label(unit);
                ui.end_row();
            }
        }
        ValueType::Point | ValueType::Vector => {
            ui.label(&label);
            let unit = if field.spec.ty == ValueType::Point {
                length
            } else {
                ""
            };
            triple(ui, field, (at, 0), &named(&label, unit), narrow, typed);
            ui.label(unit);
            ui.end_row();
        }
        ValueType::Bool => {
            ui.label(&label);
            let mut on = field.texts.first().is_some_and(|t| t == "true");
            let check = ui.checkbox(&mut on, "");
            node::edit(&check, |n| n.set_label(label.as_str()));
            if check.changed() {
                field.texts = vec![on.to_string()];
                typed.changed = true;
            }
            typed.fields.push(check);
            ui.label("");
            ui.end_row();
        }
        _ if field.numeric() => {
            ui.label(&label);
            number(ui, cx, field, at, narrow * 2.0, typed);
            ui.end_row();
        }
        ValueType::Text if !field.spec.choices.is_empty() => {
            ui.label(&label);
            choice(ui, cx, field, typed);
            ui.label("");
            ui.end_row();
        }
        ty => {
            ui.label(&label);
            let width = if ty == ValueType::Profile {
                panel_width * 0.6
            } else {
                narrow * 2.0
            };
            let unit = if ty == ValueType::Profile {
                length
            } else {
                symbol(units, field.spec.unit)
            };
            if let Some(text) = field.texts.first_mut() {
                input(
                    ui,
                    field_id(at, 0),
                    text,
                    &named(&label, unit),
                    width,
                    typed,
                );
            }
            ui.label(unit);
            ui.end_row();
            if ty == ValueType::Elements {
                ui.label("");
                let hint = egui::RichText::new(tr("panel.loops.hint")).color(cx.look.c.text_dim);
                ui.vertical(|ui| {
                    ui.set_max_width(panel_width * 0.55);
                    ui.add(egui::Label::new(hint).wrap());
                });
                ui.end_row();
            }
        }
    }
}
