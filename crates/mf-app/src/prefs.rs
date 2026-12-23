//! Preferences: generated from the settings registry, plus key bindings.

mod keys;

use egui::{Align, Align2, ComboBox, DragValue, Layout, ScrollArea, TextEdit, Ui, Window};
use mf_cmd::{SettingDef, SettingKind, SettingValue, Settings};

use crate::layout::Ctx;

const KEY_PAGE: &str = "Key bindings";

#[derive(Default)]
pub struct Preferences {
    page: String,
    filter: String,
    keys: keys::Editor,
    error: Option<String>,
}

impl Preferences {
    /// True while a key press is being recorded for a binding.
    pub fn capturing(&self) -> bool {
        self.keys.capturing()
    }

    pub fn show(&mut self, ctx: &egui::Context, cx: &mut Ctx) {
        if !cx.state.prefs_open {
            self.keys.cancel();
            return;
        }
        let look = *cx.look;
        let screen = ctx.content_rect();
        let size = egui::vec2(look.s.prefs_width, look.s.prefs_height)
            .min(screen.size() - egui::Vec2::splat(4.0 * look.s.margin));
        let mut open = true;
        Window::new("Preferences")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(size.x);
                ui.set_height(size.y);
                self.contents(ui, cx);
            });
        cx.state.prefs_open = open;
    }

    fn contents(&mut self, ui: &mut Ui, cx: &mut Ctx) {
        let look = *cx.look;
        let categories = categories(&cx.state.config.settings);
        if self.page.is_empty() {
            self.page = categories.first().cloned().unwrap_or_default();
        }
        ui.horizontal(|ui| {
            let search = TextEdit::singleline(&mut self.filter)
                .hint_text("Search settings and commands")
                .align(Align2::LEFT_CENTER)
                .min_size(egui::vec2(0.0, look.s.button))
                .desired_width(look.s.panel_width);
            ui.add(search);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Reset all").clicked() {
                    cx.state.config.settings.reset_all();
                    cx.state.config.keys.reset_all();
                    self.error = None;
                }
            });
        });
        if let Some(error) = &self.error {
            ui.colored_label(look.c.error, error);
        }
        ui.separator();
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.set_height(height);
            ui.vertical(|ui| {
                ui.set_width(look.s.panel_width / 2.0);
                let pages = categories.iter().map(String::as_str).chain([KEY_PAGE]);
                for page in pages {
                    let active = self.filter.is_empty() && self.page == page;
                    if ui.selectable_label(active, page).clicked() {
                        self.page = page.to_owned();
                        self.filter.clear();
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ScrollArea::vertical()
                    .id_salt((&self.page, self.filter.is_empty()))
                    .auto_shrink(false)
                    .max_height(height)
                    .show(ui, |ui| self.rows(ui, cx));
            });
        });
    }

    fn rows(&mut self, ui: &mut Ui, cx: &mut Ctx) {
        let filter = self.filter.trim().to_lowercase();
        if filter.is_empty() && self.page == KEY_PAGE {
            self.keys.show(ui, cx, "");
            return;
        }
        let defs: Vec<SettingDef> = cx
            .state
            .config
            .settings
            .defs()
            .iter()
            .filter(|d| {
                if filter.is_empty() {
                    d.category == self.page
                } else {
                    format!("{} {} {} {}", d.id, d.label, d.category, d.description)
                        .to_lowercase()
                        .contains(&filter)
                }
            })
            .cloned()
            .collect();
        for def in &defs {
            self.row(ui, cx, def, !filter.is_empty());
        }
        if !filter.is_empty() {
            self.keys.show(ui, cx, &filter);
        }
    }

    fn row(&mut self, ui: &mut Ui, cx: &mut Ctx, def: &SettingDef, show_category: bool) {
        let look = *cx.look;
        let settings = &mut cx.state.config.settings;
        ui.horizontal(|ui| {
            ui.set_min_height(look.s.button);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() / 2.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(&def.label);
                let mut note = def.description.clone();
                if show_category {
                    note = format!("{} · {note}", def.category);
                }
                if !note.is_empty() {
                    let text = egui::RichText::new(note.trim_end_matches(" · "))
                        .small()
                        .color(look.c.text_dim);
                    ui.add(egui::Label::new(text).wrap());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(look.s.margin);
                let modified = settings.is_modified(&def.id);
                let reset = ui.add_enabled(modified, egui::Button::new("Reset"));
                if reset.clicked() {
                    self.error = settings.reset(&def.id).err().map(|e| e.to_string());
                }
                if let Some(value) = editor(ui, settings, def) {
                    self.error = settings.set(&def.id, value).err().map(|e| e.to_string());
                    if def.id == "ui.theme" {
                        cx.state.theme_override = None;
                    }
                }
            });
        });
        ui.separator();
    }
}

fn categories(settings: &Settings) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for def in settings.defs() {
        if !out.contains(&def.category) {
            out.push(def.category.clone());
        }
    }
    out
}

/// The widget for one setting; returns the new value if it was changed.
fn editor(ui: &mut Ui, settings: &Settings, def: &SettingDef) -> Option<SettingValue> {
    let current = settings.get(&def.id)?.clone();
    let mut value = current.clone();
    match (&mut value, &def.kind) {
        (SettingValue::Bool(v), _) => {
            ui.checkbox(v, "");
        }
        (SettingValue::Int(v), SettingKind::Int { min, max }) => {
            let range = min.unwrap_or(i64::MIN)..=max.unwrap_or(i64::MAX);
            ui.add(DragValue::new(v).range(range));
        }
        (SettingValue::Float(v), SettingKind::Float { min, max }) => {
            let range = min.unwrap_or(f64::MIN)..=max.unwrap_or(f64::MAX);
            ui.add(DragValue::new(v).range(range).speed(0.1));
        }
        (SettingValue::Text(v), _) => {
            ui.text_edit_singleline(v);
        }
        (SettingValue::Color(c), _) => {
            ui.color_edit_button_srgba_unmultiplied(c);
            ui.monospace(mf_cmd::value::format_color(*c));
        }
        (SettingValue::Choice(v), SettingKind::Choice { choices }) => {
            ComboBox::from_id_salt(&def.id)
                .selected_text(v.clone())
                .show_ui(ui, |ui| {
                    for choice in choices {
                        ui.selectable_value(v, choice.clone(), choice);
                    }
                });
        }
        _ => {}
    }
    (value != current).then_some(value)
}
