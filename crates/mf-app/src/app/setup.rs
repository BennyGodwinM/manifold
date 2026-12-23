//! Start-up: configuration, diagnostics, language and the window.

use std::path::Path;
use std::sync::Arc;

use mf_cmd::UserConfig;
use mf_diag::i18n;

use super::{App, AppError, startup};
use crate::cli::Options;
use crate::diag::{self, CrashSlot};
use crate::doc::recent;
use crate::layout::dialogs::Recoverable;
use crate::shot::{Outcome, Shot};
use crate::state::AppState;
use crate::strings::tr_args;
use crate::viewport::View3d;
use crate::viewport::gpu::Gpu;
use crate::viewport::view::Request;
use crate::{branding, commands, defaults, platform};

/// Load the settings and the language. The second value is a notice for the
/// user if the settings file was unreadable.
pub fn load_config(dir: Option<&Path>) -> Result<(UserConfig, Option<String>), AppError> {
    let setup = |e: &dyn std::fmt::Display| AppError::Setup(e.to_string());
    crate::strings::register_all();
    let settings = defaults::settings().map_err(|e| setup(&e))?;
    let mut keys = mf_cmd::KeyBindings::new();
    for (command, shortcut) in defaults::SHORTCUTS {
        keys.set_default(command, shortcut).map_err(|e| setup(&e))?;
    }
    let mut config = UserConfig::new(settings, keys, defaults::action_bar());
    let Some(dir) = dir else {
        return Ok((config, None));
    };
    let loaded = config.load(dir);
    load_language(dir, &config);
    let notice = match loaded {
        Ok(warnings) => {
            warnings.iter().for_each(|w| log::warn!("{w}"));
            warnings.first().cloned()
        }
        Err(err) => {
            // Keep the unreadable file so that saving does not destroy it.
            let file = dir.join(mf_cmd::config::FILE_NAME);
            let backup = file.with_extension("json.bad");
            let text = match std::fs::copy(&file, &backup) {
                Ok(_) => tr_args(
                    "ui.error.settings_copied",
                    &[("path", &backup.display().to_string())],
                ),
                Err(_) => tr_args(
                    "ui.error.settings_unreadable",
                    &[("error", &err.to_string())],
                ),
            };
            eprintln!("manifold: {text} ({err})");
            Some(text)
        }
    };
    Ok((config, notice))
}

fn load_language(dir: &Path, config: &UserConfig) {
    let code = config.settings.get_str("ui.language").unwrap_or_default();
    if code == i18n::ENGLISH || code.is_empty() {
        return;
    }
    let loaded = i18n::load(&dir.join("lang"), code, i18n::DEFAULT_MAX_FILE_BYTES)
        .and_then(|found| i18n::set_language(code).map(|()| found));
    match loaded {
        Ok(true) => {}
        Ok(false) => log::warn!("no language file for {code}"),
        Err(e) => log::warn!("{e}"),
    }
}

/// The window's state, with what an earlier run left behind.
fn state(options: &Options, config: UserConfig, dir: Option<&Path>) -> AppState {
    let mut state = AppState::new(config, dir.map(Path::to_path_buf));
    state.theme_override = options.theme.clone();
    state.crash = dir.and_then(diag::new_crash);
    apply_plane_style(&mut state);
    // A picture run takes what the command line says and asks nothing.
    if options.shot.is_none() && options.bench.is_none() {
        let files = recent::list(&state.config.settings);
        state.recovery = Recoverable::find(&state.session, &files);
    }
    if let Some(view) = options.view {
        state.view.request(Request::Standard(view));
    }
    state
}

/// Plane colours and size from the settings; the appearance refreshes them.
pub fn apply_plane_style(state: &mut AppState) {
    let settings = &state.config.settings;
    let theme = state.theme().to_owned();
    let color = |key: &str| {
        let rgba = settings.get_color(&defaults::color_id(&theme, key));
        rgba.unwrap_or_default().map(|v| f32::from(v) / 255.0)
    };
    let number = |key: &str| settings.get_float(key).unwrap_or_default();
    let [r, g, b, _] = color("plane");
    state.scene.style = crate::doc::planes::PlaneStyle {
        fill: [r, g, b, number("view.plane_opacity") as f32],
        line: color("plane_edge"),
        selected: color("select3d"),
        hovered: color("hover3d"),
        min_size: number("view.plane_min_size"),
        size: number("view.plane_size"),
        fit_factor: number("view.plane_fit_factor"),
    };
}

