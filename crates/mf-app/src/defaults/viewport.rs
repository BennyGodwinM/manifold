//! Factory defaults of the 3-D viewport, navigation, diagnostics, dialogs and
//! the demo scene.

use mf_cmd::{SettingDef, SettingError, Settings};

/// `(key, label, default, min, max)` in category "3-D view".
const VIEW_NUMBERS: &[(&str, &str, f64, f64, f64)] = &[
    ("view.fov", "Field of view (degrees)", 30.0, 5.0, 100.0),
    ("view.fit_margin", "Fit margin", 1.15, 1.0, 3.0),
    (
        "view.animation_ms",
        "View transition (ms)",
        250.0,
        0.0,
        2000.0,
    ),
];

/// `(key, label, default, min, max)` in category "Rendering".
const RENDER_NUMBERS: &[(&str, &str, f64, f64, f64)] = &[
    ("render.ambient", "Ambient light", 0.22, 0.0, 1.0),
    ("render.light1_x", "Key light X", 0.35, -1.0, 1.0),
    ("render.light1_y", "Key light Y", 0.55, -1.0, 1.0),
    ("render.light1_z", "Key light Z", 0.75, -1.0, 1.0),
    (
        "render.light1_intensity",
        "Key light strength",
        0.62,
        0.0,
        2.0,
    ),
    ("render.light2_x", "Fill light X", -0.7, -1.0, 1.0),
    ("render.light2_y", "Fill light Y", -0.15, -1.0, 1.0),
    ("render.light2_z", "Fill light Z", 0.55, -1.0, 1.0),
    (
        "render.light2_intensity",
        "Fill light strength",
        0.28,
        0.0,
        2.0,
    ),
    ("render.edge_bias", "Edge depth bias", 0.0006, 0.0, 0.01),
    ("render.selection_tint", "Selection tint", 0.65, 0.0, 1.0),
    ("render.highlight_tint", "Hover tint", 0.4, 0.0, 1.0),
    (
        "render.lod_medium_px",
        "Medium detail below (px)",
        64.0,
        0.0,
        4096.0,
    ),
    (
        "render.lod_coarse_px",
        "Coarse detail below (px)",
        24.0,
        0.0,
        4096.0,
    ),
    ("render.min_px", "Hide parts below (px)", 0.5, 0.0, 64.0),
    (
        "render.grid_spacing",
        "Grid spacing (mm)",
        25.0,
        0.001,
        1.0e6,
    ),
];

/// `(key, label, default, min, max)` in category "Navigation".
const NAV_NUMBERS: &[(&str, &str, f64, f64, f64)] = &[
    (
        "nav.rotate_speed",
        "Rotate (degrees per pixel)",
        0.4,
        0.01,
        5.0,
    ),
    ("nav.pan_speed", "Pan speed", 1.0, 0.1, 10.0),
    ("nav.wheel_step", "Wheel zoom per notch", 1.15, 1.01, 3.0),
    (
        "nav.wheel_points",
        "Touchpad points per notch",
        50.0,
        1.0,
        1000.0,
    ),
    (
        "nav.drag_zoom_speed",
        "Drag zoom per pixel",
        0.008,
        0.0005,
        0.1,
    ),
];

const NAV_FLAGS: &[(&str, &str)] = &[
    ("nav.invert_rotate_x", "Invert horizontal rotation"),
    ("nav.invert_rotate_y", "Invert vertical rotation"),
    ("nav.invert_pan", "Invert panning"),
    ("nav.invert_wheel", "Invert wheel zoom"),
    ("nav.invert_drag_zoom", "Invert drag zoom"),
];

/// `(shape, label, RGBA)` of the demonstration solids.
pub const DEMO_COLORS: [(&str, &str, u32); 6] = [
    ("block", "Block colour", 0x6f9fd8ff),
    ("cylinder", "Cylinder colour", 0x57b894ff),
    ("cone", "Cone colour", 0x62b8c8ff),
    ("sphere", "Sphere colour", 0xc9707aff),
    ("torus", "Torus colour", 0x9b84c9ff),
    ("prism", "L prism colour", 0xc3b65aff),
];

