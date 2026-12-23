//! Applying the settings that affect egui and the log: font, scale, theme.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

use super::App;
use crate::platform;
use crate::theme::Look;

impl App {
    pub(super) fn apply_appearance(&mut self, ctx: &egui::Context) {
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
        // A picture has one pixel per point at scale 1.
        let native = ctx.native_pixels_per_point().filter(|n| *n > 0.0);
        let base = self.shot.as_ref().and(native).map_or(1.0, f32::recip);
        let scale = base * settings.get_float("ui.scale").unwrap_or(1.0) as f32;
        if (ctx.zoom_factor() - scale).abs() > f32::EPSILON {
            ctx.set_zoom_factor(scale);
        }
        let look = Look::from_settings(settings, self.state.theme());
        if self.look != Some(look) {
            look.apply(ctx, self.shot.is_none());
            self.look = Some(look);
        }
        if let Some(log) = &self.log_viewer.log
            && let Some(Ok(level)) = settings.get_str("log.level").map(str::parse)
            && log.level() != level
        {
            log.set_level(level);
        }
        super::setup::apply_plane_style(&mut self.state);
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
