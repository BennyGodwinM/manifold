//! Changing what constraints and dimensions say: values and formulas, the
//! geometric constraints of a selection, deleting, and selecting.

use std::collections::BTreeSet;

use mf_cmd::Args;
use mf_feat::{UnitKind, dimension_value};
use mf_sketch::{ConstraintId, ConstraintKind, EntityId};
use serde_json::{Value, json};

use super::constrain::annotate;
use super::extra::Editor;
use super::geometric::{Geo, operations};
use super::interact::editing;
use super::measure::{shown, stored_formula, stored_value, typed_formula};
use super::{Sketcher, select};
use crate::doc::run::run;
use crate::doc::units::{parse, show};
use crate::state::AppState;
use crate::strings::tr;

/// A typed value equal to the one held, up to the round-off of unit
/// conversion, changes nothing.
const SAME_VALUE: f64 = 1e-12;

pub fn unit_of(kind: &ConstraintKind) -> UnitKind {
    match kind {
        ConstraintKind::Angle { .. } => UnitKind::Angle,
        _ => UnitKind::Length,
    }
}

/// Opens the field that changes a dimension, at a screen position.
pub fn open(s: &mut AppState, id: ConstraintId, at: egui::Pos2) -> Result<(), String> {
    let units = s.units();
    let k = editing(s)?;
    let c = k
        .model
        .sketch
        .constraint(id)
        .map_err(|e| e.to_string())?
        .clone();
    if dimension_value(&c.kind).is_none() {
        return Err(tr("sketch.error.not_a_dimension"));
    }
    let place = k.model.notes.places.get(&id).copied();
    let text = match k.model.notes.formulas.get(&id) {
        Some(formula) => format!("={}", typed_formula(formula)),
        None => {
            let value = shown(&k.model.sketch, &c.kind, place);
            show(units, unit_of(&c.kind), value)
        }
    };
    k.extra.editor = Some(Editor {
        id,
        text,
        at,
        error: None,
        fresh: true,
    });
    Ok(())
}

/// Gives a dimension what was typed. The field closes on success and says why
/// not otherwise.
pub fn set_dimension(s: &mut AppState, id: ConstraintId, text: &str) -> Result<(), String> {
    let result = change(s, id, text);
    if let Some(k) = s.sketch.as_deref_mut() {
        match &result {
            Ok(()) => k.extra.editor = None,
            Err(why) => {
                if let Some(editor) = &mut k.extra.editor {
                    editor.error = Some(why.clone());
                    editor.fresh = true;
                }
            }
        }
    }
    result
}

/// Gives a dimension a typed value, or a formula: text starting with `=`, or
/// one that names something.
fn change(s: &mut AppState, id: ConstraintId, text: &str) -> Result<(), String> {
    let units = s.units();
    let k = editing(s)?;
    let c = k
        .model
        .sketch
        .constraint(id)
        .map_err(|e| e.to_string())?
        .clone();
    let place = k.model.notes.places.get(&id).copied();
    let driven = k.model.notes.formulas.contains_key(&id);
    let text = text.trim();
    let number = parse(units, unit_of(&c.kind), text);
    let formula = text
        .strip_prefix('=')
        .map(str::trim)
        .or_else(|| (number.is_none() && text.chars().any(char::is_alphabetic)).then_some(text));
    let node = k.node;
    if let Some(formula) = formula {
        if formula.is_empty() {
            return Err(tr("sketch.error.bad_value"));
        }
        let stored = stored_formula(&k.model.sketch, &c.kind, place, formula);
        let args = Args::from([
            ("node".to_owned(), Value::from(node.0)),
            ("constraint".to_owned(), Value::from(id.0)),
            ("formula".to_owned(), Value::from(stored)),
        ]);
        run(s, "sketch.check_formula", &args)?;
        return run(s, "sketch.set_formula", &args).map(drop);
    }
    let Some(number) = number else {
        return Err(tr("sketch.error.bad_value"));
    };
    let value = stored_value(&k.model.sketch, &c.kind, place, number);
    let same = c
        .kind
        .value()
        .is_some_and(|v| (v - value).abs() < SAME_VALUE);
    if same && !driven {
        return Ok(());
    }
    let ops = vec![json!({"op": "set_value", "constraint": id, "value": value})];
    let (command, mut args) = annotate(k, ops, Vec::new());
    if driven {
        args.insert("clear_formulas".to_owned(), json!([id]));
    }
    run(s, &command, &args).map(drop)
}

/// Makes a dimension a reference (measured) one, or driving again.
pub fn toggle_reference(s: &mut AppState) -> Result<(), String> {
    let k = editing(s)?;
    let chosen: Vec<(ConstraintId, bool)> = k
        .extra
        .chosen
        .iter()
        .filter_map(|&id| {
            let c = k.model.sketch.constraint(id).ok()?;
            dimension_value(&c.kind).map(|_| (id, c.driving))
        })
        .collect();
    if chosen.is_empty() {
        return Err(tr("sketch.error.not_a_dimension"));
    }
    let ops = chosen
        .iter()
        .map(|&(id, driving)| json!({"op": "set_driving", "constraint": id, "driving": !driving}))
        .collect();
    let cleared: Vec<ConstraintId> = chosen
        .iter()
        .filter(|(id, driving)| *driving && k.model.notes.formulas.contains_key(id))
        .map(|c| c.0)
        .collect();
    let (command, mut args) = annotate(k, ops, Vec::new());
    args.insert("clear_formulas".to_owned(), json!(cleared));
    run(s, &command, &args).map(drop)
}

/// Adds constraints of these kinds to the selection, as one step.
pub fn constrain(s: &mut AppState, geos: &[Geo]) -> Result<(), String> {
    let k = editing(s)?;
    k.extra.follow(&k.selection);
    let ops = operations(&k.model, &k.extra.order, geos)
        .ok_or_else(|| tr("sketch.error.cannot_constrain"))?;
    super::apply(s, ops)?;
    // The origin now has a point of its own.
    if let Some(k) = s.sketch.as_deref_mut()
        && let Some(origin) = k.model.origin
        && k.selection.remove(&super::model::ORIGIN)
    {
        k.selection.insert(origin);
    }
    Ok(())
}

/// Removes the selected constraints and geometry.
pub fn delete(s: &mut AppState) -> Result<(), String> {
    let k = editing(s)?;
    let mut ops: Vec<Value> = k
        .extra
        .chosen
        .iter()
        .map(|&id| json!({"op": "remove", "constraint": id}))
        .collect();
    ops.extend(select::delete_ops(&k.model.sketch, &k.selection));
    if ops.is_empty() {
        return Err(tr("sketch.error.nothing_selected"));
    }
    k.selection.clear();
    k.extra.chosen.clear();
    super::apply(s, ops)
}

/// Replaces the selected constraints.
pub fn choose(s: &mut AppState, ids: &[u64]) -> Result<(), String> {
    let k = editing(s)?;
    k.extra.chosen = ids
        .iter()
        .map(|&i| ConstraintId(i))
        .filter(|&i| k.model.sketch.constraint(i).is_ok())
        .collect();
    k.selection.clear();
    Ok(())
}

/// The geometry that the selected and hovered constraints tie.
pub fn tied(k: &Sketcher) -> BTreeSet<EntityId> {
    k.extra
        .chosen
        .iter()
        .chain(&k.extra.hover_constraint)
        .filter_map(|&id| k.model.sketch.constraint(id).ok())
        .flat_map(|c| c.kind.entities())
        .collect()
}
