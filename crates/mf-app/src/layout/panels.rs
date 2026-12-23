//! The help window.

use egui::{Align2, Grid, ScrollArea, Window};

use super::Ctx;
use crate::a11y::{self, Overlay};
use crate::strings::tr;

pub fn help(ctx: &egui::Context, cx: &mut Ctx) {
    let mut open = cx.state.help_open;
    let mut close = false;
    Window::new(tr("ui.help.title"))
        .id(egui::Id::unique("help"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            a11y::trap(ui);
            ui.label(tr("ui.help.intro"));
            ui.label(tr("ui.help.tree"));
            ui.label(tr("ui.help.keys"));
            ui.separator();
            let height = ctx.content_rect().height() / 2.0;
            let list = ScrollArea::vertical().max_height(height).show(ui, |ui| {
                a11y::scroll_by_page(ui, height);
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
            a11y::name_scroll_bars(ui, list.id);
            ui.separator();
            let button = ui.button(tr("ui.close"));
            cx.state.focus.initial(Overlay::Help, &button);
            close = button.clicked();
        });
    cx.state.help_open = open && !close;
}
