//! The frame-statistics box in the top-right corner of the viewport.

use egui::{Align2, Rect, Ui, Vec2};
use mf_render::FrameStats;

use crate::perf::FrameTimes;
use crate::strings::tr_args;
use crate::theme::Look;

pub fn stats(
    ui: &Ui,
    look: &Look,
    viewport: Rect,
    stats: FrameStats,
    times: FrameTimes,
    renders: u64,
) {
    let ms = |v: f64| format!("{v:.2}");
    let full = times.full_ms.map_or_else(|| "-".to_owned(), ms);
    let text = [
        tr_args("ui.stats.full", &[("ms", &full)]),
        tr_args("ui.stats.ui", &[("ms", &ms(times.ui_ms))]),
        tr_args("ui.stats.frame", &[("ms", &ms(stats.cpu_ms))]),
        tr_args(
            "ui.stats.draws",
            &[("count", &stats.draw_calls.to_string())],
        ),
        tr_args(
            "ui.stats.instances",
            &[
                ("drawn", &stats.instances_drawn.to_string()),
                ("total", &stats.instances_total.to_string()),
            ],
        ),
        tr_args(
            "ui.stats.triangles",
            &[("count", &stats.triangles_drawn.to_string())],
        ),
        tr_args("ui.stats.renders", &[("count", &renders.to_string())]),
    ]
    .join("\n");
    let painter = ui.painter_at(viewport);
    let galley = painter.layout_no_wrap(text, look.font(look.s.text_small), look.c.text);
    let at = viewport.right_top() + Vec2::new(-look.s.margin, look.s.margin);
    let pad = Vec2::splat(look.s.gap);
    let back = Align2::RIGHT_TOP.anchor_size(at, galley.size() + pad * 2.0);
    painter.rect(
        back,
        look.radius(),
        look.c.panel,
        look.border(),
        egui::StrokeKind::Inside,
    );
    painter.galley(back.min + pad, galley, look.c.text);
}
