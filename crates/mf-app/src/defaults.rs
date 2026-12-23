//! Every factory default of the shell, in one place: settings (colours, sizes,
//! behaviour), key bindings and the action-bar arrangement.

use mf_cmd::{
    ActionBarLayout, Section, SettingDef, SettingError, SettingKind, Settings, Workbench,
};

pub mod demo;
mod documents;
mod pick;
mod sketcher;
pub mod viewport;

use crate::strings;

/// Names of the themes; each has its own colour settings.
pub const THEMES: [&str; 2] = ["oled", "light"];

/// `(key, label, OLED value, light value)`; values are `0xRRGGBBAA`.
const COLORS: &[(&str, &str, u32, u32)] = &[
    ("background", "Window background", 0x000000ff, 0xf3f5f8ff),
    (
        "viewport_background",
        "Viewport background",
        0x000000ff,
        0xf4f6faff,
    ),
    ("panel", "Panels and bars", 0x0a0b0dff, 0xffffffff),
    ("raised", "Buttons and fields", 0x14171cff, 0xedf0f4ff),
    ("hover", "Hovered item", 0x1f242cff, 0xdde5efff),
    ("border", "Borders", 0x262b33ff, 0xc5cdd8ff),
    ("text", "Text", 0xe6eaf0ff, 0x17202bff),
    ("text_dim", "Secondary text", 0x98a2b0ff, 0x56616fff),
    ("accent", "Accent", 0x3b9cffff, 0x0a66c8ff),
    ("selection", "Selection fill", 0x12406eff, 0xbfdcffff),
    ("icon", "Icon lines", 0xd5dbe4ff, 0x2a3644ff),
    ("error", "Errors", 0xff5c66ff, 0xc42b36ff),
    ("plane", "Reference plane fill", 0x3b9cffff, 0x0a66c8ff),
    (
        "plane_edge",
        "Reference plane outline",
        0x4a78acff,
        0x5a86bcff,
    ),
    ("shadow", "Shadow", 0x000000b0, 0x00000030),
    ("focus", "Keyboard focus ring", 0xffd23fff, 0x8a3ffcff),
    (
        "contrast_border",
        "Borders in high contrast",
        0xc9d1ddff,
        0x17202bff,
    ),
    ("axis_x", "X axis", 0xff5c66ff, 0xc42b36ff),
    ("axis_y", "Y axis", 0x4cd17aff, 0x1f8a45ff),
    ("axis_z", "Z axis", 0x3b9cffff, 0x0a66c8ff),
    ("compass_a", "Compass quadrant A", 0x3b9cffff, 0x0a66c8ff),
    ("compass_b", "Compass quadrant B", 0x1c5f9fff, 0x6aa9e8ff),
    (
        "viewport_bottom",
        "Viewport background, lower edge",
        0x000000ff,
        0xc6d0deff,
    ),
    ("edge", "Model edges", 0xaab4c4ff, 0x1c2430ff),
    ("select3d", "Selected parts", 0xff8c0dff, 0xf07800ff),
    ("hover3d", "Hovered part", 0x40a6ffff, 0x1c86f0ff),
    ("grid", "Grid lines", 0x1f2126ff, 0xb6c0ceff),
    ("grid_major", "Grid major lines", 0x383d47ff, 0x8f9bacff),
    (
        "sketch_under",
        "Sketch: under-constrained",
        0xf2f4f8ff,
        0x1b2430ff,
    ),
    (
        "sketch_fixed",
        "Sketch: fully constrained",
        0x3ddc68ff,
        0x12813bff,
    ),
    (
        "sketch_over",
        "Sketch: over-constrained",
        0xc47bffff,
        0x8128c4ff,
    ),
    (
        "sketch_conflict",
        "Sketch: inconsistent",
        0xff4d55ff,
        0xc71f2bff,
    ),
    (
        "sketch_construction",
        "Sketch: construction",
        0x8e99a8ff,
        0x6b7685ff,
    ),
    (
        "sketch_selected",
        "Sketch: selected",
        0xff9a1fff,
        0xd96a00ff,
    ),
    ("sketch_hover", "Sketch: hovered", 0x4cb0ffff, 0x1c7fe0ff),
    (
        "sketch_preview",
        "Sketch: tool preview",
        0x3b9cffff,
        0x0a66c8ff,
    ),
    ("sketch_snap", "Sketch: snap glyph", 0xffd23fff, 0x9a5b00ff),
    (
        "sketch_guide",
        "Sketch: guide lines",
        0xb89a3cff,
        0xa8741aff,
    ),
    (
        "sketch_glyph",
        "Sketch: constraint glyphs",
        0x5fd0d8ff,
        0x0b7c86ff,
    ),
    (
        "sketch_dimension",
        "Sketch: dimensions",
        0x9fc4f0ff,
        0x1d4f86ff,
    ),
    ("sketch_grid", "Sketch: grid lines", 0x17191eff, 0xdfe4ecff),
    (
        "sketch_grid_major",
        "Sketch: grid major lines",
        0x2b2f38ff,
        0xc3ccd9ff,
    ),
    ("sketch_axis", "Sketch: axes", 0x4a5566ff, 0x96a3b5ff),
];

