//! Factory defaults of sub-element picking and of the tree's knowledge nodes.

use mf_cmd::{SettingDef, SettingError, Settings};

const FLAGS: &[(&str, &str, &str, bool)] = &[
    ("select.filter.faces", "3-D view", "Select faces", true),
    ("select.filter.edges", "3-D view", "Select edges", true),
    (
        "select.filter.vertices",
        "3-D view",
        "Select vertices",
        true,
    ),
    (
        "select.filter.features",
        "3-D view",
        "Select whole features",
        true,
    ),
    (
        "tree.show_parameters",
        "Interface",
        "Show parameters in the tree",
        true,
    ),
    (
        "tree.show_relations",
        "Interface",
        "Show relations in the tree",
        true,
    ),
];

const NUMBERS: &[(&str, &str, f64, f64, f64)] = &[
    (
        "view.pick.radius",
        "Picking reach around edges and vertices (points)",
        7.0,
        2.0,
        30.0,
    ),
    (
        "view.pick.face_opacity",
        "Highlighted face opacity",
        0.45,
        0.05,
        1.0,
    ),
    (
        "view.pick.edge_width",
        "Highlighted edge width",
        4.0,
        1.0,
        12.0,
    ),
    (
        "view.pick.vertex_size",
        "Highlighted vertex size",
        10.0,
        4.0,
        24.0,
    ),
];

pub fn define(settings: &mut Settings) -> Result<(), SettingError> {
    for &(id, category, label, default) in FLAGS {
        settings.define(SettingDef::bool(id, category, label, default))?;
    }
    for &(id, label, default, min, max) in NUMBERS {
        settings.define(SettingDef::float(id, "3-D view", label, default, min, max))?;
    }
    Ok(())
}
