//! The window that creates or changes one user parameter.

use egui::{Align, Align2, Grid, Key, Layout, TextEdit, Window};
use mf_cmd::Args;
use mf_feat::UnitKind;
use serde_json::{Value, json};

use crate::a11y::{Overlay, Region, node};
use crate::doc::run::run;
use crate::doc::units::{parse, symbol};
use crate::layout::Ctx;
use crate::state::AppState;
use crate::strings::{tr, tr_args};

pub const TYPES: [&str; 10] = [
    "length", "angle", "real", "integer", "boolean", "string", "mass", "area", "volume", "density",
];

#[derive(Default)]
pub struct Dialog {
    /// The parameter being changed; `None` for a new one.
    editing: Option<String>,
    name: String,
    kind: usize,
    text: String,
    /// The text as opened, to leave an untouched value alone.
    initial: String,
    error: Option<String>,
    focus: bool,
}

fn parameters(s: &mut AppState) -> Vec<Value> {
    let report = s.session.execute("param.list", &Args::new());
    let list = report.ok().and_then(|r| r.data.as_array().cloned());
    list.unwrap_or_default()
}

fn unit_of(kind: &str) -> UnitKind {
    match kind {
        "length" => UnitKind::Length,
        "angle" => UnitKind::Angle,
        _ => UnitKind::None,
    }
}

/// A new parameter with a free name.
pub fn new(s: &mut AppState) -> Result<(), String> {
    if s.session.active().is_none() {
        return Err(tr("ui.error.no_document"));
    }
    crate::panel::cancel(s);
    let taken = parameters(s);
    let base = tr("knowledge.default_name");
    let name = (1..)
        .map(|n| format!("{base}.{n}"))
        .find(|name| !taken.iter().any(|p| p["name"] == name.as_str()))
        .unwrap_or(base);
    s.knowledge = Some(Dialog {
        name,
        text: "0".to_owned(),
        focus: true,
        ..Dialog::default()
    });
    Ok(())
}

pub fn edit(s: &mut AppState, name: &str) -> Result<(), String> {
    crate::panel::cancel(s);
    let units = s.units();
    let found = parameters(s).into_iter().find(|p| p["name"] == name);
    let found = found.ok_or_else(|| tr_args("knowledge.error.gone", &[("name", name)]))?;
    let kind = TYPES.iter().position(|t| found["type"] == *t).unwrap_or(2);
    let text = match (found["formula"].as_str(), &found["value"]) {
        (Some(formula), _) => format!("={formula}"),
        (None, Value::String(text)) => text.clone(),
        (None, Value::Bool(on)) => on.to_string(),
        (None, value) => {
            let unit = unit_of(TYPES[kind]);
            let number = value.as_f64().unwrap_or_default();
            match unit {
                UnitKind::None => value.to_string(),
                unit => crate::doc::units::show(units, unit, number),
            }
        }
    };
    s.knowledge = Some(Dialog {
        editing: Some(name.to_owned()),
        name: name.to_owned(),
        kind,
        initial: text.clone(),
        text,
        error: None,
        focus: true,
    });
    Ok(())
}

/// The value a literal text stands for, in internal units.
fn literal(s: &AppState, kind: &str, text: &str) -> Value {
    let text = text.trim();
    let number = match kind {
        "length" | "angle" => parse(s.units(), unit_of(kind), text).map(|v| json!(v)),
        "integer" => text.parse::<i64>().ok().map(|v| json!(v)),
        "boolean" => text.parse::<bool>().ok().map(|v| json!(v)),
        "string" => None,
        _ => text.parse::<f64>().ok().map(|v| json!(v)),
    };
    // What is not understood here is for the session to judge.
    number.unwrap_or_else(|| json!(text))
}

/// Applies the dialog as one undo step.
fn commit(s: &mut AppState, dialog: &Dialog) -> Result<(), String> {
    let kind = TYPES[dialog.kind];
    let name = dialog.name.trim().to_owned();
    let formula = dialog.text.trim().strip_prefix('=').map(str::to_owned);
    let mut args = Args::from([("name".to_owned(), json!(name))]);
    let value = |args: &mut Args| match &formula {
        Some(formula) => args.insert("formula".to_owned(), json!(formula)),
        None => args.insert("value".to_owned(), literal(s, kind, &dialog.text)),
    };
    let Some(old) = &dialog.editing else {
        args.insert("type".to_owned(), json!(kind));
        value(&mut args);
        return run(s, "param.create", &args).map(drop);
    };
    let changed = dialog.text != dialog.initial;
    if changed {
        value(&mut args);
    }
    let mut steps = Vec::new();
    if *old != name {
        let rename = Args::from([
            ("name".to_owned(), json!(old)),
            ("to".to_owned(), json!(name)),
        ]);
        steps.push(("param.rename", rename));
    }
    if changed {
        if dialog.initial.starts_with('=') && formula.is_none() {
            let clear = Args::from([("name".to_owned(), json!(name))]);
            steps.push(("param.clear_formula", clear));
        }
        steps.push(("param.set", args));
    }
    let format = s.session.number_format();
    let text = |e: mf_session::SessionError| e.msg().render(&format);
    s.session.begin_preview().map_err(text)?;
    for (id, args) in &steps {
        if let Err(e) = s.session.execute(id, args) {
            s.session.cancel_preview().map_err(text)?;
            s.refresh_all();
            return Err(e.to_string());
        }
    }
    s.session
        .commit_preview_as_one_step("edit parameter")
        .map_err(text)?;
    // Only what was kept goes into a macro.
    for (id, args) in &steps {
        crate::doc::run::record(s, id, args);
    }
    s.refresh_all();
    Ok(())
}