/// `(id, label, default, min, max)` of every size, in points.
const SIZES: &[(&str, &str, f64, f64, f64)] = &[
    (
        "window.width",
        "Start-up window width",
        1440.0,
        640.0,
        7680.0,
    ),
    (
        "window.height",
        "Start-up window height",
        900.0,
        400.0,
        4320.0,
    ),
    ("size.text", "Text size", 14.0, 8.0, 32.0),
    ("size.text_small", "Small text size", 11.5, 7.0, 28.0),
    (
        "size.text_caption_min",
        "Smallest action-bar label size",
        9.5,
        6.0,
        28.0,
    ),
    ("size.text_title", "Title text size", 16.0, 10.0, 40.0),
    ("size.topbar", "Top bar height", 46.0, 30.0, 90.0),
    ("size.tabbar", "Tab row height", 30.0, 22.0, 60.0),
    ("size.statusbar", "Status bar height", 28.0, 20.0, 60.0),
    ("size.compass", "Compass diameter", 34.0, 20.0, 70.0),
    ("size.search", "Search field width", 420.0, 160.0, 900.0),
    ("size.button", "Toolbar button size", 30.0, 20.0, 64.0),
    ("size.icon", "Icon size", 22.0, 12.0, 48.0),
    ("size.icon_stroke", "Icon line width", 1.5, 0.5, 4.0),
    (
        "size.action_width",
        "Action bar button width",
        66.0,
        40.0,
        140.0,
    ),
    ("size.action_icon", "Action bar icon size", 28.0, 16.0, 64.0),
    ("size.tree_row", "Tree row height", 24.0, 16.0, 48.0),
    ("size.tree_indent", "Tree indent", 18.0, 8.0, 48.0),
    ("size.tree_width", "Tree maximum width", 320.0, 160.0, 900.0),
    ("size.triad", "Axis triad size", 46.0, 20.0, 120.0),
    ("size.triad_pick", "Triad click radius", 12.0, 4.0, 40.0),
    ("size.dialog_width", "Dialog width", 460.0, 240.0, 1200.0),
    (
        "size.browser_width",
        "File browser width",
        640.0,
        360.0,
        1600.0,
    ),
    (
        "size.browser_height",
        "File browser height",
        440.0,
        240.0,
        1200.0,
    ),
    ("size.log_width", "Log viewer width", 820.0, 320.0, 2400.0),
    ("size.log_height", "Log viewer height", 420.0, 160.0, 1600.0),
    ("size.radius", "Corner radius", 6.0, 0.0, 20.0),
    ("size.gap", "Spacing", 6.0, 0.0, 20.0),
    ("size.margin", "Overlay margin", 12.0, 0.0, 48.0),
    ("size.line", "Border width", 1.0, 0.0, 4.0),
    (
        "size.panel_width",
        "Command panel width",
        280.0,
        200.0,
        600.0,
    ),
    (
        "size.prefs_width",
        "Preferences width",
        860.0,
        520.0,
        1600.0,
    ),
    (
        "size.prefs_height",
        "Preferences height",
        560.0,
        300.0,
        1200.0,
    ),
    ("size.focus_ring", "Focus ring width", 2.0, 1.0, 8.0),
    ("size.sketch_line", "Sketch line width", 1.8, 0.5, 8.0),
    ("size.sketch_point", "Sketch point size", 2.8, 1.0, 12.0),
    (
        "size.sketch_pick",
        "Sketch picking distance",
        7.0,
        2.0,
        30.0,
    ),
    ("size.sketch_glyph", "Sketch glyph size", 13.0, 6.0, 40.0),
    ("size.sketch_dash", "Sketch dash length", 7.0, 2.0, 40.0),
    (
        "size.sketch_dim_offset",
        "Dimension line distance",
        26.0,
        6.0,
        120.0,
    ),
    (
        "size.contrast_line",
        "Border width in high contrast",
        2.0,
        1.0,
        6.0,
    ),
    (
        "size.contrast_focus_ring",
        "Focus ring width in high contrast",
        3.5,
        1.0,
        10.0,
    ),
];

