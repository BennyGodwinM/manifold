//! The key-bindings editor.

use egui::{Align, Event, Key, Layout, Ui};

use crate::a11y::node;
use crate::input::shortcut_of;
use crate::layout::Ctx;
use crate::strings::{tr, tr_args};

#[derive(Default)]
pub struct Editor {
    /// Command waiting for a key press.
    waiting: Option<String>,
}

impl Editor {
    pub fn capturing(&self) -> bool {
        self.waiting.is_some()
    }

    pub fn cancel(&mut self) {
        self.waiting = None;
    }

    fn capture(&mut self, ui: &Ui, cx: &mut Ctx) {
        let Some(command) = &self.waiting else {
            return;
        };
        let press = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                Event::Cut => Some((Key::X, egui::Modifiers::COMMAND)),
                Event::Copy => Some((Key::C, egui::Modifiers::COMMAND)),
                Event::Paste(_) => Some((Key::V, egui::Modifiers::COMMAND)),
                _ => None,
            })
        });
        let Some((key, modifiers)) = press else {
            return;
        };
        // The key is the answer; it does nothing else.
        ui.input_mut(|i| i.consume_key(modifiers, key));
        if key != Key::Escape {
            let text = shortcut_of(key, modifiers).to_string();
            if let Err(e) = cx.state.config.keys.bind(command, &text) {
                cx.state.prompt = tr_args("ui.error.binding", &[("error", &e.to_string())]);
            }
        }
        self.waiting = None;
    }

    /// List the commands whose label or id contains `filter`.
    pub fn show(&mut self, ui: &mut Ui, cx: &mut Ctx, filter: &str) {
        let look = *cx.look;
        self.capture(ui, cx);
        let conflicts = cx.state.config.keys.conflicts();
        for meta in cx.registry.list() {
            let haystack = format!("{} {}", meta.label, meta.id).to_lowercase();
            if !haystack.contains(filter) {
                continue;
            }
            let shortcut = cx.state.config.keys.shortcut(&meta.id);
            let text = shortcut.map_or_else(|| tr("ui.prefs.no_key"), ToString::to_string);
            let clash = conflicts
                .iter()
                .find(|(_, ids)| ids.contains(&meta.id))
                .map(|(_, ids)| tr_args("ui.prefs.clash", &[("commands", &ids.join(", "))]));
            ui.horizontal(|ui| {
                ui.set_min_height(look.s.button);
                ui.label(&meta.label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(look.s.margin);
                    let named = |response: &egui::Response, key: &str| {
                        let name = tr_args(key, &[("name", &meta.label)]);
                        node::edit(response, |n| n.set_label(name));
                    };
                    let reset = ui.button(tr("ui.prefs.reset"));
                    named(&reset, "ui.a11y.reset_key");
                    if reset.clicked() {
                        cx.state.config.keys.reset(&meta.id);
                    }
                    let clear = ui.button(tr("ui.prefs.clear"));
                    named(&clear, "ui.a11y.clear_key");
                    if clear.clicked() {
                        cx.state.config.keys.unbind(&meta.id);
                    }
                    let waiting = self.waiting.as_deref() == Some(meta.id.as_str());
                    let caption = if waiting {
                        tr("ui.prefs.press")
                    } else {
                        text.clone()
                    };
                    let spoken = tr_args(
                        "ui.a11y.key_for",
                        &[("name", &meta.label), ("key", &caption)],
                    );
                    let mut button = egui::RichText::new(caption);
                    if clash.is_some() {
                        button = button.color(look.c.error);
                    }
                    let response = ui.add(
                        egui::Button::new(button)
                            .selected(waiting)
                            .min_size(egui::vec2(look.s.panel_width / 2.0, 0.0)),
                    );
                    node::edit(&response, |n| n.set_label(spoken));
                    if response.clicked() {
                        self.waiting = Some(meta.id.clone());
                    }
                });
            });
            if let Some(clash) = clash {
                ui.colored_label(look.c.error, clash);
            }
            ui.separator();
        }
    }
}
