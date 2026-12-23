//! Prompt line and status items.

use egui::{Align, Layout, Ui};

use super::Ctx;
use crate::strings::{tr, tr_args};

pub fn bar(ui: &mut Ui, cx: &mut Ctx) {
    let look = *cx.look;
    let rect = ui.max_rect();
    ui.painter()
        .hline(rect.x_range(), rect.top(), look.border());
    let settings = &cx.state.config.settings;
    let units = format!(
        "{} · {}",
        settings.get_str("units.length").unwrap_or_default(),
        settings.get_str("units.angle").unwrap_or_default()
    );
    let count = cx.state.tree.selection().len() + cx.state.scene.selected_count();
    let selected = tr_args("ui.status.selected", &[("count", &count.to_string())]);
    ui.horizontal_centered(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dim = |t: String| egui::RichText::new(t).color(look.c.text_dim);
            ui.label(dim(units));
            ui.separator();
            ui.label(dim(selected));
            if cx.state.recording {
                ui.separator();
                ui.label(
                    egui::RichText::new(tr("ui.status.recording"))
                        .color(look.c.error)
                        .strong(),
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(&cx.state.prompt).truncate());
            });
        });
    });
}
