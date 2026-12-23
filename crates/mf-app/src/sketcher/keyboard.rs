//! Selecting sketch elements by keyboard: `]` and `[` (and the arrows of
//! picking mode) step through them, Enter selects and Shift+Enter adds.

use mf_sketch::{EntityId, Geometry};

use super::model::{Model, ORIGIN};
use crate::state::AppState;
use crate::strings::{tr, tr_args};

/// Every element in the order of its creation, then the origin if no point
/// stands there.
fn elements(model: &Model) -> Vec<EntityId> {
    let mut out: Vec<EntityId> = model.sketch.entities().map(|(id, _)| id).collect();
    if model.origin.is_none() {
        out.push(ORIGIN);
    }
    out
}

/// "Line #4".
fn name(model: &Model, id: EntityId) -> String {
    let Ok(entity) = model.sketch.entity(id) else {
        return tr("sketch.element.origin");
    };
    if model.origin == Some(id) {
        return tr("sketch.element.origin");
    }
    let key = match entity.geometry {
        Geometry::Point { .. } => "sketch.element.point",
        Geometry::Line { .. } => "sketch.element.line",
        Geometry::Circle { .. } => "sketch.element.circle",
        Geometry::Arc { .. } => "sketch.element.arc",
        Geometry::Ellipse { .. } | Geometry::EllipseArc { .. } => "sketch.element.ellipse",
        _ => "sketch.element.spline",
    };
    tr_args(key, &[("id", &id.0.to_string())])
}

/// Highlights the element `by` places further on.
pub fn cycle(s: &mut AppState, by: isize) -> Result<(), String> {
    let k = s
        .sketch
        .as_deref_mut()
        .ok_or_else(|| tr("sketch.error.not_editing"))?;
    if k.tool.is_some() || k.extra.mode.is_some() {
        return Err(tr("sketch.error.end_tool"));
    }
    let all = elements(&k.model);
    let count = isize::try_from(all.len()).unwrap_or_default();
    if count == 0 {
        return Err(tr("pick.error.nothing"));
    }
    let from = k.hover.and_then(|h| all.iter().position(|&e| e == h));
    let from = from.filter(|_| s.picks.cycle.is_some());
    let next = match from.and_then(|i| isize::try_from(i).ok()) {
        Some(at) => (at + by).rem_euclid(count),
        None if by > 0 => 0,
        None => count - 1,
    };
    let next = usize::try_from(next).unwrap_or_default();
    let Some(&id) = all.get(next) else {
        return Ok(());
    };
    k.hover = Some(id);
    k.extra.hover_constraint = None;
    s.picks.cycle = Some(next);
    s.prompt = tr_args("pick.prompt.hover", &[("name", &name(&k.model, id))]);
    Ok(())
}

/// Selects the highlighted element, or with `toggle` adds or removes it.
pub fn take_element(s: &mut AppState, toggle: bool) -> Result<(), String> {
    let k = s
        .sketch
        .as_deref_mut()
        .ok_or_else(|| tr("sketch.error.not_editing"))?;
    let id = k.hover.ok_or_else(|| tr("pick.error.nothing"))?;
    if !toggle {
        k.selection.clear();
        k.extra.chosen.clear();
    }
    if !k.selection.remove(&id) {
        k.selection.insert(id);
    }
    k.extra.follow(&k.selection);
    let count = k.selection.len().to_string();
    let name = name(&k.model, id);
    s.prompt = tr_args(
        "sketch.prompt.picked",
        &[("name", &name), ("count", &count)],
    );
    Ok(())
}
