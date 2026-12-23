//! Prompt line and status items.

use egui::{Align, Layout, Ui};
use mf_session::Mode;

use super::Ctx;
use crate::strings::{tr, tr_args};

pub fn bar(ui: &mut Ui, cx: &mut Ctx) {
    let look = *cx.look;
    let rect = ui.max_rect();
    ui.painter()
        .hline(rect.x_range(), rect.top(), look.border());
    let shown = cx.state.units();
    let units = format!("{} · {}", shown.length.symbol(), shown.angle.symbol());
    let count = cx.state.selection().len();
    let loading = cx
        .state
        .session
        .active()
        .is_some_and(|d| d.mode() != Mode::Design);
    let selected = tr_args("ui.status.selected", &[("count", &count.to_string())]);
    ui.horizontal_centered(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dim = |t: String| egui::RichText::new(t).color(look.c.text_dim);
            ui.label(dim(units));
            ui.separator();
            crate::a11y::node::announce(&ui.label(dim(selected)));
            if let Some(sketch) = crate::sketcher::status(cx.state) {
                ui.separator();
                crate::a11y::node::announce(&ui.label(egui::RichText::new(sketch).strong()));
            }
            if loading {
                ui.separator();
                ui.spinner();
                ui.label(dim(tr("ui.status.loading")));
            }
            if cx.state.recording.is_some() {
                ui.separator();
                ui.label(
                    egui::RichText::new(tr("ui.status.recording"))
                        .color(look.c.error)
                        .strong(),
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let prompt = ui.add(egui::Label::new(&cx.state.prompt).truncate());
                crate::a11y::node::announce(&prompt);
            });
        });
    });
}
