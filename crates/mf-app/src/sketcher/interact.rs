//! Starting and clicking the constraint and operation tools.

use mf_math::DVec2;
use serde_json::{Value, json};

use super::constrain::{self, Command};
use super::extra::Mode;
use super::operate::{Choices, Op, Operation, Outcome};
use super::{Sketcher, edit_args, number, tolerance};
use crate::state::AppState;
use crate::strings::tr;

pub(super) fn editing(s: &mut AppState) -> Result<&mut Sketcher, String> {
    s.sketch
        .as_deref_mut()
        .ok_or_else(|| tr("sketch.error.not_editing"))
}

pub fn choices(s: &AppState) -> Choices {
    let text = |id: &str| s.config.settings.get_str(id).unwrap_or_default().to_owned();
    let on = |id: &str| s.config.settings.get_bool(id).unwrap_or_default();
    Choices {
        corner_trim: text("sketch.corner.trim"),
        two_lengths: text("sketch.chamfer.mode") == "two_lengths",
        chamfer_angle: number(s, "sketch.chamfer.angle"),
        trim_both: on("sketch.trim.both"),
        keep_piece: on("sketch.quick_trim.keep"),
        offset_both: on("sketch.offset.both"),
        duplicate: on("sketch.transform.duplicate"),
        mirror_symmetry: on("sketch.mirror.symmetry"),
        tol: tolerance(s),
    }
}

/// Starts an operation tool on what is selected; asking for the active one
/// again (and not to repeat) stops it.
pub fn operate(s: &mut AppState, op: Op, repeat: bool) -> Result<(), String> {
    let c = choices(s);
    let k = editing(s)?;
    let same = matches!(&k.extra.mode, Some(Mode::Operate(o)) if o.op == op);
    k.extra.follow(&k.selection);
    let selected = k.extra.order.clone();
    k.tool = None;
    k.snap = None;
    k.drag = None;
    k.extra.chosen.clear();
    k.extra.mode = None;
    if !same || repeat {
        let tool = Operation::new(op, repeat, &selected);
        k.typed.show(tool.fields(&c));
        k.typed.clear();
        let prompt = tool.prompt();
        k.selection.clear();
        k.extra.mode = Some(Mode::Operate(tool));
        s.prompt = tr(&prompt);
    } else {
        s.prompt = tr("sketch.prompt.select");
    }
    Ok(())
}

/// What a click of an operation tool does at `at`.
fn operate_click(s: &mut AppState, at: DVec2) -> Result<Option<Command>, String> {
    let c = choices(s);
    let units = s.units();
    let reach = number(s, "size.sketch_pick");
    let Some(k) = s.sketch.as_deref_mut() else {
        return Ok(None);
    };
    let Some(Mode::Operate(tool)) = &k.extra.mode else {
        return Ok(None);
    };
    k.typed.show(tool.fields(&c));
    let locks = k.typed.locks(units);
    match tool.click(&k.model, at, reach * k.scale, &locks, &c)? {
        Outcome::Nothing => Ok(None),
        Outcome::Take(next) => {
            k.typed.show(next.fields(&c));
            k.typed.clear();
            s.prompt = tr(&next.prompt());
            k.extra.mode = Some(Mode::Operate(next));
            Ok(None)
        }
        Outcome::Run(ops) => {
            // Tried first, so that the tool stays when the operation fails.
            let mut trial = k.model.sketch.clone();
            mf_session::preview_sketch_ops(&mut trial, &ops, &c.tol, usize::MAX)
                .map_err(|e| e.to_string())?;
            let command = ("sketch.edit".to_owned(), edit_args(k.node, ops));
            let mut next = tool.clone();
            next.reset();
            k.typed.clear();
            if next.repeat {
                s.prompt = tr(&next.prompt());
                k.extra.mode = Some(Mode::Operate(next));
            } else {
                s.prompt = tr("sketch.prompt.select");
                k.extra.mode = None;
            }
            Ok(Some(command))
        }
    }
}

/// A click of whichever tool works on existing elements.
pub fn click(s: &mut AppState, at: DVec2) -> Result<Option<Command>, String> {
    match s.sketch.as_deref().and_then(|k| k.extra.mode.as_ref()) {
        Some(Mode::Constrain(_)) => constrain::click(s, at),
        Some(Mode::Operate(_)) => operate_click(s, at),
        None => Ok(None),
    }
}

/// What the tool in hand would do at the pointer.
pub fn planned(s: &AppState) -> Option<Vec<Value>> {
    let k = s.sketch.as_deref()?;
    let Some(Mode::Operate(tool)) = &k.extra.mode else {
        return None;
    };
    let c = choices(s);
    let locks = k.typed.locks(s.units());
    let reach = number(s, "size.sketch_pick") * k.scale;
    match tool.click(&k.model, k.cursor?, reach, &locks, &c) {
        Ok(Outcome::Run(ops)) => Some(ops),
        _ => None,
    }
}

/// Moves the selected geometry by one step, as a drag would.
pub fn nudge(s: &mut AppState, direction: DVec2) -> Result<(), String> {
    let step = number(s, "sketch.nudge_step");
    let k = editing(s)?;
    let mut points = std::collections::BTreeSet::new();
    for &id in &k.selection {
        match k.model.sketch.entity(id) {
            Ok(e) if k.model.sketch.point(id).is_err() => points.extend(e.geometry.points()),
            Ok(_) => {
                points.insert(id);
            }
            Err(_) => {}
        }
    }
    let ops: Vec<Value> = points
        .into_iter()
        .filter_map(|p| Some((p, k.model.point(p)?)))
        .map(|(p, at)| json!({"op": "drag", "point": p, "to": at + direction * step}))
        .collect();
    if ops.is_empty() {
        return Err(tr("sketch.error.nothing_selected"));
    }
    super::apply(s, ops)
}

/// Closes or complements the selected arc.
pub fn arc_operation(s: &mut AppState, op: &str) -> Result<(), String> {
    let k = editing(s)?;
    let arcs: Vec<Value> = k
        .selection
        .iter()
        .filter(|&&id| {
            k.model
                .sketch
                .entity(id)
                .is_ok_and(|e| matches!(e.geometry, mf_sketch::Geometry::Arc { .. }))
        })
        .map(|&id| json!({"op": op, "entity": id}))
        .collect();
    if arcs.is_empty() {
        return Err(tr("sketch.error.need_arc"));
    }
    super::apply(s, arcs)
}
