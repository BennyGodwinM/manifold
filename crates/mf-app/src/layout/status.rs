//! Prompt line and status items.

use egui::{Align, Layout, Ui};
use mf_session::Mode;

use super::Ctx;
use crate::pick::{self, Filter};
use crate::strings::{tr, tr_args};

/// The selection filter, as buttons; drawn right to left.
fn filter(ui: &mut Ui, cx: &mut Ctx) {
    let words = ["features", "vertices", "edges", "faces"];
    let parts_only = pick::sub_elements_unavailable(cx.state);
    for ((setting, command), word) in Filter::KEYS.into_iter().rev().zip(words) {
        let on = cx.state.flag(setting);
        let usable = !(parts_only && Filter::is_sub_element(setting));
        let text = tr(&format!("pick.filter.{word}"));
        let button = ui.add_enabled(usable, egui::Button::selectable(on, text.clone()).small());
        crate::a11y::node::button(&button, &text);
        crate::a11y::node::edit(&button, |n| n.set_toggled(on.into()));
        if usable {
            cx.state
                .focus
                .region(crate::a11y::Region::Viewport, button.id);
        }
        let button = button
            .on_hover_text(tr(&format!("cmd.{command}.tooltip")))
            .on_disabled_hover_text(tr("pick.filter.products"));
        if button.clicked() {
            cx.invoke(command);
        }
    }
}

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
            filter(ui, cx);
            ui.separator();
            // The element under the pointer or the keyboard, by name.
            if let Some(element) = cx.state.picks.hover.clone() {
                let name = crate::pick::label(cx.state, &element);
                crate::a11y::node::announce(&ui.label(egui::RichText::new(name).strong()));
                ui.separator();
            }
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
