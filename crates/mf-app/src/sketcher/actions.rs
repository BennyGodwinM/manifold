//! What the pointer, the keys and the commands do to the sketch being edited.

use mf_math::DVec2;
use mf_sketch::EntityId;

use super::model::ORIGIN;
use serde_json::{Value, json};

use super::constrain::Command;
use super::snap::Snapper;
use super::tools::{Active, Tool};
use super::{Sketcher, apply, edit_args, grid_step, interact, kinds_of, number, options};
use crate::state::AppState;
use crate::strings::tr;

fn editing(s: &mut AppState) -> Result<&mut Sketcher, String> {
    s.sketch
        .as_deref_mut()
        .ok_or_else(|| tr("sketch.error.not_editing"))
}

fn prompt_of(s: &mut AppState) {
    let Some(k) = &s.sketch else { return };
    s.prompt = match &k.tool {
        Some(active) => tr(&active.prompt()),
        None => tr("sketch.prompt.select"),
    };
}

/// Starts a tool; the active tool asked for again (and not to repeat) stops.
pub fn set_tool(s: &mut AppState, tool: Tool, repeat: bool) -> Result<(), String> {
    s.picks.cycle = None;
    let k = editing(s)?;
    k.extra.mode = None;
    k.extra.chosen.clear();
    let same = k.tool.as_ref().is_some_and(|a| a.tool == tool);
    k.tool = (!same || repeat).then(|| Active::new(tool, repeat));
    if let Some(active) = &k.tool {
        k.typed.show(active.fields());
        k.typed.clear();
        k.selection.clear();
    }
    k.snap = None;
    k.drag = None;
    prompt_of(s);
    Ok(())
}

/// Escape: the tool, then the selection.
pub fn escape(s: &mut AppState) {
    s.sketch_pick = false;
    if let Some(k) = s.sketch.as_deref_mut() {
        // One thing at a time: what is open, the tool, then the selection.
        if k.extra.editor.take().is_none()
            && k.extra.offer.take().is_none()
            && k.drag.take().is_none()
            && k.extra.label_drag.take().is_none()
            && k.tool.take().is_none()
            && k.extra.mode.take().is_none()
            && k.extra.dialog.take().is_none()
        {
            k.selection.clear();
            k.extra.chosen.clear();
        }
        k.snap = None;
        k.marquee = None;
        prompt_of(s);
    } else {
        s.prompt = tr("ui.prompt.idle");
    }
}

/// The pointer is at `at`: where would the next point go?
pub fn hover(s: &mut AppState, at: DVec2, suspended: bool) {
    let units = s.units();
    let kinds = kinds_of(s);
    let reach_points = number(s, "sketch.snap.distance");
    let angle = number(s, "sketch.snap.angle").to_radians();
    let grid = grid_step(s);
    let Some(k) = s.sketch.as_deref_mut() else {
        return;
    };
    k.cursor = Some(at);
    let Some(active) = &mut k.tool else {
        k.snap = None;
        return;
    };
    let snapper = Snapper {
        model: &k.model,
        kinds,
        reach: reach_points * k.scale,
        angle,
        grid,
        off: suspended,
    };
    k.typed.show(active.fields());
    let locks = k.typed.locks(units);
    k.snap = Some(active.snap(&snapper, at, &locks));
}

/// A click of the tool in hand at `at`. Returns the command to run.
pub fn click(s: &mut AppState, at: DVec2, suspended: bool) -> Result<Option<Command>, String> {
    if s.sketch.as_deref().is_some_and(|k| k.extra.mode.is_some()) {
        if let Some(k) = s.sketch.as_deref_mut() {
            k.cursor = Some(at);
        }
        return interact::click(s, at);
    }
    let ops = draw_click(s, at, suspended);
    let node = s.sketch.as_deref().map(|k| k.node);
    Ok(node
        .filter(|_| !ops.is_empty())
        .map(|node| ("sketch.edit".to_owned(), edit_args(node, ops))))
}

