//! Floating command panels (parameters with OK / Cancel / Preview) and help.

use egui::{Align, Align2, ComboBox, DragValue, Grid, Layout, Window};
use mf_cmd::Args;
use serde_json::Value;

use super::Ctx;
use crate::strings::tr;

#[derive(Debug, Clone)]
pub enum Kind {
    Number { value: f64, unit: String },
    Choice { index: usize, options: Vec<String> },
    Toggle(bool),
}

#[derive(Debug, Clone)]
pub struct Field {
    /// Argument name passed to the command.
    pub name: String,
    pub label: String,
    pub kind: Kind,
}

impl Field {
    fn new(name: &str, label: &str, kind: Kind) -> Self {
        Self {
            name: name.to_owned(),
            label: label.to_owned(),
            kind,
        }
    }

    pub fn number(name: &str, label: &str, value: f64, unit: &str) -> Self {
        let unit = unit.to_owned();
        Self::new(name, label, Kind::Number { value, unit })
    }

    pub fn choice(name: &str, label: &str, options: &[&str]) -> Self {
        let options = options.iter().map(|o| (*o).to_owned()).collect();
        Self::new(name, label, Kind::Choice { index: 0, options })
    }

    pub fn toggle(name: &str, label: &str, value: bool) -> Self {
        Self::new(name, label, Kind::Toggle(value))
    }

    fn value(&self) -> Value {
        match &self.kind {
            Kind::Number { value, .. } => Value::from(*value),
            Kind::Choice { index, options } => Value::from(options.get(*index).cloned()),
            Kind::Toggle(on) => Value::from(*on),
        }
    }
}

/// A reusable parameter dialog. OK runs `command` with the fields as
/// arguments; Preview does the same with `preview: true` and stays open.
#[derive(Debug, Clone)]
pub struct CommandPanel {
    pub command: String,
    pub title: String,
    pub fields: Vec<Field>,
}

impl CommandPanel {
    pub fn new(command: &str, title: &str, fields: Vec<Field>) -> Self {
        Self {
            command: command.to_owned(),
            title: title.to_owned(),
            fields,
        }
    }

    pub fn args(&self) -> Args {
        self.fields
            .iter()
            .map(|f| (f.name.clone(), f.value()))
            .collect()
    }
}

enum Action {
    Ok,
    Cancel,
    Preview,
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    let look = *cx.look;
    let Some(panel) = &mut cx.state.panel else {
        return;
    };
    let mut action = None;
    let mut open = true;
    Window::new(&panel.title)
        .id(egui::Id::unique("command_panel"))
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
            ui.set_width(look.s.panel_width);
            Grid::new("fields").num_columns(2).show(ui, |ui| {
                for field in &mut panel.fields {
                    ui.label(&field.label);
                    match &mut field.kind {
                        Kind::Number { value, unit } => {
                            let drag = DragValue::new(value).speed(0.5).suffix(format!(" {unit}"));
                            ui.add(drag);
                        }
                        Kind::Choice { index, options } => {
                            ComboBox::from_id_salt(&field.name).show_index(
                                ui,
                                index,
                                options.len(),
                                |i| {
                                    options
                                        .get(i)
                                        .map(|o| tr(&format!("choice.{o}")))
                                        .unwrap_or_default()
                                },
                            );
                        }
                        Kind::Toggle(on) => {
                            ui.checkbox(on, "");
                        }
                    }
                    ui.end_row();
                }
            });
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.button(tr("ui.preview")).clicked() {
                    action = Some(Action::Preview);
                }
                if ui.button(tr("ui.cancel")).clicked() {
                    action = Some(Action::Cancel);
                }
                if ui.button(tr("ui.ok")).clicked() {
                    action = Some(Action::Ok);
                }
            });
        });
    if !open {
        action = Some(Action::Cancel);
    }
    let Some(action) = action else {
        return;
    };
    let mut args = panel.args();
    let command = panel.command.clone();
    match action {
        Action::Ok => {
            cx.queue.push((command, args));
            cx.state.panel = None;
        }
        Action::Preview => {
            args.insert("preview".to_owned(), Value::from(true));
            cx.queue.push((command, args));
        }
        Action::Cancel => cx.state.panel = None,
    }
}

pub fn help(ctx: &egui::Context, cx: &mut Ctx) {
    let mut open = cx.state.help_open;
    Window::new(tr("ui.help.title"))
        .id(egui::Id::unique("help"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(tr("ui.help.intro"));
            ui.label(tr("ui.help.tree"));
            ui.separator();
            Grid::new("shortcuts")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (command, shortcut) in cx.state.config.keys.iter() {
                        if let Some(meta) = cx.registry.meta(command) {
                            ui.label(&meta.label);
                            ui.label(shortcut.to_string());
                            ui.end_row();
                        }
                    }
                });
        });
    cx.state.help_open = open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_become_arguments() {
        let panel = CommandPanel::new(
            "c",
            "T",
            vec![
                Field::number("length", "L", 2.0, "mm"),
                Field::choice("type", "T", &["a", "b"]),
                Field::toggle("on", "O", true),
            ],
        );
        let args = panel.args();
        assert_eq!(args["length"], 2.0);
        assert_eq!(args["type"], "a");
        assert_eq!(args["on"], true);
    }
}
