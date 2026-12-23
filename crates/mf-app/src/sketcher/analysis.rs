//! What is wrong or unfinished in a sketch: open profiles, lone points,
//! doubled geometry and clashing constraints.

use std::collections::{BTreeMap, BTreeSet};

use mf_math::Tol;
use mf_sketch::{ConstraintId, EntityId, Geometry};

use super::model::Model;
use crate::strings::{tr, tr_args};

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub text: String,
    pub entities: Vec<EntityId>,
    pub constraints: Vec<ConstraintId>,
}

fn open_profiles(model: &Model, rows: &mut Vec<Row>) {
    let mut curves: BTreeMap<EntityId, [EntityId; 2]> = BTreeMap::new();
    for (id, e) in model.sketch.entities() {
        if !e.construction
            && !e.reference
            && !matches!(e.geometry, Geometry::Point { .. })
            && let Some(ends) = e.geometry.end_points()
        {
            curves.insert(id, ends);
        }
    }
    let mut users: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
    for (&id, ends) in &curves {
        for &p in ends {
            users.entry(p).or_default().push(id);
        }
    }
    let mut seen = BTreeSet::new();
    for &start in curves.keys() {
        if !seen.insert(start) {
            continue;
        }
        let mut group = vec![start];
        let mut open = false;
        let mut at = 0;
        while at < group.len() {
            for p in curves[&group[at]] {
                let joined = &users[&p];
                open |= joined.len() != 2;
                for &other in joined {
                    if seen.insert(other) {
                        group.push(other);
                    }
                }
            }
            at += 1;
        }
        if open {
            let n = group.len().to_string();
            rows.push(Row {
                text: tr_args("sketch.analysis.open", &[("count", &n)]),
                entities: group,
                constraints: Vec::new(),
            });
        }
    }
}

fn lone_points(model: &Model, rows: &mut Vec<Row>) {
    let used: BTreeSet<EntityId> = model
        .sketch
        .entities()
        .flat_map(|(_, e)| e.geometry.points())
        .collect();
    for &(id, _) in &model.points {
        if !used.contains(&id) && model.origin != Some(id) {
            rows.push(Row {
                text: tr("sketch.analysis.isolated"),
                entities: vec![id],
                constraints: Vec::new(),
            });
        }
    }
}

fn doubled(model: &Model, tol: &Tol, rows: &mut Vec<Row>) {
    let near = |a: mf_math::DVec2, b: mf_math::DVec2| a.distance(b) <= tol.linear * 10.0;
    let marks: Vec<_> = model
        .curves
        .iter()
        .filter_map(|c| {
            let ends = [*c.line.first()?, *c.line.last()?];
            Some((c.id, ends, c.eval((c.range.lo + c.range.hi) / 2.0)))
        })
        .collect();
    for (i, (a, ends, mid)) in marks.iter().enumerate() {
        for (b, other, middle) in &marks[i + 1..] {
            let same = near(ends[0], other[0]) && near(ends[1], other[1]);
            let back = near(ends[0], other[1]) && near(ends[1], other[0]);
            if (same || back) && near(*mid, *middle) {
                rows.push(Row {
                    text: tr("sketch.analysis.duplicate"),
                    entities: vec![*a, *b],
                    constraints: Vec::new(),
                });
            }
        }
    }
}

/// The kind in words, from its name in the model.
fn kind_name(kind: &mf_sketch::ConstraintKind) -> String {
    let name = serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_object()?.keys().next().cloned())
        .unwrap_or_default();
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn clashes(model: &Model, rows: &mut Vec<Row>) {
    for &id in &model.responsible {
        let Ok(c) = model.sketch.constraint(id) else {
            continue;
        };
        let key = if model.inconsistent.contains(&id) {
            "sketch.analysis.inconsistent"
        } else {
            "sketch.analysis.over"
        };
        let mut kind = kind_name(&c.kind);
        if let Some(value) = c.kind.value() {
            let shown = if matches!(c.kind, mf_sketch::ConstraintKind::Angle { .. }) {
                value.to_degrees().abs()
            } else {
                value
            };
            kind = format!("{kind} {}", (shown * 1000.0).round() / 1000.0);
        }
        rows.push(Row {
            text: tr_args(key, &[("kind", &kind)]),
            entities: c.kind.entities(),
            constraints: vec![id],
        });
    }
}

pub fn rows(model: &Model, tol: &Tol) -> Vec<Row> {
    let mut rows = Vec::new();
    clashes(model, &mut rows);
    open_profiles(model, &mut rows);
    doubled(model, tol, &mut rows);
    lone_points(model, &mut rows);
    rows
}
