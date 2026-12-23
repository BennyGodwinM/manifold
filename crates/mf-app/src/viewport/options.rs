//! The viewport's settings, read from the registry and the theme.

use glam::DVec3;
use mf_cmd::Settings;
use mf_render::{Background, GridSettings, Light, Projection, RenderSettings};

use super::nav::{NavSettings, PivotRule, Preset};
use super::view::ViewParams;
use crate::theme::Look;

fn number(s: &Settings, key: &str) -> f64 {
    s.get_float(key).unwrap_or_default()
}

fn flag(s: &Settings, key: &str) -> bool {
    s.get_bool(key).unwrap_or_default()
}

pub fn view_params(s: &Settings) -> ViewParams {
    ViewParams {
        projection: match s.get_str("view.projection") {
            Some("parallel") => Projection::Parallel,
            _ => Projection::Perspective,
        },
        fov_y: number(s, "view.fov").to_radians(),
        fit_margin: number(s, "view.fit_margin"),
        duration: number(s, "view.animation_ms") / 1000.0,
        fit_on_standard: flag(s, "view.fit_on_standard"),
    }
}

pub fn navigation(s: &Settings) -> NavSettings {
    NavSettings {
        preset: match s.get_str("nav.preset") {
            Some("orbit") => Preset::Orbit,
            _ => Preset::Catia,
        },
        pivot: match s.get_str("nav.pivot") {
            Some("screen") => PivotRule::Screen,
            Some("cursor") => PivotRule::Cursor,
            _ => PivotRule::Model,
        },
        rotate_speed: number(s, "nav.rotate_speed").to_radians(),
        pan_speed: number(s, "nav.pan_speed"),
        wheel_step: number(s, "nav.wheel_step"),
        wheel_points: number(s, "nav.wheel_points"),
        drag_zoom_speed: number(s, "nav.drag_zoom_speed"),
        invert_rotate_x: flag(s, "nav.invert_rotate_x"),
        invert_rotate_y: flag(s, "nav.invert_rotate_y"),
        invert_pan: flag(s, "nav.invert_pan"),
        invert_wheel: flag(s, "nav.invert_wheel"),
        invert_drag_zoom: flag(s, "nav.invert_drag_zoom"),
    }
}

pub fn render_settings(s: &Settings, look: &Look, size: [u32; 2]) -> RenderSettings {
    let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0);
    let value = |key: &str| number(s, key) as f32;
    let light = |n: u8| Light {
        direction: DVec3::new(
            number(s, &format!("render.light{n}_x")),
            number(s, &format!("render.light{n}_y")),
            number(s, &format!("render.light{n}_z")),
        ),
        intensity: value(&format!("render.light{n}_intensity")),
    };
    let (top, bottom) = (look.c.viewport_background, look.c.viewport_bottom);
    RenderSettings {
        size,
        sample_count: match s.get_str("render.samples") {
            Some("1") => 1,
            _ => 4,
        },
        background: if top == bottom {
            Background::Solid(rgb(top))
        } else {
            Background::Gradient {
                top: rgb(top),
                bottom: rgb(bottom),
            }
        },
        ambient: value("render.ambient"),
        lights: [light(1), light(2)],
        show_edges: flag(s, "render.edges"),
        edge_color: rgb(look.c.edge),
        edge_depth_bias: value("render.edge_bias"),
        selection_color: rgb(look.c.select3d),
        selection_tint: value("render.selection_tint"),
        highlight_color: rgb(look.c.hover3d),
        highlight_tint: value("render.highlight_tint"),
        lod_pixel_thresholds: vec![value("render.lod_medium_px"), value("render.lod_coarse_px")],
        min_pixel_size: value("render.min_px"),
        quads_tint_solids: flag(s, "view.plane_tint_solids"),
        grid: GridSettings {
            visible: flag(s, "render.grid"),
            spacing: number(s, "render.grid_spacing"),
            color: rgb(look.c.grid),
            major_color: rgb(look.c.grid_major),
            x_axis_color: rgb(look.c.axis[0]),
            y_axis_color: rgb(look.c.axis[1]),
            ..GridSettings::default()
        },
        ..RenderSettings::default()
    }
}
