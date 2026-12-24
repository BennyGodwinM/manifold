//! What a sketch node notes about its dimensions besides the sketch itself
//! (where their values are written), editing both as one step, trying
//! operations on a copy, and checking a formula before it is stored.

use mf_cmd::{Args, CommandMeta};
use mf_diag::{msg, msg::Msg};
use mf_doc::{MEMBER_NAME_PREFIX, Node, NodeId, Param, Value};
use mf_expr::{Options, evaluate_with, parse};
use mf_feat::{dimension_key, dimension_value, read_sketch};
use mf_math::Tol;
use mf_sketch::{ConstraintId, Sketch};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::args::Reader;
use crate::commands::SessionCommand;
use crate::error::{SessionError, failed};
use crate::session::{Report, Session};
use crate::sketch_ops::SketchOp;

/// Start of the node parameter saying where a dimension is written: a vector
/// from the middle of what it measures, `dimpos.5`.
pub const PLACE_PREFIX: &str = "dimpos.";

/// Where a dimension is written; `new` counts the constraints that the
/// operations of the same command create.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    #[serde(default)]
    constraint: Option<u64>,
    #[serde(default)]
    new: Option<usize>,
    at: [f64; 2],
}

/// Changes to the notes of one edit.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    places: Vec<Place>,
    /// Dimensions whose formula goes.
    cleared: Vec<u64>,
}

impl Notes {
    /// Whether an operation may change a dimension because its formula goes.
    pub(crate) fn unfreezes(&self, op: &SketchOp) -> bool {
        matches!(
            op,
            SketchOp::SetValue { constraint, .. } | SketchOp::SetDriving { constraint, .. }
                if self.cleared.contains(&constraint.0)
        )
    }

    /// The parameters to set, and those to remove first.
    pub(crate) fn changes(
        &self,
        node: &Node,
        created: &Json,
        gone: &[String],
    ) -> (Vec<(String, Value)>, Vec<String>) {
        let created: Vec<u64> = serde_json::from_value(created.clone()).unwrap_or_default();
        let places = self
            .places
            .iter()
            .filter_map(|p| {
                let id = p
                    .constraint
                    .or_else(|| p.new.and_then(|n| created.get(n).copied()))?;
                let at = Value::Vector([p.at[0], p.at[1], 0.0]);
                Some((format!("{PLACE_PREFIX}{id}"), at))
            })
            .collect();
        let cleared = self
            .cleared
            .iter()
            .map(|&id| dimension_key(ConstraintId(id)))
            .filter(|key| node.params.get(key).is_some() && !gone.contains(key))
            .collect();
        (places, cleared)
    }
}

/// Applies operations to a sketch that is not in a document, as `sketch.edit`
/// would, so that an interface can show their result first. Returns the ids of
/// the constraints created.
///
/// # Errors
/// The first operation that cannot be read or applied.
pub fn preview_sketch_ops(
    sketch: &mut Sketch,
    ops: &[Json],
    tol: &Tol,
    max_entities: usize,
) -> Result<Vec<ConstraintId>, Msg> {
    let before: Vec<ConstraintId> = sketch.constraints().map(|c| c.0).collect();
    for json in ops {
        let op: SketchOp = serde_json::from_value(json.clone()).map_err(Msg::verbatim)?;
        op.apply(sketch, tol, max_entities)?;
    }
    Ok(sketch
        .constraints()
        .map(|c| c.0)
        .filter(|id| !before.contains(id))
        .collect())
}

fn annotate(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "sketch.annotate",
        args,
        &["node", "ops", "place", "clear_formulas"],
    )?;
    let node = a.need_node("node")?;
    let read = |name: &str| args.get(name).cloned().unwrap_or(Json::Array(Vec::new()));
    let notes = Notes {
        places: serde_json::from_value(read("place"))
            .map_err(|e| a.bad("place", Msg::verbatim(e)))?,
        cleared: serde_json::from_value(read("clear_formulas"))
            .map_err(|e| a.bad("clear_formulas", Msg::verbatim(e)))?,
    };
    if notes
        .places
        .iter()
        .any(|p| !p.at.iter().all(|v| v.is_finite()))
    {
        return Err(a.bad("place", msg!("session.arg.places_finite")));
    }
    let ops = match args.get("ops") {
        Some(_) => a.list("ops")?,
        None => &[],
    };
    s.edit_sketch_with(node, ops, &notes)
}

/// Refuses a formula that would not evaluate for a dimension, without changing
/// anything.
fn check_formula(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "sketch.check_formula",
        args,
        &["node", "constraint", "formula"],
    )?;
    let node: NodeId = a.need_node("node")?;
    let text = a.need_text("formula")?.trim().to_owned();
    let id = a
        .count("constraint")?
        .ok_or_else(|| a.bad("constraint", msg!("session.arg.needed")))?;
    let id = ConstraintId(id);
    let doc = &s.open_ref()?.document;
    let target = doc.get(node)?;
    let sketch = target
        .params
        .value("sketch")
        .map(read_sketch)
        .transpose()
        .map_err(failed)?
        .unwrap_or_default();
    let constraint = sketch.constraint(id).map_err(|e| failed(e.msg()))?;
    let value = dimension_value(&constraint.kind)
        .ok_or_else(|| failed(msg!("session.sketch.not_a_dimension")))?;
    let options = Options::default();
    let in_formula = |cause: Msg| failed(msg!("session.at_formula", cause = cause));
    let expr = parse(&text, &options).map_err(|e| in_formula(e.msg()))?;
    // Names that nothing answers to are reported before trying.
    for name in expr.references() {
        let known = doc.nodes().any(|n| {
            n.params.iter().any(|(key, p)| {
                if key.starts_with(MEMBER_NAME_PREFIX) {
                    matches!(&p.value, Value::Text(t) if name.ends_with(t.as_str()))
                } else {
                    name == key || name == doc.parameter_path(n.id, key)
                }
            })
        });
        if !known && !name.contains("dim.") {
            return Err(failed(msg!("session.formula.unknown_name", name = name)));
        }
    }
    if expr.references().is_empty() {
        evaluate_with(&expr, &|_| None, &options).map_err(|e| in_formula(e.msg()))?;
    }
    let key = dimension_key(id);
    let param = Param::new(value).with_expr(text);
    let mut copy = doc.clone();
    copy.transact("check formula", |tx| tx.set_param(node, &key, param))
        .map_err(|e| in_formula(e.msg()))?;
    match copy.formula_error(node, &key) {
        Some(why) => Err(in_formula(
            copy.message_of(why)
                .cloned()
                .unwrap_or_else(|| Msg::verbatim(why)),
        )),
        None => Ok(s.report()),
    }
}

/// The commands, for [`crate::command_table`].
pub(crate) fn commands() -> Vec<SessionCommand> {
    vec![
        SessionCommand {
            meta: CommandMeta::new(
                "sketch.annotate",
                "Edit Sketch Dimensions",
                "Change a sketch and where its dimensions are written",
                "edit",
            ),
            run: annotate,
        },
        SessionCommand {
            meta: CommandMeta::new(
                "sketch.check_formula",
                "Check Formula",
                "Whether a formula can drive a sketch dimension",
                "formula",
            ),
            run: check_formula,
        },
    ]
}
