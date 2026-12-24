//! Preferences: generated from the settings registry, plus key bindings.

mod keys;

use egui::{Align, Align2, ComboBox, DragValue, Layout, ScrollArea, TextEdit, Ui, Window};
use mf_cmd::{SettingDef, SettingKind, SettingValue, Settings};

use crate::a11y::{self, Group, Overlay, node};
use crate::layout::Ctx;
use crate::strings::{tr, tr_args};
use crate::theme::Look;
use mf_cmd::value::{format_color, parse_color};

/// Id of the page of key bindings, a category like those of the settings.
const KEY_PAGE: &str = "Key bindings";

#[derive(Default)]
pub struct Preferences {
    page: String,
    filter: String,
    keys: keys::Editor,
    error: Option<String>,
}

impl Preferences {
    #[cfg(test)]
    pub fn open_page(&mut self, page: &str) {
        self.page = page.to_owned();
        self.filter.clear();
    }

    #[cfg(test)]
    pub fn search(&mut self, text: &str) {
        self.filter = text.to_owned();
    }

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
        // Room for the title bar as well, when the window is small or the
        // interface scale large.
        let frame = egui::vec2(4.0 * look.s.margin, 4.0 * look.s.margin + look.s.button);
        let size = egui::vec2(look.s.prefs_width, look.s.prefs_height).min(screen.size() - frame);
        let mut open = true;
        Window::new(tr("ui.prefs.title"))
            .id(egui::Id::unique("preferences"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                a11y::trap(ui);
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
                .hint_text(tr("ui.prefs.search"))
                .align(Align2::LEFT_CENTER)
                .min_size(egui::vec2(0.0, look.s.button))
                .desired_width(look.s.panel_width);
            let search = ui.add(search);
            node::edit(&search, |n| n.set_label(tr("ui.prefs.search")));
            cx.state.focus.initial(Overlay::Preferences, &search);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr("ui.prefs.reset_all")).clicked() {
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
                // Scrolls when the window is too short for every page, as at
                // large interface scales.
                let list = ScrollArea::vertical()
                    .id_salt("prefs_pages")
                    .max_height(height)
                    .show(ui, |ui| {
                        let pages = categories.iter().map(String::as_str).chain([KEY_PAGE]);
                        for page in pages {
                            let active = self.filter.is_empty() && self.page == page;
                            let title = if page == KEY_PAGE {
                                tr("ui.prefs.keys")
                            } else {
                                tr(&format!("category.{page}"))
                            };
                            let entry = ui.selectable_label(active, title);
                            node::tab(&entry, active);
                            cx.state.focus.member(Group::Pages, entry.id);
                            if active {
                                let line = egui::Stroke::new(look.s.line * 2.0, look.c.accent);
                                ui.painter()
                                    .vline(entry.rect.left(), entry.rect.y_range(), line);
                            }
                            if entry.clicked() {
                                self.page = page.to_owned();
                                self.filter.clear();
                            }
                        }
                    });
                a11y::name_scroll_bars(ui, list.id);
            });
            ui.separator();
            ui.vertical(|ui| {
                let list = ScrollArea::vertical()
                    .id_salt((&self.page, self.filter.is_empty()))
                    .auto_shrink(false)
                    .max_height(height)
                    .show(ui, |ui| self.rows(ui, cx));
                a11y::name_scroll_bars(ui, list.id);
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
                    format!("{} {} {}", d.id, translated(d), note(d, true))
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
                ui.label(translated(def));
                let note = note(def, show_category);
                if !note.is_empty() {
                    let text = egui::RichText::new(note).small().color(look.c.text_dim);
                    ui.add(egui::Label::new(text).wrap());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(look.s.margin);
                let modified = settings.is_modified(&def.id);
                let reset = ui.add_enabled(modified, egui::Button::new(tr("ui.prefs.reset")));
                let name = translated(def);
                let label = tr_args("ui.a11y.reset", &[("name", &name)]);
                node::edit(&reset, |n| n.set_label(label));
                if reset.clicked() {
                    self.error = settings.reset(&def.id).err().map(|e| e.to_string());
                }
                if let Some(value) = editor(ui, settings, def, &look) {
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

fn translated(def: &SettingDef) -> String {
    tr(&format!("setting.{}.label", def.id))
}

/// The description under a row, led by the category in search results.
fn note(def: &SettingDef, with_category: bool) -> String {
    let mut parts = Vec::new();
    if with_category {
        parts.push(tr(&format!("category.{}", def.category)));
    }
    if !def.description.is_empty() {
        parts.push(tr(&format!("setting.{}.desc", def.id)));
    }
    parts.join(" · ")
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
fn editor(ui: &mut Ui, settings: &Settings, def: &SettingDef, look: &Look) -> Option<SettingValue> {
    let current = settings.get(&def.id)?.clone();
    let mut value = current.clone();
    let label = translated(def);
    let name = |response: &egui::Response| node::edit(response, |n| n.set_label(label.as_str()));
    match (&mut value, &def.kind) {
        (SettingValue::Bool(v), _) => name(&ui.checkbox(v, "")),
        (SettingValue::Int(v), SettingKind::Int { min, max }) => {
            let range = min.unwrap_or(i64::MIN)..=max.unwrap_or(i64::MAX);
            name(&ui.add(DragValue::new(v).range(range)));
        }
        (SettingValue::Float(v), SettingKind::Float { min, max }) => {
            let range = min.unwrap_or(f64::MIN)..=max.unwrap_or(f64::MAX);
            name(&ui.add(DragValue::new(v).range(range).speed(0.1)));
        }
        (SettingValue::Text(v), _) => name(&ui.text_edit_singleline(v)),
        (SettingValue::Color(c), _) => colour(ui, c, &label, look),
        (SettingValue::Choice(v), SettingKind::Choice { choices }) => {
            let combo = ComboBox::from_id_salt(&def.id)
                .selected_text(tr(&format!("choice.{v}")))
                .show_ui(ui, |ui| {
                    for choice in choices {
                        let text = tr(&format!("choice.{choice}"));
                        ui.selectable_value(v, choice.clone(), text);
                    }
                });
            name(&combo.response);
        }
        _ => {}
    }
    (value != current).then_some(value)
}

/// A swatch with a picker, and the value as text for the keyboard.
fn colour(ui: &mut Ui, value: &mut [u8; 4], label: &str, look: &Look) {
    let id = ui.scope_id().with(("hex", label));
    let held = ui.data(|d| d.get_temp::<String>(id));
    let mut text = held.unwrap_or_else(|| format_color(*value));
    let field = ui.add(TextEdit::singleline(&mut text).desired_width(look.s.action_width * 1.3));
    let hex = tr_args("ui.a11y.colour_hex", &[("name", label)]);
    node::edit(&field, |n| n.set_label(hex));
    if field.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        if field.lost_focus()
            && let Some(parsed) = parse_color(&text)
        {
            *value = parsed;
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    let swatch = ui.color_edit_button_srgba_unmultiplied(value);
    let picker = tr_args("ui.a11y.colour_picker", &[("name", label)]);
    node::edit(&swatch, |n| n.set_label(picker));
}
