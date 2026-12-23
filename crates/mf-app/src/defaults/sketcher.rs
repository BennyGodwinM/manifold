//! Factory defaults of the Sketcher workbench: behaviour, grid and snapping.

use mf_cmd::{SettingDef, SettingError, Settings};

const CATEGORY: &str = "Sketcher";

/// `(key, label, default)`.
const FLAGS: &[(&str, &str, bool)] = &[
    (
        "sketch.keep_view",
        "Keep the current view on entering a sketch",
        false,
    ),
    ("sketch.dim_solids", "Dim solids while sketching", true),
    (
        "sketch.show_planes",
        "Show reference planes while sketching",
        false,
    ),
    (
        "sketch.show_constraints",
        "Show constraints and dimensions",
        true,
    ),
    (
        "sketch.constraints_detected",
        "Create detected constraints",
        true,
    ),
    (
        "sketch.dimensions_typed",
        "Create dimensions for typed values",
        true,
    ),
    ("sketch.trim.both", "Trim changes both curves", true),
    (
        "sketch.quick_trim.keep",
        "Quick Trim breaks and keeps the piece",
        false,
    ),
    ("sketch.offset.both", "Offset to both sides", false),
    (
        "sketch.transform.duplicate",
        "Translate, Rotate and Scale duplicate",
        false,
    ),
    (
        "sketch.mirror.symmetry",
        "Mirror adds symmetry constraints",
        true,
    ),
    ("sketch.grid.visible", "Show the sketch grid", true),
    ("sketch.snap.grid", "Snap to grid points", true),
    (
        "sketch.snap.axes",
        "Snap to the origin and the H and V axes",
        true,
    ),
    ("sketch.snap.point", "Snap to points and curve ends", true),
    ("sketch.snap.midpoint", "Snap to midpoints", true),
    ("sketch.snap.centre", "Snap to centres", true),
    ("sketch.snap.curve", "Snap on to curves", true),
    ("sketch.snap.intersection", "Snap to intersections", true),
    ("sketch.snap.horizontal", "Snap to horizontal", true),
    ("sketch.snap.vertical", "Snap to vertical", true),
    ("sketch.snap.alignment", "Align with other points", true),
    ("sketch.snap.parallel", "Snap to parallel", true),
    ("sketch.snap.perpendicular", "Snap to perpendicular", true),
    ("sketch.snap.tangent", "Snap to tangent", true),
];

/// `(key, label, default, min, max)`.
const NUMBERS: &[(&str, &str, f64, f64, f64)] = &[
    (
        "sketch.animation_ms",
        "Turn to the sketch plane (ms)",
        400.0,
        0.0,
        2000.0,
    ),
    ("sketch.dim_amount", "Solid dimming", 0.65, 0.0, 1.0),
    (
        "sketch.view_height",
        "View height of an empty sketch (mm)",
        150.0,
        0.1,
        1.0e6,
    ),
    (
        "sketch.grid.spacing",
        "Grid spacing (mm)",
        10.0,
        0.001,
        1.0e5,
    ),
    (
        "sketch.grid.min_pixels",
        "Closest grid lines on screen (points)",
        6.0,
        2.0,
        100.0,
    ),
    (
        "sketch.snap.distance",
        "Snap distance (points)",
        9.0,
        1.0,
        50.0,
    ),
    ("sketch.snap.angle", "Snap angle (degrees)", 3.0, 0.1, 30.0),
    (
        "sketch.chamfer.angle",
        "Chamfer angle (degrees)",
        45.0,
        1.0,
        179.0,
    ),
    ("sketch.nudge_step", "Nudge step (mm)", 1.0, 0.001, 1000.0),
];

pub fn define(s: &mut Settings) -> Result<(), SettingError> {
    for &(id, label, default) in FLAGS {
        s.define(SettingDef::bool(id, CATEGORY, label, default))?;
    }
    for &(id, label, default, min, max) in NUMBERS {
        s.define(SettingDef::float(id, CATEGORY, label, default, min, max))?;
    }
    s.define(SettingDef::int(
        "sketch.grid.graduations",
        CATEGORY,
        "Grid graduations per spacing",
        5,
        1,
        100,
    ))?;
    s.define(SettingDef::choice(
        "sketch.offer_reference",
        CATEGORY,
        "Over-constraining dimension becomes a reference",
        "ask",
        &["ask", "always", "never"],
    ))?;
    s.define(SettingDef::choice(
        "sketch.corner.trim",
        CATEGORY,
        "Corner trims",
        "all",
        &["all", "first", "none"],
    ))?;
    s.define(SettingDef::choice(
        "sketch.chamfer.mode",
        CATEGORY,
        "Chamfer is given by",
        "length_angle",
        &["length_angle", "two_lengths"],
    ))?;
    s.define(SettingDef::choice(
        "sketch.snap.suspend",
        CATEGORY,
        "Hold to suspend snapping",
        "shift",
        &["shift", "ctrl", "alt"],
    ))
}
