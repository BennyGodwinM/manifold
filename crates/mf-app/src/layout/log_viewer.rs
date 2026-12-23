//! Recent log lines with a level filter.

use egui::{Align2, ComboBox, ScrollArea, Window};
use log::LevelFilter;
use mf_diag::logging::LogHandle;

use super::Ctx;
use crate::a11y::{self, Overlay};
use crate::strings::{tr, tr_args};

pub struct LogViewer {
    pub level: LevelFilter,
    /// `None` without a log file.
    pub log: Option<LogHandle>,
}

impl Default for LogViewer {
    fn default() -> Self {
        Self {
            level: LevelFilter::Info,
            log: None,
        }
    }
}

/// True if a line (`time LEVEL target message`) passes the filter.
pub fn passes(line: &str, filter: LevelFilter) -> bool {
    line.split_whitespace()
        .nth(1)
        .and_then(|word| word.parse::<log::Level>().ok())
        .is_none_or(|level| level <= filter)
}

impl LogViewer {
    pub fn show(&mut self, ctx: &egui::Context, cx: &mut Ctx) {
        if !cx.state.log_open {
            return;
        }
        let look = *cx.look;
        let lines = self.log.as_ref().map_or_else(Vec::new, |log| {
            let limit = cx
                .state
                .config
                .settings
                .get_int("log.viewer_lines")
                .unwrap_or_default();
            log.recent(usize::try_from(limit).unwrap_or_default())
        });
        let mut open = true;
        let mut close = false;
        Window::new(tr("ui.log.title"))
            .id(egui::Id::unique("log_viewer"))
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                a11y::trap(ui);
                ui.set_width(look.s.log_width.min(ctx.content_rect().width()));
                ui.horizontal(|ui| {
                    let caption = ui.label(tr("ui.log.level")).id;
                    let combo = ComboBox::from_id_salt("log_level")
                        .selected_text(self.level.as_str())
                        .show_ui(ui, |ui| {
                            for level in LevelFilter::iter().skip(1) {
                                ui.selectable_value(&mut self.level, level, level.as_str());
                            }
                        });
                    combo.response.clone().labelled_by(caption);
                    a11y::node::edit(&combo.response, |n| n.set_label(tr("ui.log.level")));
                    cx.state.focus.initial(Overlay::Log, &combo.response);
                    if let Some(log) = &self.log {
                        let path = log.path().display().to_string();
                        ui.label(
                            egui::RichText::new(tr_args("ui.log.file", &[("path", &path)]))
                                .small()
                                .color(look.c.text_dim),
                        );
                    }
                });
                ui.separator();
                let list = ScrollArea::both()
                    .auto_shrink(false)
                    .max_height(look.s.log_height.min(ctx.content_rect().height() / 2.0))
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        a11y::scroll_by_page(ui, look.s.log_height / 2.0);
                        let mut shown = 0;
                        for line in lines.iter().filter(|l| passes(l, self.level)) {
                            ui.add(
                                egui::Label::new(egui::RichText::new(line).monospace()).extend(),
                            );
                            shown += 1;
                        }
                        if shown == 0 {
                            ui.label(tr("ui.log.empty"));
                        }
                    });
                a11y::name_scroll_bars(ui, list.id);
                ui.separator();
                if ui.button(tr("ui.close")).clicked() {
                    close = true;
                }
            });
        cx.state.log_open = open && !close;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_keeps_the_level_and_above() {
        let warn = "2026-01-01T00:00:00Z WARN mf app broke";
        let debug = "2026-01-01T00:00:00Z DEBUG mf app detail";
        assert!(passes(warn, LevelFilter::Warn));
        assert!(!passes(warn, LevelFilter::Error));
        assert!(!passes(debug, LevelFilter::Info));
        assert!(passes("no level here", LevelFilter::Error));
    }
}