/// Factory shortcuts by command id. Users change them in Preferences.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("doc.new_part", "Ctrl+N"),
    ("doc.open", "Ctrl+O"),
    ("doc.save", "Ctrl+S"),
    ("doc.save_as", "Ctrl+Shift+S"),
    ("app.quit", "Ctrl+Q"),
    ("edit.undo", "Ctrl+Z"),
    ("edit.redo", "Ctrl+Y"),
    ("feature.delete", "Delete"),
    ("feature.rename", "F2"),
    ("edit.deselect", "Escape"),
    ("app.preferences", "Ctrl+,"),
    ("app.help", "F1"),
    ("view.toggle_tree", "F3"),
    ("view.toggle_action_bar", "F4"),
    ("view.fit_all", "F"),
    ("view.toggle_projection", "F5"),
    ("app.focus_search", "Ctrl+F"),
    ("app.show_log", "F12"),
    ("app.next_region", "F6"),
    ("app.previous_region", "Shift+F6"),
    ("view.front", "Ctrl+1"),
    ("view.back", "Ctrl+2"),
    ("view.left", "Ctrl+3"),
    ("view.right", "Ctrl+4"),
    ("view.top", "Ctrl+5"),
    ("view.bottom", "Ctrl+6"),
    ("view.iso", "Ctrl+7"),
    ("view.rotate_left", "Alt+Left"),
    ("view.rotate_right", "Alt+Right"),
    ("view.rotate_up", "Alt+Up"),
    ("view.rotate_down", "Alt+Down"),
    ("view.zoom_in", "Alt+Equals"),
    ("view.zoom_out", "Alt+Minus"),
    ("pick.next", "CloseBracket"),
    ("pick.previous", "OpenBracket"),
    ("pick.choose", "Ctrl+Enter"),
    ("pick.choose_add", "Ctrl+Shift+Enter"),
    ("pick.filter_faces", "Alt+1"),
    ("pick.filter_edges", "Alt+2"),
    ("pick.filter_vertices", "Alt+3"),
    ("pick.filter_features", "Alt+4"),
    ("sketch.exit", "Ctrl+E"),
    ("sketch.repeat", "Ctrl+R"),
    ("sketch.nudge.left", "Ctrl+Left"),
    ("sketch.nudge.right", "Ctrl+Right"),
    ("sketch.nudge.up", "Ctrl+Up"),
    ("sketch.nudge.down", "Ctrl+Down"),
];

fn rgba(value: u32) -> [u8; 4] {
    value.to_be_bytes()
}

