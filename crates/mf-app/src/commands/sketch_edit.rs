//! The Sketcher commands that constrain, dimension and operate on existing
//! geometry.

use tables::*;
mod tables;

use mf_cmd::{Args, CommandError};
use mf_math::DVec2;
use serde_json::Value;

use super::{Registry, add, failed, text_arg};
use crate::sketcher::{self, Geo, Op};
use crate::strings::tr;

fn repeating(args: &Args) -> bool {
    args.get("repeat").and_then(Value::as_bool) == Some(true)
}

fn ids(args: &Args, name: &str) -> Vec<u64> {
    args.get(name)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

fn constraint_tool(r: &mut Registry) -> Result<(), CommandError> {
    let row = (
        "sketch.tool.constraint",
        "Constraint",
        "Dimension one or two elements and place the value",
        "sk_constraint",
    );
    add(r, row, |s, args| {
        sketcher::remember(s, "sketch.tool.constraint");
        sketcher::constraint_tool(s, repeating(args)).map_err(failed)
    })?;
    for (id, label, tooltip) in [
        ("auto", "Aligned", "Measure along the elements"),
        ("horizontal", "Horizontal Measure", "Measure horizontally"),
        ("vertical", "Vertical Measure", "Measure vertically"),
        ("radius", "Radius", "Dimension the radius"),
        ("diameter", "Diameter", "Dimension the diameter"),
        (
            "reference",
            "Reference Dimension",
            "Measure without driving",
        ),
    ] {
        let command: &'static str = Box::leak(format!("sketch.dim.{id}").into_boxed_str());
        add(
            r,
            (command, label, tooltip, "sk_constraint"),
            move |s, _| sketcher::dimension_option(s, id).map_err(failed),
        )?;
    }
    for (id, label, tooltip) in [
        (
            "reference",
            "Add as Reference",
            "Add the dimension as a measured one",
        ),
        ("add", "Add Anyway", "Add it although it over-constrains"),
        ("cancel", "Do Not Add", "Leave the sketch as it is"),
    ] {
        let command: &'static str = Box::leak(format!("sketch.offer.{id}").into_boxed_str());
        add(
            r,
            (command, label, tooltip, "sk_constraint"),
            move |s, _| {
                let command = sketcher::answer_offer(s, id).map_err(failed)?;
                match command {
                    Some((command, args)) => crate::doc::run::run(s, &command, &args)
                        .map(drop)
                        .map_err(failed),
                    None => Ok(()),
                }
            },
        )?;
    }
    Ok(())
}

fn geometric(r: &mut Registry) -> Result<(), CommandError> {
    let row = (
        "sketch.constraints_dialog",
        "Constraints Defined in Dialog Box",
        "Choose geometric constraints for the selection",
        "sk_dialog",
    );
    add(r, row, |s, _| {
        sketcher::toggle_constraint_dialog(s).map_err(failed)
    })?;
    let row = (
        "sketch.constrain",
        "Constrain Selection",
        "Add the named geometric constraints as one step",
        "sk_dialog",
    );
    add(r, row, |s, args| {
        let kinds: Vec<String> = args
            .get("kinds")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let geos: Option<Vec<Geo>> = kinds.iter().map(|k| Geo::from_id(k)).collect();
        let geos = geos
            .filter(|g| !g.is_empty())
            .ok_or_else(|| failed(tr("sketch.error.cannot_constrain")))?;
        sketcher::constrain(s, &geos).map_err(failed)
    })?;
    for (geo, row) in DIRECT {
        add(r, row, move |s, _| {
            sketcher::constrain(s, &[geo]).map_err(failed)
        })?;
    }
    Ok(())
}

fn dimensions(r: &mut Registry) -> Result<(), CommandError> {
    let row = (
        "sketch.edit_dimension",
        "Edit Dimension",
        "Change the value or formula of a dimension",
        "sk_constraint",
    );
    add(r, row, |s, args| {
        let id = args.get("constraint").and_then(Value::as_u64);
        sketcher::open_editor(s, id).map_err(failed)
    })?;
    let row = (
        "sketch.set_dimension",
        "Set Dimension",
        "Give a dimension a value or a formula",
        "sk_constraint",
    );
    add(r, row, |s, args| {
        let id = args.get("constraint").and_then(Value::as_u64);
        let text = text_arg(args, "text").map(str::to_owned);
        let (Some(id), Some(text)) = (id, text) else {
            return Err(failed(tr("sketch.error.bad_value")));
        };
        sketcher::set_dimension(s, mf_sketch::ConstraintId(id), &text).map_err(failed)
    })?;
    let row = (
        "sketch.reference",
        "Driving or Reference",
        "Make the selected dimension measured, or driving again",
        "sk_constraint",
    );
    add(r, row, |s, _| sketcher::toggle_reference(s).map_err(failed))?;
    let row = (
        "sketch.select_constraints",
        "Select Constraints",
        "Select sketch constraints by id",
        "sk_constraint",
    );
    add(r, row, |s, args| {
        sketcher::choose(s, &ids(args, "ids")).map_err(failed)
    })?;
    let row = (
        "sketch.analysis",
        "Sketch Analysis",
        "Open profiles, lone points, doubled geometry and clashing constraints",
        "sk_analysis",
    );
    add(r, row, |s, _| sketcher::toggle_analysis(s).map_err(failed))?;
    let row = (
        "sketch.analysis.select",
        "Select Analysis Row",
        "Select what a row of Sketch Analysis names",
        "sk_analysis",
    );
    add(r, row, |s, args| {
        let row = args.get("row").and_then(Value::as_u64).unwrap_or_default();
        sketcher::analysis_select(s, row as usize).map_err(failed)
    })
}

fn operations(r: &mut Registry) -> Result<(), CommandError> {
    for (op, row) in OPERATIONS {
        let command = row.0;
        add(r, row, move |s, args| {
            sketcher::remember(s, command);
            sketcher::operate(s, op, repeating(args)).map_err(failed)
        })?;
    }
    let row = (
        "sketch.close_arc",
        "Close Arc",
        "Make the selected arc a full circle",
        "sk_circle",
    );
    add(r, row, |s, _| {
        sketcher::arc_operation(s, "close_arc").map_err(failed)
    })?;
    let row = (
        "sketch.complement_arc",
        "Complement",
        "Replace the selected arc by the rest of its circle",
        "sk_arc",
    );
    add(r, row, |s, _| {
        sketcher::arc_operation(s, "complement_arc").map_err(failed)
    })?;
    for (id, label, direction) in [
        ("left", "Nudge Left", DVec2::NEG_X),
        ("right", "Nudge Right", DVec2::X),
        ("up", "Nudge Up", DVec2::Y),
        ("down", "Nudge Down", DVec2::NEG_Y),
    ] {
        let command: &'static str = Box::leak(format!("sketch.nudge.{id}").into_boxed_str());
        let row = (
            command,
            label,
            "Move the selected geometry one step",
            "point",
        );
        add(r, row, move |s, _| {
            sketcher::nudge(s, direction).map_err(failed)
        })?;
    }
    Ok(())
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    constraint_tool(r)?;
    geometric(r)?;
    dimensions(r)?;
    operations(r)
}
