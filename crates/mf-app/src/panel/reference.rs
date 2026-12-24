//! Reference rows of the feature panel: filled by picking, or for an axis by
//! choosing a line of the profile sketch.

use egui::{Key, TextEdit, Ui};
use mf_feat::{UnitKind, ValueType};
use serde_json::{Value as Json, json};

use super::widgets::Typed;
use super::{FeaturePanel, Field, RefKind};
use crate::a11y::node;
use crate::doc::units::{parse, show, symbol};
use crate::layout::Ctx;
use crate::strings::{tr, tr_args};

/// The sine below which a direction counts as one of the axes: round-off.
const ALONG_AXIS: f64 = 1e-9;
/// Ten to the decimals shown of a unit direction in a reference's words.
const DIRECTION_DIGITS: f64 = 1e4;

/// The line entities of the sketch the panel takes its profile from, each with
/// whether it is construction.
fn lines(cx: &Ctx, panel: &FeaturePanel) -> Vec<(u64, bool)> {
    let profile = panel
        .fields
        .iter()
        .find(|f| f.spec.ty == ValueType::SketchRef)
        .and_then(|f| f.value().as_u64());
    let open = cx.state.session.active();
    let node = profile.and_then(|id| open?.document().node(mf_doc::NodeId(id)));
    let stored = node.and_then(|n| n.params.value("sketch"));
    let Some(Ok(sketch)) = stored.map(mf_feat::read_sketch) else {
        return Vec::new();
    };
    let line = |g: &mf_sketch::Geometry| matches!(g, mf_sketch::Geometry::Line { .. });
    sketch
        .entities()
        .filter(|(_, e)| line(&e.geometry))
        .map(|(id, e)| (id.0, e.construction))
        .collect()
}

fn line_name(id: u64, construction: bool) -> String {
    let key = match construction {
        true => "panel.axis.construction",
        false => "panel.axis.line",
    };
    tr_args(key, &[("id", &id.to_string())])
}

/// Chooses a line of the profile sketch as the axis.
fn axis_line(ui: &mut Ui, cx: &mut Ctx, panel: &mut FeaturePanel, at: usize, typed: &mut Typed) {
    let lines = lines(cx, panel);
    if lines.is_empty() {
        return;
    }
    let held = panel.fields[at].value().as_u64();
    let mut chosen = held;
    let text = held.map_or_else(
        || tr("panel.axis.none"),
        |id| line_name(id, lines.contains(&(id, true))),
    );
    let combo = egui::ComboBox::from_id_salt("panel_axis")
        .selected_text(&text)
        .show_ui(ui, |ui| {
            for &(id, construction) in &lines {
                ui.selectable_value(&mut chosen, Some(id), line_name(id, construction));
            }
        });
    let name = tr_args("panel.axis.name", &[("value", &text)]);
    node::edit(&combo.response, |n| n.set_label(name.as_str()));
    cx.state
        .focus
        .region(crate::a11y::Region::Panel, combo.response.id);
    typed.fields.push(combo.response);
    if let Some(id) = chosen.filter(|_| chosen != held) {
        panel.fields[at].set_value(&Json::from(id));
        typed.changed = true;
        typed.entered = true;
    }
}

fn shown(cx: &Ctx, value: &Json) -> String {
    match value {
        // An axis given as a reference node.
        Json::Object(map) if !map.contains_key("name") && map.contains_key("node") => {
            shown(cx, &map["node"])
        }
        Json::Number(n) => {
            let id = n.as_u64().unwrap_or_default();
            crate::doc::node_name(&cx.state.session, mf_doc::NodeId(id))
        }
        Json::Null => tr("panel.ref.empty"),
        value => vector(value).unwrap_or_else(|| crate::pick::describe(cx.state, value)),
    }
}

/// A direction given as a vector: "X axis", or its components.
fn vector(value: &Json) -> Option<String> {
    let v: [f64; 3] = serde_json::from_value(value.clone()).ok()?;
    let length = v.iter().map(|c| c * c).sum::<f64>().sqrt();
    for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
        let along = (0..3).all(|k| k == i || v[k].abs() < ALONG_AXIS * length);
        if along && length > 0.0 {
            let key = match v[i] > 0.0 {
                true => "panel.ref.axis",
                false => "panel.ref.axis_back",
            };
            return Some(tr_args(key, &[("axis", axis)]));
        }
    }
    // Four decimals are enough to tell directions apart.
    let [x, y, z] =
        v.map(|c| ((c * DIRECTION_DIGITS).round() / DIRECTION_DIGITS + 0.0).to_string());
    Some(format!("({x}, {y}, {z})"))
}

/// The faces of a thickness list, each with its thickness.
pub(super) fn valued(value: &Json) -> Vec<(Json, f64)> {
    let mut out = Vec::new();
    for group in value.as_array().map_or(&[][..], Vec::as_slice) {
        let thickness = group["thickness"].as_f64().unwrap_or_default();
        for face in group["faces"].as_array().map_or(&[][..], Vec::as_slice) {
            out.push((face.clone(), thickness));
        }
    }
    out
}

/// The list form of [`valued`].
pub(super) fn grouped(list: &[(Json, f64)]) -> Json {
    let groups = list
        .iter()
        .map(|(face, t)| json!({ "faces": [face], "thickness": t }));
    Json::Array(groups.collect())
}

