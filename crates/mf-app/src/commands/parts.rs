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
        ("part.sketch", "Sketch", "Draw a sketch (planned)", "sketch"),
    ),
    (
        "part_design",
        "model",
        "Model",
        ("part.pad", "Pad", "Extrude a profile (planned)", "pad"),
    ),
    (
        "part_design",
        "model",
        "Model",
        (
            "part.pocket",
            "Pocket",
            "Remove material (planned)",
            "pocket",
        ),
    ),
    (
        "part_design",
        "model",
        "Model",
        (
            "part.shaft",
            "Shaft",
            "Revolve a profile (planned)",
            "shaft",
        ),
    ),
    (
        "part_design",
        "model",
        "Model",
        (
            "part.groove",
            "Groove",
            "Remove a revolved profile (planned)",
            "groove",
        ),
    ),
    (
        "part_design",
        "model",
        "Model",
        ("part.hole", "Hole", "Drill a hole (planned)", "hole"),
    ),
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
        "transform",
        "Transform",
        (
            "part.mirror",
            "Mirror",
            "Mirror about a plane (planned)",
            "mirror",
        ),
    ),
    (
        "part_design",
        "transform",
        "Transform",
        (
            "part.pattern",
            "Pattern",
            "Repeat features (planned)",
            "pattern",
        ),
    ),
    (
        "part_design",
        "refine",
        "Refine",
        (
            "part.fillet",
            "Edge Fillet",
            "Round edges (planned)",
            "fillet",
        ),
    ),
    (
        "part_design",
        "refine",
        "Refine",
        (
            "part.chamfer",
            "Chamfer",
            "Bevel edges (planned)",
            "chamfer",
        ),
    ),
    (
        "part_design",
        "refine",
        "Refine",
        ("part.shell", "Shell", "Hollow a body (planned)", "shell"),
    ),
    (
        "part_design",
        "refine",
        "Refine",
        ("part.draft", "Draft", "Taper faces (planned)", "draft"),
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
    for &(_, _, _, row) in PLANNED {
        r.register_when(
            meta(row),
            |_| false,
            |_, _| Err(failed(tr("ui.error.planned"))),
        )?;
    }
    Ok(())
}