/// A click of the drawing tool.
fn draw_click(s: &mut AppState, at: DVec2, suspended: bool) -> Vec<Value> {
    hover(s, at, suspended);
    let units = s.units();
    let Some(o) = s.sketch.as_deref().map(|k| options(s, k)) else {
        return Vec::new();
    };
    let Some(k) = s.sketch.as_deref_mut() else {
        return Vec::new();
    };
    let (Some(active), Some(snap)) = (&mut k.tool, k.snap.clone()) else {
        return Vec::new();
    };
    let locks = k.typed.locks(units);
    let stage = active.stage();
    let out = active.click(&k.model.sketch, snap, &locks, &o);
    if active.stage() != stage || !out.ops.is_empty() {
        k.typed.clear();
    }
    if out.done {
        finished(k);
    }
    if let Some(active) = &k.tool {
        k.typed.show(active.fields());
    }
    prompt_of(s);
    out.ops
}

/// After a shape: repeat the tool or put it down.
fn finished(k: &mut Sketcher) {
    k.snap = None;
    if k.tool.as_ref().is_some_and(|a| !a.repeat) {
        k.tool = None;
    } else if let Some(active) = &mut k.tool {
        active.reset();
    }
}

/// Ends a spline or a profile (double click or Enter).
pub fn finish(s: &mut AppState) -> Vec<Value> {
    let Some(o) = s.sketch.as_deref().map(|k| options(s, k)) else {
        return Vec::new();
    };
    let Some(k) = s.sketch.as_deref_mut() else {
        return Vec::new();
    };
    let Some(active) = &mut k.tool else {
        return Vec::new();
    };
    let out = active.finish(&k.model.sketch, &o);
    if out.done {
        finished(k);
    }
    prompt_of(s);
    out.ops
}

/// Notes the command of a tool, to start it again.
pub fn remember(s: &mut AppState, command: &str) {
    if let Some(k) = s.sketch.as_deref_mut() {
        k.extra.last_tool = Some(command.to_owned());
    }
}

const TOOLS: [Tool; 11] = [
    Tool::Point,
    Tool::Line,
    Tool::Profile,
    Tool::Rectangle,
    Tool::CentredRectangle,
    Tool::Circle,
    Tool::Circle3,
    Tool::Arc,
    Tool::Arc3,
    Tool::Ellipse,
    Tool::Spline,
];

/// Starts the last tool again.
pub fn repeat(s: &mut AppState) -> Result<(), String> {
    let command = editing(s)?.extra.last_tool.clone();
    let command = command.ok_or_else(|| tr("sketch.error.no_tool"))?;
    if command == "sketch.tool.constraint" {
        return super::constrain::start(s, true);
    }
    if let Some(op) = super::Op::ALL
        .into_iter()
        .find(|o| command == format!("sketch.op.{}", o.id()))
    {
        return super::interact::operate(s, op, true);
    }
    let tool = TOOLS
        .into_iter()
        .find(|t| command == format!("sketch.tool.{}", t.id()));
    let tool = tool.ok_or_else(|| tr("sketch.error.no_tool"))?;
    set_tool(s, tool, true)
}

/// Switches a profile between line and tangent arc.
pub fn toggle_tangent_arc(s: &mut AppState) -> Result<(), String> {
    let k = editing(s)?;
    let Some(active) = &mut k.tool else {
        return Err(tr("sketch.error.need_profile"));
    };
    if active.tool != Tool::Profile {
        return Err(tr("sketch.error.need_profile"));
    }
    active.tangent_arc = !active.tangent_arc;
    k.typed.show(active.fields());
    k.snap = None;
    prompt_of(s);
    Ok(())
}

/// Construction or standard: for new geometry, and for the selection.
pub fn toggle_construction(s: &mut AppState) -> Result<(), String> {
    let k = editing(s)?;
    let chosen: Vec<EntityId> = k.selection.iter().copied().collect();
    if chosen.is_empty() {
        k.construction = !k.construction;
        return Ok(());
    }
    let construction = |id: &EntityId| k.model.sketch.entity(*id).is_ok_and(|e| e.construction);
    let on = !chosen.iter().all(construction);
    k.construction = on;
    let ops = chosen
        .iter()
        .map(|id| json!({"op": "set_construction", "entity": id, "on": on}))
        .collect();
    apply(s, ops)
}

/// Replaces the selection by entity ids.
pub fn select_entities(s: &mut AppState, ids: &[u64]) -> Result<(), String> {
    let k = editing(s)?;
    let known = |&i: &EntityId| i == ORIGIN || k.model.sketch.entity(i).is_ok();
    let order: Vec<EntityId> = ids.iter().map(|&i| EntityId(i)).filter(known).collect();
    k.selection = order.iter().copied().collect();
    k.extra.order = order;
    k.extra.chosen.clear();
    Ok(())
}
