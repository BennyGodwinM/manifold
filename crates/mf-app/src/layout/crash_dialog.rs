//! Tells the user that the previous run crashed and where the report is.

use egui::{Align2, Window};

use super::Ctx;
use crate::diag;
use crate::strings::{tr, tr_args};

pub fn show(ctx: &egui::Context, cx: &mut Ctx, config: Option<&std::path::Path>) {
    let Some(notice) = cx.state.crash.as_ref() else {
        return;
    };
    let look = *cx.look;
    let mut open = true;
    let mut close = false;
    Window::new(tr("ui.crash.title"))
        .id(egui::Id::unique("crash_notice"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            crate::a11y::trap(ui);
            ui.set_width(look.s.dialog_width.min(ctx.content_rect().width()));
            match &notice.report {
                Some(report) => {
                    ui.label(tr_args("ui.crash.intro", &[("time", &report.timestamp)]));
                    ui.add(egui::Label::new(&report.message).wrap());
                    if let Some(location) = &report.location {
                        ui.label(egui::RichText::new(location).color(look.c.text_dim));
                    }
                }
                None => {
                    ui.label(tr("ui.crash.unreadable"));
                }
            }
            let path = notice.path.display().to_string();
            ui.add(egui::Label::new(tr_args("ui.crash.path", &[("path", &path)])).wrap());
            ui.separator();
            let button = ui.button(tr("ui.close"));
            cx.state.focus.initial(crate::a11y::Overlay::Crash, &button);
            close = button.clicked();
        });
    if close || !open {
        if let Some(dir) = config {
            diag::mark_seen(dir, &notice.path);
        }
        cx.state.crash = None;
    }
}
