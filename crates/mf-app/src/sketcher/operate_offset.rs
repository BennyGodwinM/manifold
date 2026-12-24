//! The offset tool: the chain that the picked curve belongs to, the distance
//! from the pointer or the field, and the side the pointer is on.

use std::collections::BTreeSet;

use mf_math::{DVec2, Tol};
use mf_sketch::{EntityId, Geometry, Sketch};
use serde_json::{Value, json};

use super::model::{Curve, Model, shapes};
use super::operate::Choices;
use super::typed::{Field, Locks};

/// The curves joined end to end with these, through points that only two
/// share.
pub fn chain(sketch: &Sketch, seed: &[EntityId]) -> Vec<EntityId> {
    let ends = |id: EntityId| {
        sketch
            .entity(id)
            .ok()
            .filter(|e| !matches!(e.geometry, Geometry::Point { .. }))
            .and_then(|e| e.geometry.end_points())
    };
    let mut found: BTreeSet<EntityId> = seed.iter().copied().collect();
    let mut todo: Vec<EntityId> = seed.to_vec();
    while let Some(id) = todo.pop() {
        for point in ends(id).into_iter().flatten() {
            let joined: Vec<EntityId> = sketch
                .entities()
                .filter(|(other, e)| {
                    !e.construction && ends(*other).is_some_and(|x| x.contains(&point))
                })
                .map(|(other, _)| other)
                .collect();
            if joined.len() != 2 {
                continue;
            }
            for other in joined {
                if found.insert(other) {
                    todo.push(other);
                }
            }
        }
    }
    found.into_iter().collect()
}

fn nearest<'a>(curves: impl Iterator<Item = &'a Curve>, at: DVec2) -> f64 {
    curves
        .map(|c| c.closest(at).1.distance(at))
        .fold(f64::INFINITY, f64::min)
}

/// The operations of an offset towards `at`, every instance.
pub fn offset(
    model: &Model,
    seed: &[EntityId],
    at: DVec2,
    locks: &Locks,
    c: &Choices,
) -> Result<Vec<Value>, String> {
    let entities = chain(&model.sketch, seed);
    let distance = locks
        .get(Field::Distance)
        .unwrap_or_else(|| nearest(model.curves.iter().filter(|c| entities.contains(&c.id)), at));
    let copies = locks
        .get(Field::Copies)
        .map_or(1, |n| n.round().clamp(1.0, 500.0) as u32);
    let op = |side: &str, i: u32| {
        json!({"op": "offset", "entities": entities, "distance": distance * f64::from(i),
               "side": side})
    };
    // Which side the pointer is on: the one whose result comes nearer to it.
    let tried = |side: &str, tol: &Tol| -> Result<f64, String> {
        let mut next = model.sketch.clone();
        mf_session::preview_sketch_ops(&mut next, &[op(side, 1)], tol, usize::MAX)
            .map_err(|e| e.to_string())?;
        let (all, _) = shapes(&next, tol);
        let new = all.iter().filter(|c| model.sketch.entity(c.id).is_err());
        Ok(nearest(new, at))
    };
    let mut sides: Vec<(f64, &str)> = Vec::new();
    let mut why = String::new();
    for side in ["outward", "inward", "left", "right"] {
        match tried(side, &c.tol) {
            Ok(d) => sides.push((d, side)),
            Err(e) => why = e,
        }
        // A closed chain has no left and right of its own.
        if side == "inward" && !sides.is_empty() {
            break;
        }
    }
    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(&(_, side)) = sides.first() else {
        return Err(why);
    };
    let mut chosen = vec![side];
    if c.offset_both {
        let other = match side {
            "outward" => "inward",
            "inward" => "outward",
            "left" => "right",
            _ => "left",
        };
        chosen.push(other);
    }
    Ok(chosen
        .into_iter()
        .flat_map(|side| (1..=copies).map(move |i| (side, i)))
        .map(|(side, i)| op(side, i))
        .collect())
}
