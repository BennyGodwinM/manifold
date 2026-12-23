//! Factory defaults of documents, saving, recovery and the feature panels.

use mf_cmd::{SettingDef, SettingError, Settings};

/// `(id, category, label, default, min, max)`.
const NUMBERS: &[(&str, &str, &str, i64, i64, i64)] = &[
    (
        "files.autosave_seconds",
        "Files",
        "Autosave interval in seconds (0 = off)",
        60,
        0,
        3600,
    ),
    (
        "files.recent_files_max",
        "Files",
        "Recent files kept",
        10,
        0,
        50,
    ),
    (
        "files.thumbnail_px",
        "Files",
        "Thumbnail width in pixels (0 = none)",
        256,
        0,
        2048,
    ),
    (
        "ui.preview_debounce_ms",
        "Interface",
        "Delay before a panel preview (ms)",
        250,
        0,
        5000,
    ),
    (
        "ui.notification_seconds",
        "Interface",
        "Notifications stay for (seconds)",
        8,
        1,
        600,
    ),
    (
        "debug.stress_shapes",
        "Diagnostics",
        "Shapes in the stress product",
        100,
        1,
        1000,
    ),
    (
        "debug.bench_frames",
        "Diagnostics",
        "Frames timed by --bench",
        200,
        1,
        100_000,
    ),
];

/// `(id, label, default, min, max)` in category "3-D view".
const PLANES: &[(&str, &str, f64, f64, f64)] = &[
    (
        "view.plane_min_size",
        "Smallest reference plane half-size (mm)",
        5.0,
        0.001,
        1.0e9,
    ),
    (
        "view.plane_size",
        "Reference plane half-size relative to the model",
        0.15,
        0.0,
        10.0,
    ),
    (
        "view.plane_opacity",
        "Reference plane fill opacity",
        0.02,
        0.0,
        1.0,
    ),
    (
        "view.plane_fit_factor",
        "Room around the planes when a part has no solid",
        3.0,
        1.0,
        20.0,
    ),
];

pub fn define(s: &mut Settings) -> Result<(), SettingError> {
    for &(id, category, label, default, min, max) in NUMBERS {
        s.define(SettingDef::int(id, category, label, default, min, max))?;
    }
    for &(id, label, default, min, max) in PLANES {
        s.define(SettingDef::float(id, "3-D view", label, default, min, max))?;
    }
    // Which answer the deletion question starts on; `refuse` is Cancel.
    s.define(SettingDef::choice(
        "edit.delete_default",
        "Interface",
        "Deleting what others use starts on",
        "refuse",
        &["refuse", "delete", "keep"],
    ))?;
    s.define(SettingDef::bool(
        "view.plane_tint_solids",
        "3-D view",
        "Tint solids seen through a reference plane",
        false,
    ))?;
    s.define(SettingDef::bool(
        "files.auto_design_mode",
        "Files",
        "Build design geometry after opening",
        true,
    ))?;
    s.define(SettingDef::text(
        "files.recent_files",
        "Files",
        "Recent files (JSON list)",
        "[]",
    ))?;
    s.define(SettingDef::bool(
        "ui.show_planned_commands",
        "Interface",
        "Show planned commands (disabled)",
        false,
    ))?;
    Ok(())
}