/// Sizes of the demonstration solids, in millimetres.
pub mod demo {
    pub const BLOCK: [f64; 3] = [70.0, 50.0, 40.0];
    /// Radius and height.
    pub const CYLINDER: [f64; 2] = [28.0, 60.0];
    /// Bottom radius, top radius, height.
    pub const CONE: [f64; 3] = [34.0, 10.0, 60.0];
    pub const SPHERE: f64 = 32.0;
    /// Ring and tube radius.
    pub const TORUS: [f64; 2] = [30.0, 11.0];
    /// Outline of the L in the XY plane, and its height.
    pub const PRISM: [[f64; 2]; 6] = [
        [0.0, 0.0],
        [70.0, 0.0],
        [70.0, 22.0],
        [24.0, 22.0],
        [24.0, 60.0],
        [0.0, 60.0],
    ];
    pub const PRISM_HEIGHT: f64 = 30.0;
    /// Distance between neighbouring shapes.
    pub const PITCH: f64 = 110.0;
    /// Shapes per row in the small scene.
    pub const COLUMNS: usize = 3;
    /// Largest accepted `--demo-stress` count.
    pub const MAX_STRESS: usize = 1_000_000;
}

fn numbers(
    s: &mut Settings,
    category: &str,
    rows: &[(&str, &str, f64, f64, f64)],
) -> Result<(), SettingError> {
    for &(id, label, default, min, max) in rows {
        s.define(SettingDef::float(id, category, label, default, min, max))?;
    }
    Ok(())
}

pub fn define(s: &mut Settings) -> Result<(), SettingError> {
    const VIEW: &str = "3-D view";
    const RENDER: &str = "Rendering";
    const NAV: &str = "Navigation";
    const DIAG: &str = "Diagnostics";
    const FILES: &str = "Files";
    s.define(SettingDef::choice(
        "view.projection",
        VIEW,
        "Projection",
        "perspective",
        &["perspective", "parallel"],
    ))?;
    numbers(s, VIEW, VIEW_NUMBERS)?;
    for (id, label, default) in [
        ("view.fit_on_standard", "Fit all on standard views", false),
        ("view.hover_highlight", "Highlight under the cursor", true),
        ("view.stats_overlay", "Show frame statistics", false),
    ] {
        s.define(SettingDef::bool(id, VIEW, label, default))?;
    }
    s.define(SettingDef::choice(
        "select.toggle_modifier",
        VIEW,
        "Add to selection with",
        "ctrl",
        &["ctrl", "shift", "alt"],
    ))?;
    s.define(SettingDef::choice(
        "render.samples",
        RENDER,
        "Anti-aliasing samples",
        "4",
        &["1", "4"],
    ))?;
    s.define(SettingDef::bool("render.edges", RENDER, "Show edges", true))?;
    s.define(SettingDef::bool(
        "render.grid",
        RENDER,
        "Show ground grid",
        false,
    ))?;
    numbers(s, RENDER, RENDER_NUMBERS)?;
    s.define(
        SettingDef::choice(
            "nav.preset",
            NAV,
            "Mouse preset",
            "catia",
            &["catia", "orbit"],
        )
        .describe(
            "catia: middle pans, middle + left or right rotates, click then drag zooms. \
                 orbit: right rotates, middle pans.",
        ),
    )?;
    s.define(SettingDef::choice(
        "nav.pivot",
        NAV,
        "Rotate about",
        "model",
        &["model", "screen", "cursor"],
    ))?;
    numbers(s, NAV, NAV_NUMBERS)?;
    for &(id, label) in NAV_FLAGS {
        s.define(SettingDef::bool(id, NAV, label, false))?;
    }
    s.define(SettingDef::choice(
        "log.level",
        DIAG,
        "Log level",
        "info",
        &["off", "error", "warn", "info", "debug", "trace"],
    ))?;
    for (id, label, default, min, max) in [
        ("log.max_mb", "Log file size limit (MB)", 5, 1, 1000),
        ("log.files", "Log files kept", 5, 1, 100),
        (
            "log.viewer_lines",
            "Lines in the log viewer",
            500,
            10,
            10000,
        ),
        (
            "crash.log_lines",
            "Log lines in a crash report",
            100,
            0,
            500,
        ),
        ("crash.keep_reports", "Crash reports kept", 20, 1, 1000),
        ("files.recent_max", "Recent folders kept", 8, 0, 50),
    ] {
        let category = if id.starts_with("files") { FILES } else { DIAG };
        s.define(SettingDef::int(id, category, label, default, min, max))?;
    }
    s.define(
        SettingDef::bool(
            "files.native_dialogs",
            FILES,
            "Use the system file dialogs",
            true,
        )
        .describe("Off uses the built-in file browser."),
    )?;
    for &(shape, label, rgba) in &DEMO_COLORS {
        let id = format!("demo.color.{shape}");
        s.define(SettingDef::color(
            &id,
            "Demo scene",
            label,
            rgba.to_be_bytes(),
        ))?;
    }
    Ok(())
}
