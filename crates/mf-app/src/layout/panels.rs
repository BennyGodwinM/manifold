//! The help window.

use egui::{Align2, Grid, Window};

use super::Ctx;
use crate::strings::tr;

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