pub fn run(options: Options) -> Result<(), AppError> {
    let dir = options.config.clone().or_else(platform::config_dir);
    let (config, notice) = load_config(dir.as_deref())?;
    let crash_slot = CrashSlot::default();
    let log = dir
        .as_deref()
        .and_then(|d| diag::start_logging(d, &config.settings));
    if let Some(dir) = dir.as_deref() {
        diag::install_crash_hook(dir, &config.settings, crash_slot.clone());
    }

    let registry =
        commands::registry(&config.layout).map_err(|e| AppError::Setup(e.to_string()))?;
    let shapes = config.settings.get_int("debug.stress_shapes");
    let steps = startup::steps(&options, shapes.unwrap_or(100)).map_err(AppError::Setup)?;
    let mut state = state(&options, config, dir.as_deref());
    if let Some(notice) = notice {
        state.prompt = notice;
    }
    let journals = state.journals.clone();
    crash_slot.set(move || {
        journals.flush();
        log::logger().flush();
    });

    let size = options.size.map(|(w, h)| egui::vec2(w, h));
    let mut window = egui::ViewportBuilder::default()
        .with_title(branding::PRODUCT)
        .with_inner_size(size.unwrap_or_else(|| {
            let get = |key: &str| state.config.settings.get_float(key).unwrap_or_default() as f32;
            egui::vec2(get("window.width"), get("window.height"))
        }));
    match image::load_from_memory(branding::ICON_PNG) {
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

    let outcome = Outcome::default();
    let shot = options
        .shot
        .map(|path| Shot::new(path, Arc::clone(&outcome)));
    let bench = options.bench.map(|path| {
        let frames = state.config.settings.get_int("debug.bench_frames");
        let frames = usize::try_from(frames.unwrap_or_default()).unwrap_or_default();
        crate::app::bench::Bench::new(path, frames)
    });
    let benching = bench.is_some();
    let shooting = shot.is_some();
    let mut view = View3d::new(None, shooting || benching);
    let failure = Arc::new(std::sync::Mutex::new(None));
    let reported = Arc::clone(&failure);
    let mut native = eframe::NativeOptions {
        viewport: window,
        ..Default::default()
    };
    if benching {
        // Timings must not include waiting for the display.
        native.wgpu_options.surface.present_mode = wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native(
        branding::PRODUCT,
        native,
        Box::new(move |creation| {
            match &creation.wgpu_render_state {
                Some(render) => view.attach(Gpu::from_render_state(render)),
                None => log::error!("no wgpu render state: the 3-D view is off"),
            }
            let mut app = App::new(state, registry, Box::new(view), dir);
            app.log_viewer.log = log;
            app.startup = steps;
            app.shot = shot;
            app.bench = bench;
            app.size = size;
            Ok(Box::new(Reporting { app, reported }))
        }),
    )?;
    log::logger().flush();
    if shooting {
        let result = outcome.lock().ok().and_then(|mut o| o.take());
        let result =
            result.unwrap_or_else(|| Err("the window closed before the picture".to_owned()));
        result.map_err(AppError::Shot)?;
    }
    // A picture of a run that failed is still saved, but the run failed.
    if (shooting || benching)
        && let Some(error) = failure.lock().ok().and_then(|mut f| f.take())
    {
        return Err(AppError::Setup(error));
    }
    Ok(())
}

/// Hands the start-up failure back once the window closes.
struct Reporting {
    app: App,
    reported: Arc<std::sync::Mutex<Option<String>>>,
}

impl eframe::App for Reporting {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        eframe::App::clear_color(&self.app, visuals)
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut self.app, ui, frame);
        if let Ok(mut slot) = self.reported.lock() {
            slot.clone_from(&self.app.failure);
        }
    }
}