pub fn ok(s: &mut AppState) {
    let Some(mut dialog) = s.knowledge.take() else {
        return;
    };
    if let Err(e) = commit(s, &dialog) {
        dialog.error = Some(e);
        s.knowledge = Some(dialog);
    }
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    let look = *cx.look;
    let units = cx.state.units();
    let Some(mut dialog) = cx.state.knowledge.take() else {
        return;
    };
    let title = match &dialog.editing {
        Some(name) => tr_args("panel.title", &[("name", name)]),
        None => tr("knowledge.new_title"),
    };
    let mut command = None;
    let mut open = true;
    Window::new(&title)
        .id(egui::Id::unique("parameter_dialog"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            let mut fields = Vec::new();
            let width = look.s.panel_width * 0.7;
            let height = ui.spacing().interact_size.y;
            Grid::new("parameter").num_columns(3).show(ui, |ui| {
                let label = tr("knowledge.name");
                ui.label(&label);
                let name = ui.add_sized([width, height], TextEdit::singleline(&mut dialog.name));
                node::edit(&name, |n| n.set_label(label.as_str()));
                fields.push(name);
                ui.end_row();

                let label = tr("knowledge.type");
                ui.label(&label);
                let shown = tr(&format!("knowledge.type.{}", TYPES[dialog.kind]));
                ui.add_enabled_ui(dialog.editing.is_none(), |ui| {
                    let combo = egui::ComboBox::from_id_salt("parameter_type")
                        .selected_text(&shown)
                        .show_ui(ui, |ui| {
                            for (i, t) in TYPES.iter().enumerate() {
                                let text = tr(&format!("knowledge.type.{t}"));
                                ui.selectable_value(&mut dialog.kind, i, text);
                            }
                        });
                    let name = tr_args("panel.ref.field", &[("name", &label), ("value", &shown)]);
                    node::edit(&combo.response, |n| n.set_label(name.as_str()));
                    fields.push(combo.response);
                });
                ui.end_row();

                let label = tr("knowledge.value");
                ui.label(&label);
                let unit = symbol(units, unit_of(TYPES[dialog.kind]));
                let value = ui.add_sized([width, height], TextEdit::singleline(&mut dialog.text));
                node::edit(&value, |n| n.set_label(label.as_str()));
                fields.push(value);
                ui.label(unit);
                ui.end_row();
            });
            ui.set_max_width(look.s.panel_width);
            ui.label(egui::RichText::new(tr("knowledge.hint")).color(look.c.text_dim));
            if let Some(error) = &dialog.error {
                let text = egui::RichText::new(error).color(look.c.error);
                node::announce(&ui.add(egui::Label::new(text).wrap()));
            }
            let entered =
                fields.iter().any(|f| f.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
            if entered {
                command = Some("knowledge.ok");
            }
            if let Some(first) = fields.first() {
                if std::mem::take(&mut dialog.focus) {
                    first.request_focus();
                }
                cx.state.focus.initial(Overlay::Panel, first);
                cx.state.focus.entry(Region::Panel, first.id);
            }
            for field in &fields {
                cx.state.focus.region(Region::Panel, field.id);
            }
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                for (key, id) in [("ui.cancel", "knowledge.cancel"), ("ui.ok", "knowledge.ok")] {
                    let button = ui.button(tr(key));
                    cx.state.focus.region(Region::Panel, button.id);
                    if button.clicked() {
                        command = Some(id);
                    }
                }
            });
        });
    if !open {
        command = Some("knowledge.cancel");
    }
    node::title_bar(
        ctx,
        &mut cx.state.focus,
        egui::Id::unique("parameter_dialog"),
        &title,
        look.s.button,
    );
    cx.state.knowledge = Some(dialog);
    if let Some(command) = command {
        cx.invoke(command);
    }
}