/// The settings registry with every default.
pub fn settings() -> Result<Settings, SettingError> {
    let mut s = Settings::new();
    s.define(
        SettingDef::text("ui.language", "Interface", "Language", "en").describe(
            "Code of a file in the lang folder of the settings folder; used at the next start.",
        ),
    )?;
    s.define(SettingDef::choice(
        "ui.theme",
        "Interface",
        "Theme",
        "oled",
        &THEMES,
    ))?;
    s.define(
        SettingDef::float("ui.scale", "Interface", "Interface scale", 1.0, 0.5, 3.0)
            .describe("Multiplies every size on top of the system display scale."),
    )?;
    s.define(
        SettingDef::text("ui.font_path", "Interface", "Font file", "")
            .describe("TTF or OTF file. Empty uses the system interface font."),
    )?;
    s.define(
        SettingDef::bool("ui.high_contrast", "Interface", "High contrast", false)
            .describe("Stronger borders, brighter secondary text and a wider focus ring."),
    )?;
    s.define(SettingDef::bool(
        "tree.visible",
        "Interface",
        "Show specification tree",
        true,
    ))?;
    s.define(SettingDef::bool(
        "action_bar.visible",
        "Interface",
        "Show action bar",
        true,
    ))?;
    s.define(SettingDef::bool(
        "action_bar.collapsed",
        "Interface",
        "Collapse action bar",
        false,
    ))?;
    s.define(SettingDef::choice(
        "units.length",
        "Units",
        "Length unit",
        "mm",
        &["mm", "cm", "m", "in"],
    ))?;
    s.define(SettingDef::choice(
        "units.angle",
        "Units",
        "Angle unit",
        "deg",
        &["deg", "rad"],
    ))?;
    s.define(SettingDef::int(
        "search.results",
        "Interface",
        "Search results shown",
        8,
        1,
        30,
    ))?;
    for &(id, label, default, min, max) in SIZES {
        s.define(SettingDef::float(id, "Sizes", label, default, min, max))?;
    }
    for theme in THEMES {
        let category = if theme == "oled" {
            "Theme: OLED"
        } else {
            "Theme: Light"
        };
        for &(key, label, oled, light) in COLORS {
            let value = if theme == "oled" { oled } else { light };
            let id = color_id(theme, key);
            s.define(SettingDef::color(&id, category, label, rgba(value)))?;
        }
    }
    viewport::define(&mut s)?;
    documents::define(&mut s)?;
    sketcher::define(&mut s)?;
    mf_session::SessionOptions::define_settings(&mut s)?;
    pick::define(&mut s)?;
    register_strings(&s);
    Ok(s)
}

/// English text of every setting, its category and its choices.
fn register_strings(s: &Settings) {
    for def in s.defs() {
        strings::register(&format!("setting.{}.label", def.id), &def.label);
        if !def.description.is_empty() {
            strings::register(&format!("setting.{}.desc", def.id), &def.description);
        }
        strings::register(&format!("category.{}", def.category), &def.category);
        if let SettingKind::Choice { choices } = &def.kind {
            for choice in choices {
                strings::register(&format!("choice.{choice}"), choice);
            }
        }
    }
}

/// Setting id of a theme colour.
pub fn color_id(theme: &str, key: &str) -> String {
    format!("theme.{theme}.{key}")
}

const STANDARD: &[&str] = &[
    "doc.new_part",
    "doc.open",
    "doc.save",
    "doc.save_as",
    "edit.undo",
    "edit.redo",
];
const VIEW: &[&str] = &[
    "view.fit_all",
    "view.front",
    "view.back",
    "view.left",
    "view.right",
    "view.top",
    "view.bottom",
    "view.iso",
    "view.toggle_projection",
];
const TOOLS: &[&str] = &[
    "app.preferences",
    "view.toggle_tree",
    "view.toggle_action_bar",
    "view.switch_theme",
    "tools.record_macro",
    "app.show_log",
];
const MODEL: &[&str] = &[
    "part.block",
    "part.cylinder",
    "part.cone",
    "part.sphere",
    "part.torus",
    "part.prism",
    "part.plane",
    "part.sketch",
    "part.pad",
    "part.pocket",
    "part.shaft",
    "part.groove",
    "part.hole",
    "knowledge.new",
];
const DRESS_UP: &[&str] = &[
    "part.fillet",
    "part.chamfer",
    "part.draft",
    "part.shell",
    "part.thickness",
];
const TRANSFORM: &[&str] = &["part.rect_pattern", "part.circ_pattern", "part.mirror"];
const REVIEW: &[&str] = &[
    "measure.mass_properties",
    "part.define_in_work",
    "node.set_visible",
    "feature.suppress",
    "feature.delete",
    "view.fit_all",
];
const ASSEMBLY: &[&str] = &[
    "doc.new_product",
    "product.insert_instance",
    "product.refresh",
    "measure.mass_properties",
    "node.set_visible",
    "feature.delete",
];

