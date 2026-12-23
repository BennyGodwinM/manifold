//! The window of the built-in file browser.

use std::path::{Path, PathBuf};

use egui::{Align, Align2, Key, Layout, ScrollArea, TextEdit, Ui, Window};

use super::browser::{Browser, Outcome};
use super::recent::Recent;
use super::{DialogKind, DialogResult, FileDialogs};
use crate::a11y::node;
use crate::icons;
use crate::strings::{tr, tr_args};
use crate::theme::Look;

#[derive(Debug, Default)]
pub struct BrowserDialogs {
    pub(super) open: Option<Browser>,
    confirm: Option<PathBuf>,
    recent: Recent,
    /// Put the cursor in the file name once.
    focus: bool,
    /// The rows of the list, for the arrow keys.
    pub rows: Vec<egui::Id>,
}

impl BrowserDialogs {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn new(recent: Recent) -> Self {
        Self {
            open: None,
            confirm: None,
            recent,
            focus: false,
            rows: Vec::new(),
        }
    }
}

impl FileDialogs for BrowserDialogs {
    fn request(&mut self, kind: DialogKind, start: Option<&Path>) {
        let start = start
            .map(Path::to_path_buf)
            .or_else(|| self.recent.folders.first().cloned())
            .filter(|p| p.is_dir())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        self.confirm = None;
        self.focus = true;
        self.open = Some(Browser::new(kind, &start));
    }

    fn poll(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        _parent: Option<&eframe::Frame>,
    ) -> Option<DialogResult> {
        let browser = self.open.as_mut()?;
        let kind = browser.kind;
        let title = match kind {
            DialogKind::Open => tr("ui.files.open"),
            DialogKind::Save => tr("ui.files.save"),
        };
        let mut open = true;
        let mut done: Option<Option<PathBuf>> = None;
        let confirm = &mut self.confirm;
        let recent = &self.recent;
        let focus = &mut self.focus;
        let rows = &mut self.rows;
        rows.clear();
        // A menu that is open takes Escape for itself.
        let menu_open = egui::Popup::is_any_open(ctx);
        Window::new(title)
            .id(egui::Id::unique("file_browser"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                crate::a11y::trap(ui);
                ui.set_width(look.s.browser_width.min(ctx.content_rect().width()));
                if let Some(path) = confirm.clone() {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.label(tr_args("ui.files.overwrite", &[("name", &name)]));
                    ui.horizontal(|ui| {
                        if ui.button(tr("ui.files.replace")).clicked() {
                            done = Some(Some(path.clone()));
                        }
                        let keep = ui.button(tr("ui.files.keep"));
                        // The choice that loses nothing starts with the keyboard.
                        if ui.memory(|m| m.focused()).is_none() {
                            keep.request_focus();
                        }
                        if keep.clicked() {
                            *confirm = None;
                            *focus = true;
                        }
                    });
                    return;
                }
                location(ui, look, browser);
                recents(ui, browser, recent);
                ui.separator();
                let mut accept = entries(ui, look, browser, rows);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("ui.files.name"));
                    let field = ui.add(
                        TextEdit::singleline(&mut browser.file_name)
                            .desired_width(look.s.browser_width / 2.0),
                    );
                    let label = tr("ui.files.name");
                    if *focus {
                        ui.ctx().request_repaint();
                    }
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::TextInput, true, label.clone())
                    });
                    if std::mem::take(focus) {
                        field.request_focus();
                    }
                    accept |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                });
                if let Some(error) = &browser.error {
                    ui.colored_label(look.c.error, error);
                }
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui.button(tr("ui.cancel")).clicked() {
                        done = Some(None);
                    }
                    let label = match kind {
                        DialogKind::Open => tr("ui.files.open"),
                        DialogKind::Save => tr("ui.files.save"),
                    };
                    accept |= ui.button(label).clicked();
                });
                if accept {
                    match browser.accept() {
                        Outcome::Stay => {}
                        Outcome::Confirm(path) => {
                            *confirm = Some(path);
                            // Let go, so that the question takes the keyboard.
                            ui.memory_mut(|m| {
                                if let Some(id) = m.focused() {
                                    m.surrender_focus(id);
                                }
                            });
                            ui.ctx().request_repaint();
                        }
                        Outcome::Chosen(path) => done = Some(Some(path)),
                    }
                }
            });
        let escape = !menu_open && ctx.input(|i| i.key_pressed(Key::Escape));
        if escape && self.confirm.is_some() {
            self.confirm = None;
            self.focus = true;
        } else if !open || escape {
            done = Some(None);
        }
        let path = done?;
        self.open = None;
        self.confirm = None;
        if let Some(folder) = path.as_deref().and_then(Path::parent) {
            self.recent.add(folder);
        }
        Some(DialogResult { kind, path })
    }
}

fn location(ui: &mut Ui, look: &Look, browser: &mut Browser) {
    ui.horizontal(|ui| {
        let up = tr("ui.files.up");
        if icons::button(ui, look, "chevron_up", &up, &up).clicked() {
            browser.up();
        }
        let field = ui.add(
            TextEdit::singleline(&mut browser.path_text)
                .hint_text(tr("ui.files.path"))
                .desired_width(look.s.browser_width - 2.0 * look.s.action_width),
        );
        node::edit(&field, |n| n.set_label(tr("ui.files.path")));
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if ui.button(tr("ui.files.go")).clicked() || entered {
            browser.go();
        }
    });
}

fn recents(ui: &mut Ui, browser: &mut Browser, recent: &Recent) {
    if recent.folders.is_empty() {
        return;
    }
    ui.menu_button(tr("ui.files.recent"), |ui| {
        for folder in &recent.folders {
            if ui.button(folder.display().to_string()).clicked() {
                browser.enter(folder);
                ui.close();
            }
        }
    });
}

/// The list; returns true on a double-clicked file.
fn entries(ui: &mut Ui, look: &Look, browser: &mut Browser, rows: &mut Vec<egui::Id>) -> bool {
    let mut chosen = None;
    let mut accept = false;
    let list = ScrollArea::vertical()
        .id_salt("file_list")
        .auto_shrink(false)
        .max_height(look.s.browser_height / 2.0)
        .show(ui, |ui| {
            if browser.entries.is_empty() {
                ui.label(tr("ui.files.empty"));
            }
            for entry in &browser.entries {
                let text = if entry.folder {
                    format!("{}{}", entry.name, std::path::MAIN_SEPARATOR)
                } else {
                    entry.name.clone()
                };
                let selected = !entry.folder && entry.name == browser.file_name;
                let response = ui.selectable_label(selected, text);
                rows.push(response.id);
                node::edit(&response, |n| {
                    n.set_role(egui::Role::ListBoxOption);
                    n.clear_toggled();
                    n.set_selected(selected);
                    if entry.folder {
                        n.set_description(tr("ui.a11y.folder"));
                    }
                });
                if response.clicked() {
                    chosen = Some(entry.clone());
                }
                accept |= response.double_clicked() && !entry.folder;
            }
        });
    crate::a11y::name_scroll_bars(ui, list.id);
    if let Some(entry) = chosen {
        browser.choose(&entry);
    }
    accept
}
