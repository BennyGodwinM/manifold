//! How `sketch.edit` treats dimensions that formulas drive or use.

use mf_doc::{Document, MEMBER_NAME_PREFIX, MEMBER_PREFIX, Node, NodeId};
use mf_feat::dimension_key;
use mf_sketch::{ConstraintId, Sketch};

use crate::error::{SessionError, failed};
use crate::sketch_annotate::PLACE_PREFIX;
use crate::sketch_ops::SketchOp;

/// Refuses an operation that would type over a driven dimension.
pub(crate) fn check(sketch: &Node, op: &SketchOp) -> Result<(), String> {
    let id = match *op {
        SketchOp::SetValue { constraint, .. }
        | SketchOp::SetDriving {
            constraint,
            driving: false,
        } => constraint,
        _ => return Ok(()),
    };
    match sketch
        .params
        .get(&dimension_key(id))
        .and_then(|p| p.expr.as_ref())
    {
        Some(text) => Err(format!(
            "dimension {} is driven by the formula '{text}'; clear it first",
            id.0
        )),
        None => Ok(()),
    }
}

/// The parameters of dimensions that `edited` no longer has.
///
/// # Errors
/// A formula elsewhere uses one of them.
pub(crate) fn gone(
    doc: &Document,
    node: NodeId,
    edited: &Sketch,
) -> Result<Vec<String>, SessionError> {
    let target = doc.get(node)?;
    let held = |id: u64| {
        edited
            .constraint(ConstraintId(id))
            .is_ok_and(|c| c.kind.value().is_some())
    };
    let Some(before) = target
        .params
        .value("sketch")
        .and_then(|v| mf_feat::read_sketch(v).ok())
    else {
        return Ok(Vec::new());
    };
    for (id, c) in before.constraints() {
        if c.kind.value().is_some() && !held(id.0) {
            let users = doc.formula_users(node, &dimension_key(id));
            if !users.is_empty() {
                return Err(failed(format!(
                    "dimension {} of '{}' is used by the formula of {}",
                    id.0,
                    target.name,
                    users.join(", ")
                )));
            }
        }
    }
    Ok(target
        .params
        .iter()
        .filter_map(|(key, _)| {
            let id = key
                .strip_prefix(MEMBER_PREFIX)
                .or_else(|| key.strip_prefix(MEMBER_NAME_PREFIX))
                .or_else(|| key.strip_prefix(PLACE_PREFIX))?;
            (!held(id.parse().ok()?)).then(|| key.to_owned())
        })
        .collect())
}
