//! The Sketcher commands. Every tool button, key and scripted action of the
//! workbench is one of these.

use mf_cmd::{Args, CommandError};
use mf_math::DVec2;
use serde_json::Value;

use super::{Registry, add, failed};
use crate::sketcher::{self, Tool};
use crate::state::AppState;
use crate::strings::tr;

/// `(tool, label, tooltip, icon)`.
const TOOLS: [(Tool, &str, &str, &str); 11] = [
    (Tool::Point, "Point", "Sketch point", "sk_point"),
    (Tool::Line, "Line", "Line between two points", "sk_line"),
    (
        Tool::Profile,
        "Profile",
        "Connected lines and tangent arcs",
        "sk_profile",
    ),
    (
        Tool::Rectangle,
        "Rectangle",
        "Rectangle from two corners",
        "sk_rect",
    ),
    (
        Tool::CentredRectangle,
        "Centred Rectangle",
        "Rectangle from its centre and a corner",
        "sk_rect_c",
    ),
    (
        Tool::Circle,
        "Circle",
        "Circle from centre and point",
        "sk_circle",
    ),
    (
        Tool::Circle3,
        "3-Point Circle",
        "Circle through three points",
        "sk_circle3",
    ),
    (Tool::Arc, "Arc", "Arc from centre, start and end", "sk_arc"),
    (
        Tool::Arc3,
        "3-Point Arc",
        "Arc through three points",
        "sk_arc3",
    ),
    (
        Tool::Ellipse,
        "Ellipse",
        "Ellipse from centre and axes",
        "sk_ellipse",
    ),
    (Tool::Spline, "Spline", "Curve through points", "sk_spline"),
];

/// The command of a tool.
pub fn tool_command(tool: Tool) -> String {
    format!("sketch.tool.{}", tool.id())
}

fn point(args: &Args) -> Result<(DVec2, bool), CommandError> {
    let number = |name: &str| args.get(name).and_then(Value::as_f64);
    match (number("h"), number("v")) {
        (Some(h), Some(v)) => {
            let suspended = args.get("free").and_then(Value::as_bool) == Some(true);
            Ok((DVec2::new(h, v), suspended))
        }
        _ => Err(failed(tr("sketch.error.bad_point"))),
    }
}

fn editing(s: &AppState) -> Result<(), CommandError> {
    s.sketch
        .is_some()
        .then_some(())
        .ok_or_else(|| failed(tr("sketch.error.not_editing")))
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    let row = (
        "part.sketch",
        "Sketch",
        "Draw a sketch on a plane or planar face",
        "sketch",
    );
    add(r, row, |s, args| sketcher::start(s, args).map_err(failed))?;
    let row = (
        "sketch.enter",
        "Edit Sketch",
        "Open a sketch in the Sketcher",
        "sketch",
    );
    add(r, row, |s, args| {
        let node = args.get("node").and_then(Value::as_u64).map(mf_doc::NodeId);
        let node = node.or_else(|| s.selection().first().copied());
        let node = node.ok_or_else(|| failed(tr("sketch.error.not_a_sketch")))?;
        sketcher::enter(s, node).map_err(failed)
    })?;
    let row = (
        "sketch.exit",
        "Exit Workbench",
        "Leave the Sketcher",
        "sk_exit",
    );
    add(r, row, |s, _| {
        sketcher::exit(s);
        Ok(())
    })?;
    for (tool, label, tooltip, icon) in TOOLS {
        let id: &'static str = Box::leak(tool_command(tool).into_boxed_str());
        add(r, (id, label, tooltip, icon), move |s, args| {
            sketcher::remember(s, id);
            let repeat = args.get("repeat").and_then(Value::as_bool) == Some(true);
            sketcher::set_tool(s, tool, repeat).map_err(failed)
        })?;
    }
    let row = (
        "sketch.construction",
        "Construction",
        "Construction or standard geometry: new and selected",
        "sk_construction",
    );
    add(r, row, |s, _| {
        sketcher::toggle_construction(s).map_err(failed)
    })?;
    let row = (
        "sketch.tangent_arc",
        "Tangent Arc",
        "Continue the profile with a tangent arc, or with a line again",
        "sk_tangent_arc",
    );
    add(r, row, |s, _| {
        sketcher::toggle_tangent_arc(s).map_err(failed)
    })?;
    let row = (
        "sketch.delete",
        "Delete",
        "Delete the selected geometry and constraints",
        "delete",
    );
    add(r, row, |s, _| sketcher::delete_chosen(s).map_err(failed))?;
    let row = (
        "sketch.select",
        "Select Geometry",
        "Select sketch entities by id",
        "feature",
    );
    add(r, row, |s, args| {
        let ids: Vec<u64> = args
            .get("ids")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        sketcher::select_entities(s, &ids).map_err(failed)
    })?;
    let row = (
        "sketch.hover",
        "Point At",
        "Move the tool's pointer to sketch coordinates",
        "point",
    );
    add(r, row, |s, args| {
        editing(s)?;
        let (at, free) = point(args)?;
        sketcher::hover(s, at, free);
        Ok(())
    })?;
    let row = (
        "sketch.click",
        "Click At",
        "A click of the tool at sketch coordinates",
        "point",
    );
    add(r, row, |s, args| {
        editing(s)?;
        let (at, free) = point(args)?;
        match sketcher::click(s, at, free).map_err(failed)? {
            Some((command, args)) => crate::doc::run::run(s, &command, &args)
                .map(drop)
                .map_err(failed),
            None => Ok(()),
        }
    })?;
    let row = (
        "sketch.repeat",
        "Repeat Tool",
        "Start the last Sketcher tool again",
        "sk_line",
    );
    add(r, row, |s, _| {
        editing(s)?;
        sketcher::repeat(s).map_err(failed)
    })?;
    let row = (
        "sketch.finish",
        "Finish",
        "End the spline or profile",
        "feature",
    );
    add(r, row, |s, _| {
        editing(s)?;
        let ops = sketcher::finish(s);
        sketcher::apply(s, ops).map_err(failed)
    })
}