/// Id of the workbench shown while a sketch is edited.
pub const SKETCHER: &str = "sketcher";

/// The sections of the Sketcher workbench.
pub fn sketcher_bench() -> Workbench {
    const SKETCH: &[&str] = &[
        "sketch.exit",
        "sketch.tool.point",
        "sketch.tool.line",
        "sketch.tool.profile",
        "sketch.tool.rectangle",
        "sketch.tool.centred_rectangle",
        "sketch.tool.circle",
        "sketch.tool.circle3",
        "sketch.tool.arc",
        "sketch.tool.arc3",
        "sketch.tool.ellipse",
        "sketch.tool.spline",
        "sketch.tool.constraint",
        "sketch.constraints_dialog",
        "sketch.construction",
    ];
    const CONSTRAINT: &[&str] = &[
        "sketch.exit",
        "sketch.tool.constraint",
        "sketch.constraints_dialog",
        "sketch.constrain.horizontal",
        "sketch.constrain.vertical",
        "sketch.constrain.coincidence",
        "sketch.constrain.concentricity",
        "sketch.constrain.tangency",
        "sketch.constrain.parallel",
        "sketch.constrain.perpendicular",
        "sketch.constrain.fix",
        "sketch.constrain.equal",
        "sketch.analysis",
    ];
    const OPERATION: &[&str] = &[
        "sketch.exit",
        "sketch.op.corner",
        "sketch.op.chamfer",
        "sketch.op.trim",
        "sketch.op.quick_trim",
        "sketch.op.break",
        "sketch.op.extend",
        "sketch.op.offset",
        "sketch.op.mirror",
        "sketch.op.symmetry",
        "sketch.op.translate",
        "sketch.op.rotate",
        "sketch.op.scale",
        "sketch.close_arc",
        "sketch.complement_arc",
    ];
    const EDIT: &[&str] = &[
        "sketch.exit",
        "sketch.construction",
        "sketch.tangent_arc",
        "sketch.delete",
        "edit.undo",
        "edit.redo",
    ];
    Workbench {
        id: SKETCHER.into(),
        label: "Sketcher".into(),
        sections: vec![
            Section::new("sketch", "Sketch", SKETCH),
            Section::new("constraint", "Constraints", CONSTRAINT),
            Section::new("operation", "Operations", OPERATION),
            Section::new("edit", "Edit", EDIT),
            Section::new("view", "View", VIEW),
            Section::new("tools", "Tools", TOOLS),
        ],
    }
}

/// The factory action-bar arrangement. It holds only commands that work.
pub fn action_bar() -> ActionBarLayout {
    let part = Workbench {
        id: "part_design".into(),
        label: "Part Design".into(),
        sections: vec![
            Section::new("standard", "Standard", STANDARD),
            Section::new("model", "Model", MODEL),
            Section::new("dress_up", "Dress-Up", DRESS_UP),
            Section::new("transform", "Transform", TRANSFORM),
            Section::new("review", "Review", REVIEW),
            Section::new("view", "View", VIEW),
            Section::new("tools", "Tools", TOOLS),
        ],
    };
    let assembly = Workbench {
        id: "assembly_design".into(),
        label: "Assembly Design".into(),
        sections: vec![
            Section::new("standard", "Standard", STANDARD),
            Section::new("assembly", "Assembly", ASSEMBLY),
            Section::new("view", "View", VIEW),
            Section::new("tools", "Tools", TOOLS),
        ],
    };
    ActionBarLayout {
        workbenches: vec![part, assembly, sketcher_bench()],
    }
}

/// Section shown when a workbench is first opened.
pub const FIRST_SECTIONS: &[(&str, &str)] =
    &[("part_design", "model"), ("assembly_design", "assembly")];
