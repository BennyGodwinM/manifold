//! The application: start-up, the frame loop and saving the configuration.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{CentralPanel, FontData, FontDefinitions, FontFamily, Panel, ViewportCommand};
use mf_cmd::{Args, UserConfig};

use crate::cli::Options;
use crate::commands::{self, Registry};
use crate::layout::{self, Ctx, Widgets};
use crate::shot::{Outcome, Shot};
use crate::state::{AppState, Invocation};
use crate::theme::Look;
use crate::viewport::{Placeholder, ViewportHost};
use crate::{branding, defaults, input, platform, prefs};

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
    look: Option<Look>,
    font: Option<String>,
    config_dir: Option<PathBuf>,
    saved: (u64, u64),
    startup: Vec<String>,
    shot: Option<Shot>,
    size: Option<egui::Vec2>,
}

fn load_config(dir: Option<&PathBuf>) -> Result<(UserConfig, Option<String>), AppError> {
    let setup = |e: &dyn std::fmt::Display| AppError::Setup(e.to_string());
    let settings = defaults::settings().map_err(|e| setup(&e))?;
    let mut keys = mf_cmd::KeyBindings::new();
    for (command, shortcut) in defaults::SHORTCUTS {
        keys.set_default(command, shortcut).map_err(|e| setup(&e))?;
    }
    let mut config = UserConfig::new(settings, keys, defaults::action_bar());
    let Some(dir) = dir else {
        return Ok((config, None));
    };
    let notice = match config.load(dir) {
        Ok(warnings) => {
            warnings.iter().for_each(|w| log::warn!("{w}"));
            warnings.first().cloned()
        }
        Err(err) => {
            // Keep the unreadable file so that saving does not destroy it.
            let file = dir.join(mf_cmd::config::FILE_NAME);
            let backup = file.with_extension("json.bad");
            let kept = std::fs::copy(&file, &backup);
            let text = match kept {
                Ok(_) => format!("Settings unreadable, copied to {}", backup.display()),
                Err(_) => format!("Settings unreadable: {err}"),
            };
            eprintln!("manifold: {text} ({err})");
            Some(text)
        }
    };
    Ok((config, notice))
}

pub fn run(options: Options) -> Result<(), AppError> {
    let dir = options.config.clone().or_else(platform::config_dir);
    let (config, notice) = load_config(dir.as_ref())?;
    let registry =
        commands::registry(&config.layout).map_err(|e| AppError::Setup(e.to_string()))?;
    let saved = config.revision();
    let mut state = AppState::new(config);
    state.theme_override = options.theme.clone();
    state.open_file = options.open.clone();
    if let Some(notice) = notice {
        state.prompt = notice;
    }

    let size = options.size.map(|(w, h)| egui::vec2(w, h));
    let mut window = egui::ViewportBuilder::default()
        .with_title(branding::PRODUCT)
        .with_inner_size(size.unwrap_or_else(|| {
            let get = |key: &str| state.config.settings.get_float(key).unwrap_or_default() as f32;
            egui::vec2(get("window.width"), get("window.height"))
        }));
    if let Some(png) = branding::ICON_PNG {
        match image::load_from_memory(png) {
            Ok(icon) => {
                let icon = icon.into_rgba8();
                let (width, height) = icon.dimensions();
                window = window.with_icon(egui::IconData {
                    rgba: icon.into_raw(),
                    width,
                    height,
                });
            }
            Err(e) => log::warn!("window icon: {e}"),
        }
    }

    let outcome = Outcome::default();
    let shot = options
        .shot
        .map(|path| Shot::new(path, Arc::clone(&outcome)));
    let app = App {
        state,
        registry,
        viewport: Box::new(Placeholder::default()),
        widgets: Widgets::default(),
        prefs: prefs::Preferences::default(),
        look: None,
        font: None,
        config_dir: dir,
        saved,
        startup: options.run,
        shot,
        size,
    };
    let shooting = app.shot.is_some();
    eframe::run_native(
        branding::PRODUCT,
        eframe::NativeOptions {
            viewport: window,
            ..Default::default()
        },
        Box::new(move |_| Ok(Box::new(app))),
    )?;
    if shooting {
        let result = outcome.lock().ok().and_then(|mut o| o.take());
        return result
            .unwrap_or_else(|| Err("the window closed before the picture".to_owned()))
            .map_err(AppError::Shot);
    }
    Ok(())
}

impl App {
    fn execute(&mut self, id: &str, args: &Args) {
        if let Err(err) = self.registry.execute(id, &mut self.state, args) {
            log::warn!("{id}: {err}");
            self.state.prompt = err.to_string();
        }
        let mut recorder = self.registry.recorder();
        if self.state.recording && !recorder.is_on() {
            recorder.clear();
            recorder.start();
        } else if !self.state.recording && recorder.is_on() {
            recorder.stop();
        }
    }

    fn apply_appearance(&mut self, ctx: &egui::Context) {
        let settings = &self.state.config.settings;
        let chosen = settings.get_str("ui.font_path").unwrap_or_default();
        let font = if chosen.is_empty() {
            platform::system_font().map_or_else(String::new, |p| p.display().to_string())
        } else {
            chosen.to_owned()
        };
        if self.font.as_ref() != Some(&font) {
            install_font(ctx, &font);
            self.font = Some(font);
        }
        if self.shot.is_none() {
            let scale = settings.get_float("ui.scale").unwrap_or(1.0) as f32;
            if (ctx.zoom_factor() - scale).abs() > f32::EPSILON {
                ctx.set_zoom_factor(scale);
            }
        }
        let look = Look::from_settings(settings, self.state.theme());
        if self.look != Some(look) {
            look.apply(ctx, self.shot.is_none());
            self.viewport.set_look(&look);
            self.look = Some(look);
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
            self.state.prompt = format!("Settings not saved: {err}");
        }
        self.saved = revision;
    }
}

fn install_font(ctx: &egui::Context, path: &str) {
    let mut fonts = FontDefinitions::default();
    if !path.is_empty() {
        match std::fs::read(path) {
            // A damaged file would make egui fail later, so check the header.
            Ok(data) if is_font(&data) => {
                let name = "interface".to_owned();
                fonts
                    .font_data
                    .insert(name.clone(), Arc::new(FontData::from_owned(data)));
                if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
                    family.insert(0, name);
                }
            }
            Ok(_) => log::warn!("{path} is not a TrueType or OpenType font"),
            Err(e) => log::warn!("{path}: {e}"),
        }
    }
    ctx.set_fonts(fonts);
}

fn is_font(data: &[u8]) -> bool {
    matches!(
        data.get(..4),
        Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf")
    )
}

impl eframe::App for App {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.look
            .map_or(visuals.panel_fill, |l| l.c.background)
            .to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    /// One frame; separate from the eframe callback so tests can drive it.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(shot) = &mut self.shot {
            shot.frame(&ctx, self.size);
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
                self.viewport.ui(ui, rect);
                layout::status::triad(ui, &look, rect);
                let action_bar = layout::action_bar::show(ui.ctx(), &mut cx, rect);
                if cx.state.flag("tree.visible") {
                    layout::tree::show(ui, &mut cx, &mut self.widgets.tree, rect, action_bar);
                }
            });
        layout::panels::show(&ctx, &mut cx);
        layout::panels::help(&ctx, &mut cx);
        self.prefs.show(&ctx, &mut cx);

        for (id, args) in queue {
            self.execute(&id, &args);
        }
        if self.state.quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.save_if_changed(&ctx);
    }
}

#[cfg(test)]
mod tests;
