//! The Constraint tool (click one or two elements, then where the value goes),
//! and the offer of a reference dimension when a new one would over-constrain.

use mf_cmd::Args;
use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintKind, EntityId, Sketch, SolverOptions};
use serde_json::{Value, json};

use super::build::Builder;
use super::extra::{Mode, pick_at};
use super::measure::{Measure, Proposal, anchor, propose};
use super::model::{Model, ORIGIN};
use super::{Sketcher, edit_args, number, tolerance};
use crate::state::AppState;
use crate::strings::tr;

#[derive(Debug, Clone, Default)]
pub struct Constraining {
    pub repeat: bool,
    pub picks: Vec<EntityId>,
    pub measure: Measure,
    pub reference: bool,
}

/// A change waiting for the answer to the over-constraint question.
#[derive(Debug, Clone)]
pub struct Offer {
    pub ops: Vec<Value>,
    pub place: Vec<Value>,
}

/// A command to run.
pub type Command = (String, Args);

/// `sketch.annotate` of the operations and positions.
pub fn annotate(k: &Sketcher, ops: Vec<Value>, place: Vec<Value>) -> Command {
    let mut args = edit_args(k.node, ops);
    args.insert("place".to_owned(), Value::from(place));
    ("sketch.annotate".to_owned(), args)
}

/// The picks as ids in the sketch: the origin becomes a point fixed there.
pub fn materialize(b: &mut Builder, model: &Model, picks: &[EntityId]) -> Option<Vec<EntityId>> {
    picks
        .iter()
        .map(|&id| {
            if id != ORIGIN {
                return Some(id);
            }
            model.origin.or_else(|| b.origin(&Tol::default()))
        })
        .collect()
}

/// Whether the operations add redundancy or a contradiction.
pub fn over_constrains(model: &Model, ops: &[Value], tol: &Tol) -> Result<bool, String> {
    let report = |s: &Sketch| {
        s.diagnose(tol, &SolverOptions::default())
            .map_err(|e| e.to_string())
    };
    let before = report(&model.sketch)?;
    let mut next = model.sketch.clone();
    let created = mf_session::preview_sketch_ops(&mut next, ops, tol, usize::MAX)
        .map_err(|e| e.to_string())?;
    let after = report(&next)?;
    Ok(after.redundant.len() > before.redundant.len()
        || after.conflicting.len() > before.conflicting.len()
        || created
            .iter()
            .any(|c| after.redundant.contains(c) || after.conflicting.contains(c)))
}

/// The operations of a proposed dimension, and the index among the created
/// constraints of the dimension itself.
pub fn dimension_ops(
    model: &Model,
    picks: &[EntityId],
    measure: Measure,
    place: DVec2,
    reference: bool,
    tol: &Tol,
) -> Option<(Vec<Value>, usize, ConstraintKind)> {
    let mut b = Builder::new(model.sketch.clone(), false, false);
    let ids = materialize(&mut b, model, picks)?;
    let Proposal { kind, parallel } = propose(&b.sketch, &ids, measure, place, tol)?;
    if let Some((a, c)) = parallel {
        let keep = ConstraintKind::Parallel { a, b: c };
        let value = serde_json::to_value(&keep).ok()?;
        let mut probe = b.ops.clone();
        probe.push(json!({"op": "add_constraint", "kind": value}));
        if !over_constrains(model, &probe, tol).unwrap_or(true) {
            b.constrain(keep);
        }
    }
    let before = b.ops.iter().filter(|o| o["op"] == "add_constraint").count();
    let value = serde_json::to_value(&kind).ok()?;
    let mut ops = b.ops;
    ops.push(json!({"op": "add_constraint", "kind": value, "driving": !reference}));
    Some((ops, before, kind))
}

/// Where the value goes, from the middle of what it measures.
fn offset(model: &Model, ops: &[Value], kind: &ConstraintKind, at: DVec2, tol: &Tol) -> DVec2 {
    let mut next = model.sketch.clone();
    if let Err(e) = mf_session::preview_sketch_ops(&mut next, ops, tol, usize::MAX) {
        log::warn!("constraint: {e}");
    }
    at - anchor(&next, kind).unwrap_or_default()
}

