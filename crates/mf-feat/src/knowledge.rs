//! What formulas need from the feature layer: the node that holds user
//! parameters, and the dimensions inside sketches.

use mf_diag::{msg, msg::Msg};
use mf_doc::{FormulaHost, MEMBER_NAME_PREFIX, MEMBER_PREFIX, Member, Node, Tolerance, Value};
use mf_math::Tol;
use mf_sketch::{ConstraintId, ConstraintKind, Sketch, SolverOptions};

use crate::sketch::{SKETCH, read_sketch, sketch_value};

/// The value of a dimensional constraint as a parameter value; `None` for a
/// geometric constraint.
pub fn dimension_value(kind: &ConstraintKind) -> Option<Value> {
    let value = kind.value()?;
    Some(match kind {
        ConstraintKind::Angle { .. } => Value::Angle(value),
        _ => Value::Length(value),
    })
}

/// The name of the parameter that drives a constraint.
pub fn dimension_key(id: ConstraintId) -> String {
    format!("{MEMBER_PREFIX}{}", id.0)
}

fn constraint_of(key: &str) -> Option<ConstraintId> {
    key.strip_prefix(MEMBER_PREFIX)?
        .parse()
        .ok()
        .map(ConstraintId)
}

fn sketch_of(node: &Node) -> Option<Sketch> {
    if node.kind != SKETCH {
        return None;
    }
    read_sketch(node.params.value("sketch")?).ok()
}

fn put(sketch: &mut Sketch, key: &str, value: &Value) -> Result<(), Msg> {
    let id = constraint_of(key).ok_or_else(|| msg!("feat.sketch.not_dimension"))?;
    let constraint = sketch.constraint(id).map_err(|e| e.msg())?;
    if !constraint.driving {
        return Err(msg!("feat.sketch.reference_driven"));
    }
    let number = value
        .as_number()
        .ok_or_else(|| msg!("feat.sketch.needs_number"))?;
    sketch.set_value(id, number).map_err(|e| e.msg())
}

/// Sketch dimensions as formula quantities.
#[derive(Debug, Clone, Copy, Default)]
pub struct SketchDimensions;

impl FormulaHost for SketchDimensions {
    fn hosts(&self, kind: &str) -> bool {
        kind == SKETCH
    }

    fn members(&self, node: &Node) -> Vec<Member> {
        let Some(sketch) = sketch_of(node) else {
            return Vec::new();
        };
        sketch
            .constraints()
            .filter_map(|(id, c)| {
                let value = dimension_value(&c.kind)?;
                let mut names = vec![id.0.to_string()];
                let named = format!("{MEMBER_NAME_PREFIX}{}", id.0);
                if let Some(Value::Text(name)) = node.params.value(&named) {
                    names.push(name.clone());
                }
                Some(Member {
                    key: dimension_key(id),
                    names,
                    value,
                })
            })
            .collect()
    }

    fn check(&self, node: &Node, key: &str, value: &Value) -> Result<(), Msg> {
        let mut sketch = sketch_of(node).ok_or_else(|| msg!("feat.sketch.unreadable"))?;
        put(&mut sketch, key, value)
    }

    fn write(
        &self,
        node: &Node,
        values: &[(String, Value)],
        tolerance: Tolerance,
    ) -> Result<Vec<(String, Value)>, Msg> {
        let Some(mut sketch) = sketch_of(node) else {
            return Ok(Vec::new());
        };
        let mut changed = false;
        for (key, value) in values {
            let held = constraint_of(key)
                .and_then(|id| sketch.constraint(id).ok())
                .and_then(|c| c.kind.value());
            // A missing dimension or a refused value is already reported.
            if held.is_some() && held != value.as_number() {
                changed |= put(&mut sketch, key, value).is_ok();
            }
        }
        if !changed {
            return Ok(Vec::new());
        }
        let tol = Tol {
            linear: tolerance.linear,
            angular: tolerance.angular,
        };
        // An unsolvable sketch is stored as edited; the node then reports it.
        sketch
            .solve(&tol, &SolverOptions::default())
            .map_err(|e| e.msg())?;
        let stored = sketch_value(&sketch)?;
        read_sketch(&stored)?;
        Ok(vec![("sketch".to_owned(), stored)])
    }
}
