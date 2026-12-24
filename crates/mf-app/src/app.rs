//! The application: the frame loop, running commands and saving the
//! configuration.

mod appearance;
mod bench;
pub(crate) mod demo;
mod lifecycle;
mod setup;
mod startup;

use std::path::PathBuf;
use std::time::Instant;

use egui::{CentralPanel, Panel, ViewportCommand};
use mf_cmd::Args;

use crate::commands::Registry;
use crate::files::recent::Recent;
use crate::files::{BrowserDialogs, NativeDialogs, Purpose};
use crate::layout::{self, Ctx, Widgets};
use crate::script::Step;
use crate::shot::Shot;
use crate::state::{AppState, Invocation, session_options};
use crate::strings::tr_args;
use crate::theme::Look;
use crate::viewport::ViewportHost;
use crate::{a11y, input, panel, prefs};

pub use setup::{load_config, run};

/// The unit of the frame timings.
const MS_PER_S: f64 = 1e3;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{}", tr_args("app.error.setup", &[("reason", .0)]))]
    Setup(String),
    #[error("{}", tr_args("app.error.window", &[("reason", &.0.to_string())]))]
    Window(#[from] eframe::Error),
    #[error("{}", tr_args("app.error.shot", &[("reason", .0)]))]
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
    /// What the open file dialog is for.
    purpose: Option<Purpose>,
    look: Option<Look>,
    font: Option<String>,
    config_dir: Option<PathBuf>,
    saved: (u64, u64),
    startup: Vec<Step>,
    /// Why a start-up step failed.
    failure: Option<String>,
    frames: u32,
    shot: Option<Shot>,
    bench: Option<bench::Bench>,
    size: Option<egui::Vec2>,
    title: String,
    closed: bool,
    /// Where the action bar was, for the tree to keep clear of.
    bar_rect: Option<egui::Rect>,
    /// Where the 3-D view was drawn last.
    viewport_rect: Option<egui::Rect>,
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
            purpose: None,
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
            failure: None,
            frames: 0,
            shot: None,
            bench: None,
            size: None,
            title: String::new(),
            closed: false,
            bar_rect: None,
            viewport_rect: None,
        }
    }

    /// Runs one command; a failure is shown and logged, and returned.
    fn execute(&mut self, id: &str, args: &Args) -> Result<(), String> {
        log::info!("command {id} {}", serde_json::json!(args));
        if matches!(id, "doc.save" | "doc.save_as" | "app.confirm_save") {
            let width = self.state.config.settings.get_int("files.thumbnail_px");
            let width = u32::try_from(width.unwrap_or(0)).unwrap_or(0);
            self.state.thumbnail = self.viewport.capture(width);
        }
        let result = self
            .registry
            .execute(id, &mut self.state, args)
            .map_err(|e| e.to_string());
        self.state.thumbnail = None;
        if let Err(error) = &result {
            log::warn!("{id} {}: {error}", serde_json::json!(args));
            let text = tr_args("ui.error.command", &[("error", error)]);
            self.state.prompt.clone_from(&text);
            // What a panel cannot take is said in the panel.
            match &mut self.state.panel {
                Some(panel) if id.starts_with("panel.") => panel.error = Some(error.clone()),
                _ => self.state.notify_error(text),
            }
        }
        self.state.journals.update(&self.state.session);
        result
    }

    fn save_if_changed(&mut self, ctx: &egui::Context) {
        let revision = self.state.config.revision();
        if revision == self.saved {
            return;
        }
        // Screenshot and timing runs never write; wait until a drag has finished.
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        *self.state.session.options_mut() =
            session_options(&self.state.config, self.config_dir.as_deref());
        if !self.unattended()
            && let Some(dir) = &self.config_dir
            && let Err(err) = self.state.config.save(dir)
        {
            log::error!("{err}");
            self.state.prompt = tr_args("ui.error.settings_save", &[("error", &err.to_string())]);
        }
        self.saved = revision;
    }

    /// A picture or timing run, which asks nothing and leaves nothing behind.
    fn unattended(&self) -> bool {
        self.shot.is_some() || self.bench.is_some()
    }

    fn window_title(&mut self, ctx: &egui::Context) {
        let title = layout::top_bar::title(&self.state);
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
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
        self.state.frame_times.full_ms = frame.info().cpu_usage.map(|s| f64::from(s) * MS_PER_S);
        self.draw(ui, Some(frame));
    }
}

