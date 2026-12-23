//! Prompt line, status items and the axis triad.

use egui::{Align, Layout, Pos2, Rect, Stroke, Ui, Vec2};

use super::Ctx;
use crate::theme::Look;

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
    let selected = format!("{} selected", cx.state.tree.selection().len());
    ui.horizontal_centered(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dim = |t: String| egui::RichText::new(t).color(look.c.text_dim);
            ui.label(dim(units));
            ui.separator();
            ui.label(dim(selected));
            if cx.state.recording {
                ui.separator();
                ui.label(egui::RichText::new("REC").color(look.c.error).strong());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(&cx.state.prompt).truncate());
            });
        });
    });
}

/// Placeholder orientation triad in the bottom-right corner of the viewport.
pub fn triad(ui: &Ui, look: &Look, viewport: Rect) {
    let length = look.s.triad;
    let origin = viewport.right_bottom() - Vec2::splat(look.s.margin + length);
    let painter = ui.painter_at(viewport);
    let tips = [
        Vec2::new(0.87, 0.5),
        Vec2::new(0.71, -0.5),
        Vec2::new(0.0, -1.0),
    ];
    for ((tip, color), name) in tips.into_iter().zip(look.c.axis).zip(["x", "y", "z"]) {
        let end: Pos2 = origin + tip * length * 0.8;
        painter.line_segment([origin, end], Stroke::new(look.s.icon_stroke * 1.5, color));
        painter.text(
            origin + tip * length,
            egui::Align2::CENTER_CENTER,
            name,
            look.font(look.s.text_small),
            color,
        );
    }
    painter.circle_filled(origin, look.s.icon_stroke * 1.5, look.c.text_dim);
}
