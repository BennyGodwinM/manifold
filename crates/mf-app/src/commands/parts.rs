//! The Part Design commands that open a feature panel, and the commands that
//! are planned but not built yet.

use mf_cmd::{Args, CommandError};
use serde_json::Value;

use super::{Registry, Row, add, failed, meta};
use crate::doc::run::run;
use crate::state::AppState;
use crate::strings::tr;

/// `(command id, feature kind, label, tooltip)`.
pub const PRIMITIVES: &[(&str, &str, &str, &str)] = &[
    ("part.block", "prim.block", "Block", "Create a block"),
    (
        "part.cylinder",
        "prim.cylinder",
        "Cylinder",
        "Create a cylinder",
    ),
    ("part.cone", "prim.cone", "Cone", "Create a cone"),
    ("part.sphere", "prim.sphere", "Sphere", "Create a sphere"),
    ("part.torus", "prim.torus", "Torus", "Create a torus"),
    ("part.prism", "prim.prism", "Prism", "Extrude a polygon"),
    (
        "part.plane",
        "ref.plane",
        "Plane",
        "Create a reference plane",
    ),
];

/// `(workbench, section, section label, command)` of the planned commands.
pub const PLANNED: &[(&str, &str, &str, Row)] = &[
    (
        "part_design",
        "model",
        "Model",
        ("part.point", "Point", "Reference point (planned)", "point"),
    ),
    (
        "part_design",
        "model",
        "Model",
        ("part.line", "Line", "Reference line (planned)", "line"),
    ),
    (
        "part_design",
        "transform",
        "Transform",
        (
            "part.translate",
            "Translate",
            "Move a body (planned)",
            "translate",
        ),
    ),
    (
        "part_design",
        "transform",
        "Transform",
        ("part.rotate", "Rotate", "Turn a body (planned)", "rotate"),
    ),
    (
        "part_design",
        "transform",
        "Transform",
        ("part.scale", "Scale", "Resize a body (planned)", "scale"),
    ),
    (
        "part_design",
        "review",
        "Review",
        (
            "review.section",
            "Section",
            "Cut the view (planned)",
            "section",
        ),
    ),
    (
        "assembly_design",
        "assembly",
        "Assembly",
        (
            "asm.constraint",
            "Constraint",
            "Constrain components (planned)",
            "constraint",
        ),
    ),
];

/// The features with a definition panel; the command id is the feature kind.
const FEATURES: &[Row] = &[
    ("part.pad", "Pad", "Extrude a profile", "pad"),
    (
        "part.pocket",
        "Pocket",
        "Remove an extruded profile",
        "pocket",
    ),
    ("part.shaft", "Shaft", "Revolve a profile", "shaft"),
    (
        "part.groove",
        "Groove",
        "Remove a revolved profile",
        "groove",
    ),
    ("part.hole", "Hole", "Drill a hole in a face", "hole"),
    ("part.fillet", "Edge Fillet", "Round edges", "fillet"),
    ("part.chamfer", "Chamfer", "Bevel edges", "chamfer"),
    ("part.draft", "Draft Angle", "Taper faces", "draft"),
    ("part.shell", "Shell", "Hollow the solid", "shell"),
    (
        "part.thickness",
        "Thickness",
        "Move faces in or out",
        "thickness",
    ),
    (
        "part.rect_pattern",
        "Rectangular Pattern",
        "Repeat features in rows",
        "rect_pattern",
    ),
    (
        "part.circ_pattern",
        "Circular Pattern",
        "Repeat features around an axis",
        "circ_pattern",
    ),
    ("part.mirror", "Mirror", "Mirror about a plane", "mirror"),
];

/// Without arguments the panel opens; with any the feature is inserted.
fn insert(s: &mut AppState, kind: &str, args: &Args) -> Result<(), String> {
    if args.is_empty() {
        return crate::panel::open_insert(s, kind);
    }
    let mut args = args.clone();
    args.insert("kind".to_owned(), Value::from(kind));
    run(s, "feature.insert", &args).map(drop)
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    for &(id, kind, label, tooltip) in PRIMITIVES {
        let icon = kind.rsplit('.').next().unwrap_or("feature");
        add(r, (id, label, tooltip, icon), move |s, args| {
            insert(s, kind, args).map_err(failed)
        })?;
    }
    for &(id, label, tooltip, icon) in FEATURES {
        add(r, (id, label, tooltip, icon), move |s, args| {
            insert(s, id, args).map_err(failed)
        })?;
    }
    for &(_, _, _, row) in PLANNED {
        r.register_when(
            meta(row),
            |_| false,
            |_, _| Err(failed(tr("ui.error.planned"))),
        )?;
    }
    Ok(())
}