/// Starts the tool on what is selected.
pub fn start(s: &mut AppState, repeat: bool) -> Result<(), String> {
    let k = s
        .sketch
        .as_deref_mut()
        .ok_or_else(|| tr("sketch.error.not_editing"))?;
    let same = matches!(k.extra.mode, Some(Mode::Constrain(_)));
    k.tool = None;
    k.extra.follow(&k.selection);
    let picks: Vec<EntityId> = k.extra.order.iter().copied().take(2).collect();
    k.extra.mode = (!same || repeat).then(|| {
        Mode::Constrain(Constraining {
            repeat,
            picks,
            ..Constraining::default()
        })
    });
    k.selection.clear();
    k.extra.chosen.clear();
    k.snap = None;
    s.prompt = tr("sketch.prompt.constraint.first");
    Ok(())
}

/// What a click at `at` with the tool does: takes an element or, on a second
/// click of one or on nothing, places the value.
pub fn click(s: &mut AppState, at: DVec2) -> Result<Option<Command>, String> {
    let tol = tolerance(s);
    let pick = number(s, "size.sketch_pick");
    let offer = s
        .config
        .settings
        .get_str("sketch.offer_reference")
        .unwrap_or("ask")
        .to_owned();
    let Some(k) = s.sketch.as_deref_mut() else {
        return Ok(None);
    };
    let reach = pick * k.scale;
    let Some(Mode::Constrain(tool)) = &mut k.extra.mode else {
        return Ok(None);
    };
    let hit = pick_at(&k.model, at, reach, &tol);
    if let Some(id) = hit.filter(|id| tool.picks.len() < 2 && !tool.picks.contains(id)) {
        let mut next = tool.picks.clone();
        next.push(id);
        // A second element must make sense with the first.
        let fits = next.len() < 2
            || dimension_ops(&k.model, &next, tool.measure, at, tool.reference, &tol).is_some();
        if fits {
            tool.picks = next;
            s.prompt = tr(if tool.picks.len() == 1 {
                "sketch.prompt.constraint.second"
            } else {
                "sketch.prompt.constraint.place"
            });
            return Ok(None);
        }
    }
    if tool.picks.is_empty() {
        return Ok(None);
    }
    let Some((mut ops, index, kind)) = dimension_ops(
        &k.model,
        &tool.picks,
        tool.measure,
        at,
        tool.reference,
        &tol,
    ) else {
        return Err(tr("sketch.error.no_dimension"));
    };
    let place = offset(&k.model, &ops, &kind, at, &tol);
    let over = !tool.reference && over_constrains(&k.model, &ops, &tol)?;
    let repeat = tool.repeat;
    let place = vec![json!({"new": index, "at": [place.x, place.y]})];
    if repeat {
        tool.picks.clear();
        s.prompt = tr("sketch.prompt.constraint.first");
    } else {
        k.extra.mode = None;
        s.prompt = tr("sketch.prompt.select");
    }
    if over {
        match offer.as_str() {
            "ask" => {
                k.extra.offer = Some(Offer { ops, place });
                return Ok(None);
            }
            "always" => make_reference(&mut ops),
            _ => {}
        }
    }
    Ok(Some(annotate(k, ops, place)))
}

/// Turns the dimension, the last operation, into a reference one.
fn make_reference(ops: &mut [Value]) {
    if let Some(last) = ops.last_mut() {
        last["driving"] = Value::Bool(false);
    }
}

/// Answers the over-constraint question.
pub fn answer(s: &mut AppState, answer: &str) -> Result<Option<Command>, String> {
    let Some(k) = s.sketch.as_deref_mut() else {
        return Ok(None);
    };
    let Some(mut offer) = k.extra.offer.take() else {
        return Err(tr("sketch.error.no_question"));
    };
    match answer {
        "reference" => make_reference(&mut offer.ops),
        "add" => {}
        "cancel" => return Ok(None),
        _ => return Err(tr("sketch.error.no_question")),
    }
    Ok(Some(annotate(k, offer.ops, offer.place)))
}

/// The alternatives of the right-click menu.
pub fn option(s: &mut AppState, name: &str) -> Result<(), String> {
    let Some(Mode::Constrain(tool)) = s.sketch.as_deref_mut().and_then(|k| k.extra.mode.as_mut())
    else {
        return Err(tr("sketch.error.need_constraint_tool"));
    };
    if name == "reference" {
        tool.reference = !tool.reference;
        return Ok(());
    }
    let measure = Measure::ALL
        .into_iter()
        .find(|m| m.id() == name)
        .ok_or_else(|| tr("sketch.error.no_dimension"))?;
    tool.measure = measure;
    Ok(())
}