/// The references a field holds, as `{node, name}` objects or node ids.
pub(super) fn items(kind: RefKind, value: &Json) -> Vec<Json> {
    match value {
        _ if kind == RefKind::Valued => valued(value).into_iter().map(|v| v.0).collect(),
        Json::Array(list) if kind.list() => list.clone(),
        Json::Null => Vec::new(),
        one => vec![one.clone()],
    }
}

fn without(kind: RefKind, value: &Json, at: usize) -> Json {
    match kind {
        RefKind::Valued => {
            let mut list = valued(value);
            list.remove(at);
            grouped(&list)
        }
        _ if kind.list() => {
            let mut list = items(kind, value);
            list.remove(at);
            Json::Array(list)
        }
        _ => Json::Null,
    }
}

/// The thickness of one face of a thickness list, typed in its row.
fn thickness(
    ui: &mut Ui,
    cx: &mut Ctx,
    field: &mut Field,
    (at, row): (usize, usize),
    name: &str,
    typed: &mut Typed,
) {
    let units = cx.state.units();
    let mut list = valued(&field.value());
    let Some(held) = list.get(row).map(|v| v.1) else {
        return;
    };
    let id = egui::Id::unique(("panel_thickness", at, row));
    let shown = show(units, UnitKind::Length, held);
    let mut text = match ui.memory(|m| m.has_focus(id)) {
        true => ui.data(|d| d.get_temp::<String>(id)).unwrap_or(shown),
        false => shown,
    };
    let width = cx.look.s.panel_width / 5.0;
    let edit = TextEdit::singleline(&mut text).id(id);
    let response = ui.add_sized([width, ui.spacing().interact_size.y], edit);
    let unit = symbol(units, UnitKind::Length);
    let label = tr_args("panel.ref.thickness", &[("name", name), ("unit", unit)]);
    node::edit(&response, |n| n.set_label(label.as_str()));
    cx.state
        .focus
        .region(crate::a11y::Region::Panel, response.id);
    if response.changed() {
        if let Some(value) = parse(units, UnitKind::Length, &text) {
            list[row].1 = value;
            field.set_value(&grouped(&list));
            typed.changed = true;
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    }
    typed.entered |= response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ui.label(unit);
}

/// A reference in the panel's grid: a button that shows it and takes the picks,
/// then a row for each listed item and one for the actions.
pub(super) fn reference(
    ui: &mut Ui,
    cx: &mut Ctx,
    panel: &mut FeaturePanel,
    at: usize,
    kind: RefKind,
    typed: &mut Typed,
) {
    let active = panel.active == Some(at);
    let label = panel.fields[at].label.clone();
    let value = panel.fields[at].value();
    let shown_value = |cx: &Ctx, v: &Json| match v.as_u64() {
        // For an axis a bare number is a sketch line, not a node.
        Some(id) if kind == RefKind::Axis => line_name(id, false),
        _ => shown(cx, v),
    };
    let list = items(kind, &value);
    let text = match (kind.list(), list.len()) {
        (false, _) => shown_value(cx, &value),
        (true, 0) => tr("panel.ref.empty"),
        (true, n) => tr_args("panel.ref.count", &[("count", &n.to_string())]),
    };
    let button = ui.add(egui::Button::selectable(active, text.clone()).frame_when_inactive(true));
    let name = tr_args("panel.ref.field", &[("name", &label), ("value", &text)]);
    node::button(&button, &name);
    if button.clicked() {
        panel.active = Some(at);
    }
    panel.references.push((button.id, at));
    if panel.blames(at) {
        let stroke = egui::Stroke::new(cx.look.s.line * 2.0, cx.look.c.error);
        let round = cx.look.radius();
        ui.painter()
            .rect_stroke(button.rect, round, stroke, egui::StrokeKind::Outside);
    }
    if button.has_focus() {
        // The arrows choose a tree row, not another control.
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(button.id, filter));
    }
    typed.fields.push(button);
    ui.label("");
    ui.end_row();
    let mut remove = None;
    let mut remover = |ui: &mut Ui, shown: &str, i: usize, typed: &mut Typed| {
        let button = ui.small_button(tr("panel.ref.remove"));
        let name = tr_args("panel.ref.remove_name", &[("value", shown)]);
        node::button(&button, &name);
        if button.clicked() {
            remove = Some(i);
        }
        typed.fields.push(button);
    };
    if kind.list() {
        for (i, item) in list.iter().enumerate() {
            let shown = shown_value(cx, item);
            ui.label("");
            ui.horizontal(|ui| {
                ui.label(&shown);
                if kind == RefKind::Valued {
                    thickness(ui, cx, &mut panel.fields[at], (at, i), &shown, typed);
                }
                remover(ui, &shown, i, typed);
            });
            ui.label("");
            ui.end_row();
        }
    }
    let held = !kind.list() && !value.is_null();
    if held || kind == RefKind::Sketch {
        ui.label("");
        ui.horizontal(|ui| {
            if held {
                let shown = shown_value(cx, &value);
                remover(ui, &shown, 0, typed);
            }
            if kind == RefKind::Sketch {
                let button = ui.button(tr("panel.ref.new_sketch"));
                typed.fields.push(button.clone());
                if button.clicked() {
                    typed.sketch_for = Some(at);
                }
            }
        });
        ui.label("");
        ui.end_row();
    }
    if kind == RefKind::Axis {
        ui.label("");
        axis_line(ui, cx, panel, at, typed);
        ui.label("");
        ui.end_row();
    }
    if let Some(i) = remove {
        panel.fields[at].set_value(&without(kind, &value, i));
        typed.changed = true;
    }
}
