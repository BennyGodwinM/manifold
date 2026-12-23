//! The application: start-up, the frame loop and saving the configuration.

mod appearance;
mod setup;

use std::path::PathBuf;

use egui::{CentralPanel, Panel, ViewportCommand};
use mf_cmd::Args;
use serde_json::Value;

use crate::commands::Registry;
use crate::files::recent::Recent;
use crate::files::{BrowserDialogs, FileDialogs, NativeDialogs};
use crate::layout::{self, Ctx, Widgets};
use crate::shot::Shot;
use crate::state::{AppState, Invocation};
use crate::strings::tr_args;
use crate::theme::Look;
use crate::viewport::ViewportHost;
use crate::{input, prefs};

pub use setup::run;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("start-up: {0}")]
    Setup(String),
    #[error("window: {0}")]
    Window(#[from] eframe::Error),
    #[error("screenshot: {0}")]
    Shot(String),
}

struct App {
    state: AppState,
    registry: Registry,
    viewport: Box<dyn ViewportHost>,
    widgets: Widgets,
    prefs: prefs::Preferences,
    log_viewer: layout::log_viewer::LogViewer,
    native: NativeDialogs,
    browser: BrowserDialogs,
    look: Option<Look>,
    font: Option<String>,
    config_dir: Option<PathBuf>,
    saved: (u64, u64),
    startup: Vec<String>,
    shot: Option<Shot>,
    size: Option<egui::Vec2>,
}

impl App {
    fn new(
        state: AppState,
        registry: Registry,
        viewport: Box<dyn ViewportHost>,
        config_dir: Option<PathBuf>,
    ) -> Self {
        let limit = state.config.settings.get_int("files.recent_max");
        let limit = usize::try_from(limit.unwrap_or_default()).unwrap_or_default();
        Self {
            saved: state.config.revision(),
            browser: BrowserDialogs::new(Recent::load(config_dir.as_deref(), limit)),
            native: NativeDialogs::default(),
            state,
            registry,
            viewport,
            widgets: Widgets::default(),
            prefs: prefs::Preferences::default(),
            log_viewer: Default::default(),
            look: None,
            font: None,
            config_dir,
            startup: Vec::new(),
            shot: None,
            size: None,
        }
    }

    fn execute(&mut self, id: &str, args: &Args) {
        log::info!("command {id}");
        if let Err(err) = self.registry.execute(id, &mut self.state, args) {
            log::warn!("{id}: {err}");
            self.state.prompt = tr_args("ui.error.command", &[("error", &err.to_string())]);
        }
        let mut recorder = self.registry.recorder();
        if self.state.recording && !recorder.is_on() {
            recorder.clear();
            recorder.start();
        } else if !self.state.recording && recorder.is_on() {
            recorder.stop();
        }
    }

    fn save_if_changed(&mut self, ctx: &egui::Context) {
        let revision = self.state.config.revision();
        // Screenshot runs never write; wait until a drag has finished.
        if self.shot.is_some() || revision == self.saved || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if let Some(dir) = &self.config_dir
            && let Err(err) = self.state.config.save(dir)
        {
            log::error!("{err}");
            self.state.prompt = tr_args("ui.error.settings_save", &[("error", &err.to_string())]);
        }
        self.saved = revision;
    }

    /// Start a file dialog a command asked for, and pass on its answer.
    fn dialogs(&mut self, ctx: &egui::Context, parent: Option<&eframe::Frame>) {
        let look = self.look.unwrap_or_default();
        if let Some(kind) = self.state.dialog.take() {
            let native = self.state.flag("files.native_dialogs") && self.shot.is_none();
            let start = self.state.open_file.as_deref().and_then(|p| p.parent());
            if native {
                self.native.request(kind, start);
            } else {
                self.browser.request(kind, start);
            }
        }
        let result = self
            .native
            .poll(ctx, &look, parent)
            .or_else(|| self.browser.poll(ctx, &look, parent));
        if let Some(result) = result
            && let Some(path) = result.path
        {
            let value = Value::from(path.display().to_string());
            let args = Args::from([("path".to_owned(), value)]);
            self.execute(result.kind.command(), &args);
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.look
            .map_or(visuals.panel_fill, |l| l.c.background)
            .to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.draw(ui, Some(frame));
    }
}

impl App {
    /// One frame; separate from the eframe callback so tests can drive it.
    fn draw(&mut self, ui: &mut egui::Ui, parent: Option<&eframe::Frame>) {
        let ctx = ui.ctx().clone();
        if let Some(shot) = &mut self.shot {
            shot.frame(&ctx, self.size, self.viewport.ready());
        }
        self.apply_appearance(&ctx);
        for id in std::mem::take(&mut self.startup) {
            self.execute(&id, &Args::new());
        }

        let mut queue: Vec<Invocation> = Vec::new();
        if !self.prefs.capturing() {
            for id in input::pressed_commands(&ctx, &self.state.config.keys) {
                queue.push((id, Args::new()));
            }
        }
        if std::mem::take(&mut self.state.focus_search) {
            ctx.memory_mut(|m| m.request_focus(layout::top_bar::Search::id()));
        }
        let look = self.look.unwrap_or_default();
        let mut cx = Ctx {
            look: &look,
            registry: &self.registry,
            state: &mut self.state,
            queue: &mut queue,
        };
        let bar = |height: f32| {
            Panel::top(("bar", height.to_bits()))
                .exact_size(height)
                .show_separator_line(false)
        };
        bar(look.s.topbar).frame(look.bar_frame()).show(ui, |ui| {
            layout::top_bar::top(ui, &mut cx, &mut self.widgets.search)
        });
        Panel::top("tabs")
            .exact_size(look.s.tabbar)
            .show_separator_line(false)
            .frame(look.bar_frame())
            .show(ui, |ui| layout::top_bar::tabs(ui, &mut cx));
        Panel::bottom("status")
            .exact_size(look.s.statusbar)
            .show_separator_line(false)
            .frame(look.bar_frame())
            .show(ui, |ui| layout::status::bar(ui, &mut cx));
        CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let rect = ui.max_rect();
                self.viewport.ui(ui, rect, &mut cx);
                let action_bar = layout::action_bar::show(ui.ctx(), &mut cx, rect);
                let covered = action_bar.map_or(0.0, |bar| rect.bottom() - bar.top());
                if covered != cx.state.view.covered {
                    cx.state.view.covered = covered;
                    ui.ctx().request_repaint();
                }
                if cx.state.flag("tree.visible") {
                    layout::tree::show(ui, &mut cx, &mut self.widgets.tree, rect, action_bar);
                }
            });
        layout::panels::show(&ctx, &mut cx);
        layout::panels::help(&ctx, &mut cx);
        self.log_viewer.show(&ctx, &mut cx);
        layout::crash_dialog::show(&ctx, &mut cx, self.config_dir.as_deref());
        self.prefs.show(&ctx, &mut cx);

        if !queue.is_empty() {
            // The effects show in the next frame.
            ctx.request_repaint();
        }
        for (id, args) in queue {
            self.execute(&id, &args);
        }
        self.dialogs(&ctx, parent);
        if self.state.quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.save_if_changed(&ctx);
    }
}

#[cfg(test)]
mod tests;
