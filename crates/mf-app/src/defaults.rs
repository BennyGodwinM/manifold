//! Every factory default of the shell, in one place: settings (colours, sizes,
//! behaviour), key bindings and the action-bar arrangement.

use colors::COLORS;
use sizes::SIZES;
mod colors;
mod sizes;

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
