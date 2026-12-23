//! Start-up: configuration, diagnostics, language and the window.

use std::path::Path;
use std::sync::Arc;

use mf_cmd::UserConfig;
use mf_diag::i18n;

use super::{App, AppError};
use crate::cli::Options;
use crate::diag::{self, CrashSlot};
use crate::shot::{Outcome, Shot};
use crate::state::AppState;
use crate::strings::tr_args;
use crate::viewport::View3d;
use crate::viewport::demo::DemoScene;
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
    // The document session will add the flush of its journal here.
    crash_slot.set(|| log::logger().flush());

    let registry =
        commands::registry(&config.layout).map_err(|e| AppError::Setup(e.to_string()))?;
    let mut state = AppState::new(config);
    state.theme_override = options.theme.clone();
    state.open_file = options.open.clone();
    state.crash = dir.as_deref().and_then(diag::new_crash);
    if let Some(count) = options.demo_stress {
        let scene = DemoScene::new(&state.config.settings, Some(count))
            .map_err(|e| AppError::Setup(e.to_string()))?;
        state.scene = Box::new(scene);
    }
    if let Some(view) = options.view {
        state.view.request(Request::Standard(view));
    }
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
    let shooting = shot.is_some();
    let mut view = View3d::new(None, shooting);
    eframe::run_native(
        branding::PRODUCT,
        eframe::NativeOptions {
            viewport: window,
            ..Default::default()
        },
        Box::new(move |creation| {
            match &creation.wgpu_render_state {
                Some(render) => view.attach(Gpu::from_render_state(render)),
                None => log::error!("no wgpu render state: the 3-D view is off"),
            }
            let mut app = App::new(state, registry, Box::new(view), dir);
            app.log_viewer.log = log;
            app.startup = options.run;
            app.shot = shot;
            app.size = size;
            Ok(Box::new(app))
        }),
    )?;
    log::logger().flush();
    if shooting {
        let result = outcome.lock().ok().and_then(|mut o| o.take());
        return result
            .unwrap_or_else(|| Err("the window closed before the picture".to_owned()))
            .map_err(AppError::Shot);
    }
    Ok(())
}