impl App {
    /// One frame; separate from the eframe callback so tests can drive it.
    fn draw(&mut self, ui: &mut egui::Ui, parent: Option<&eframe::Frame>) {
        let start = Instant::now();
        let ctx = ui.ctx().clone();
        self.frames = self.frames.saturating_add(1);
        self.bench(&ctx);
        if let Some(shot) = &mut self.shot {
            let ready = self.viewport.ready()
                && self.startup.is_empty()
                && self.state.design_wait.is_none();
            shot.frame(&ctx, self.size, ready);
        }
        self.apply_appearance(&ctx);

        let mut queue: Vec<Invocation> = Vec::new();
        let capturing = self.prefs.capturing();
        // Escape that closes a menu or the search list does nothing else.
        let escape_taken = egui::Popup::is_any_open(&ctx)
            || self.state.focus.search_open
            || self.state.tree.renaming.is_some();
        let browsing = self.browser.is_open();
        a11y::begin(&ctx, &mut self.state, &mut queue, browsing, capturing);
        if !capturing {
            for id in input::pressed_commands(&ctx, &self.state.config.keys) {
                if !(escape_taken && id == "edit.deselect") {
                    queue.push((id, Args::new()));
                }
            }
        }
        // After the focus keys, so that start-up commands act on a drawn window.
        self.run_startup(&ctx);
        if std::mem::take(&mut self.state.focus_search) {
            ctx.memory_mut(|m| m.request_focus(layout::top_bar::Search::id()));
        }
        let look = self.look.unwrap_or_default();
        self.design_mode(&ctx);
        self.state.refresh();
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
                self.viewport_rect = Some(rect);
                self.viewport.ui(ui, rect, &mut cx);
                // The tree comes before the action bar in the Tab order.
                if cx.state.flag("tree.visible") {
                    layout::tree::show(ui, &mut cx, rect, self.bar_rect);
                }
                let action_bar = layout::action_bar::show(ui.ctx(), &mut cx, rect);
                if action_bar != self.bar_rect {
                    self.bar_rect = action_bar;
                    ui.ctx().request_repaint();
                }
                let covered = action_bar.map_or(0.0, |bar| rect.bottom() - bar.top());
                if covered != cx.state.view.covered {
                    cx.state.view.covered = covered;
                    ui.ctx().request_repaint();
                }
            });
        panel::view::show(&ctx, &mut cx);
        if let Some(area) = self.viewport_rect {
            crate::sketcher::field_bar(&ctx, &mut cx, area);
        }
        crate::sketcher::windows(&ctx, &mut cx);
        layout::properties::show(&ctx, &mut cx);
        layout::panels::help(&ctx, &mut cx);
        self.log_viewer.show(&ctx, &mut cx);
        layout::crash_dialog::show(&ctx, &mut cx, self.config_dir.as_deref());
        layout::dialogs::show(&ctx, &mut cx);
        self.prefs.show(&ctx, &mut cx);
        crate::knowledge::dialog::show(&ctx, &mut cx);
        layout::notify::show(&ctx, &mut cx);

        if !queue.is_empty() {
            // The effects show in the next frame.
            ctx.request_repaint();
        }
        for (id, args) in queue {
            let _ = self.execute(&id, &args);
        }
        crate::panel::resume(&mut self.state);
        let before = ctx.memory(|m| m.focused());
        self.dialogs(&ctx, parent);
        if self.browser.is_open() {
            self.state.focus.opened(a11y::Overlay::Browser, before);
        }
        for &row in &self.browser.rows {
            self.state.focus.member(a11y::Group::Files, row);
        }
        a11y::end(&ctx, &mut self.state, &look);
        self.closing(&ctx);
        self.autosave(&ctx);
        self.window_title(&ctx);
        self.save_if_changed(&ctx);
        self.state.frame_times.finish(start);
    }
}

#[cfg(test)]
mod tests;
