//! The knowledge commands.

use mf_cmd::{Args, CommandMeta};
use mf_diag::msg;
use mf_doc::{MEMBER_NAME_PREFIX, NodeId, Param, Value};
use mf_feat::{ValueType, dimension_key, dimension_value};
use serde_json::{Value as Json, json};

use super::*;
use crate::args::Reader;
use crate::commands::{CommandFn, SessionCommand};
use crate::error::{SessionError, failed};
use crate::session::{Report, Session};

fn param_create(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "param.create",
        args,
        &["name", "type", "value", "formula", "min", "max", "comment"],
    )?;
    let name = a.need_text("name")?;
    check_name(name)?;
    let wanted = a.need_text("type")?;
    let ty = TYPES
        .iter()
        .find(|t| t.0 == wanted)
        .map(|t| t.1)
        .ok_or_else(|| a.bad("type", msg!("session.arg.type")))?;
    if s.user_parameter(name).is_ok() {
        return Err(failed(msg!("session.param.exists", name = name)));
    }
    let mut param = Param::new(blank(ty));
    annotate(&mut param, args, name)?;
    match (args.get("value"), a.text("formula")?) {
        (Some(value), None) => param.value = literal(name, &param.value, value)?,
        (None, text) => {
            if let Some(text) = text {
                param.expr = Some(formula(text)?.to_owned());
            }
            // The first good value of a formula replaces this one.
            param.value = match param.value {
                Value::Int(_) => Value::Int(
                    0.0_f64
                        .max(param.min.map_or(0.0, f64::ceil))
                        .min(param.max.map_or(0.0, f64::floor).max(0.0)) as i64,
                ),
                _ => {
                    let clamp = |v: f64| {
                        let v = param.min.map_or(v, |m| v.max(m));
                        param.max.map_or(v, |m| v.min(m))
                    };
                    param.value.map_number(clamp)
                }
            };
        }
        (Some(_), Some(_)) => {
            return Err(a.bad("formula", msg!("session.arg.formula_value")));
        }
    }
    s.store_parameter("create parameter", name, param)
}

/// Replaces the number of a real quantity.
trait MapNumber {
    fn map_number(&self, f: impl Fn(f64) -> f64) -> Value;
}

impl MapNumber for Value {
    fn map_number(&self, f: impl Fn(f64) -> f64) -> Value {
        match *self {
            Value::Length(v) => Value::Length(f(v)),
            Value::Angle(v) => Value::Angle(f(v)),
            Value::Real(v) => Value::Real(f(v)),
            Value::Quantity { number, dimension } => Value::Quantity {
                number: f(number),
                dimension,
            },
            ref other => other.clone(),
        }
    }
}

fn param_set(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "param.set",
        args,
        &["name", "value", "formula", "min", "max", "comment"],
    )?;
    let name = a.need_text("name")?;
    let (_, mut param) = s.user_parameter(name)?;
    match (args.get("value"), a.text("formula")?) {
        (Some(value), None) => {
            if let Some(formula) = &param.expr {
                return Err(failed(msg!(
                    "session.param.clear_first",
                    name = name,
                    formula = formula
                )));
            }
            param.value = literal(name, &param.value, value)?;
        }
        (None, Some(text)) => param.expr = Some(formula(text)?.to_owned()),
        (None, None) => {}
        (Some(_), Some(_)) => {
            return Err(a.bad("formula", msg!("session.arg.formula_value")));
        }
    }
    annotate(&mut param, args, name)?;
    s.store_parameter("set parameter", name, param)
}

fn param_clear_formula(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("param.clear_formula", args, &["name"])?;
    let name = a.need_text("name")?;
    let (_, mut param) = s.user_parameter(name)?;
    if param.expr.take().is_none() {
        return Err(failed(msg!("session.param.no_formula", name = name)));
    }
    s.store_parameter("clear formula", name, param)
}

fn param_rename(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("param.rename", args, &["name", "to"])?;
    let (name, to) = (a.need_text("name")?, a.need_text("to")?);
    check_name(to)?;
    let (set, _) = s.user_parameter(name)?;
    s.knowledge_edit("rename parameter", set, |tx| tx.rename_param(set, name, to))
}

fn param_delete(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("param.delete", args, &["name"])?;
    let name = a.need_text("name")?;
    let (set, _) = s.user_parameter(name)?;
    s.knowledge_edit("delete parameter", set, |tx| tx.remove_param(set, name))
}

fn param_list(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    Reader::new("param.list", args, &[])?;
    let doc = &s.open_ref()?.document;
    let list: Vec<Json> = parameter_set(doc)
        .and_then(|set| doc.node(set))
        .map(|node| {
            node.params
                .iter()
                .map(|(name, p)| describe(doc, node.id, name, p))
                .collect()
        })
        .unwrap_or_default();
    Ok(Report {
        node: parameter_set(doc),
        data: json!(list),
        ..s.report()
    })
}

/// The schema parameter of a feature that a formula may drive, as stored.
fn drivable(s: &Session, node: NodeId, name: &str) -> Result<(Param, Param), SessionError> {
    let target = s.open_ref()?.document.get(node)?;
    let spec = s
        .features()
        .schema(&target.kind)
        .and_then(|k| k.param(name))
        .ok_or_else(|| {
            failed(msg!(
                "session.no_parameter",
                kind = &target.kind,
                name = name
            ))
        })?;
    let scalar = matches!(
        spec.ty,
        ValueType::Length
            | ValueType::Angle
            | ValueType::Real
            | ValueType::Int
            | ValueType::Bool
            | ValueType::Text
    );
    if !scalar {
        let key = if target.kind == mf_feat::kinds::PLANE {
            "session.formula.plane"
        } else {
            "session.formula.not_scalar"
        };
        return Err(failed(msg!(key, name = name)));
    }
    let now = target
        .params
        .get(name)
        .cloned()
        .unwrap_or_else(|| Param::new(spec.default.clone()));
    let mut driven = now.clone();
    (driven.min, driven.max) = (spec.min, spec.max);
    Ok((now, driven))
}

/// The parameter of a feature a command names: `name`, as in
/// `feature.set_param`, or `param`.
fn named<'a>(a: &Reader<'a>) -> Result<&'a str, SessionError> {
    match (a.text("name")?, a.text("param")?) {
        (Some(name), Some(param)) if name != param => {
            Err(a.bad("param", msg!("session.arg.param_name")))
        }
        (Some(name), _) | (None, Some(name)) => Ok(name),
        (None, None) => Err(a.bad("name", msg!("session.arg.required"))),
    }
}

fn set_formula(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let allowed = ["node", "name", "param", "formula"];
    let a = Reader::new("feature.set_formula", args, &allowed)?;
    let (node, name) = (a.need_node("node")?, named(&a)?);
    let (_, mut param) = drivable(s, node, name)?;
    param.expr = Some(formula(a.need_text("formula")?)?.to_owned());
    s.knowledge_edit("set formula", node, |tx| tx.set_param(node, name, param))
}

fn clear_formula(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.clear_formula", args, &["node", "name", "param"])?;
    let (node, name) = (a.need_node("node")?, named(&a)?);
    let (mut param, _) = drivable(s, node, name)?;
    if param.expr.take().is_none() {
        return Err(failed(msg!("session.param.no_formula", name = name)));
    }
    (param.min, param.max) = (None, None);
    s.knowledge_edit("clear formula", node, |tx| tx.set_param(node, name, param))
}

fn sketch_set_formula(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "sketch.set_formula",
        args,
        &["node", "constraint", "formula"],
    )?;
    let node = a.need_node("node")?;
    let (sketch, id) = s.sketch_dimension(node, a.value("constraint")?)?;
    let key = dimension_key(id);
    let Some(text) = a.text("formula")? else {
        let doc = &s.open_ref()?.document;
        if doc.get(node)?.params.get(&key).is_none() {
            return Err(failed(msg!(
                "session.sketch.dimension_no_formula",
                id = id.0
            )));
        }
        return s.knowledge_edit("clear formula", node, |tx| tx.remove_param(node, &key));
    };
    let constraint = sketch.constraint(id).map_err(|e| failed(e.msg()))?;
    if !constraint.driving {
        return Err(failed(msg!("session.sketch.reference_driven")));
    }
    let value = dimension_value(&constraint.kind)
        .ok_or_else(|| failed(msg!("session.sketch.not_a_dimension")))?;
    let param = Param::new(value).with_expr(formula(text)?);
    s.knowledge_edit("set formula", node, |tx| tx.set_param(node, &key, param))
}

fn name_dimension(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "sketch.name_dimension",
        args,
        &["node", "constraint", "name"],
    )?;
    let node = a.need_node("node")?;
    let (_, id) = s.sketch_dimension(node, a.value("constraint")?)?;
    let key = format!("{MEMBER_NAME_PREFIX}{}", id.0);
    let doc = &s.open_ref()?.document;
    let params = &doc.get(node)?.params;
    match a.text("name")? {
        Some(name) => {
            check_name(name)?;
            if name.parse::<u64>().is_ok() {
                return Err(failed(msg!("session.sketch.name_number")));
            }
            let value = Value::Text(name.to_owned());
            if params
                .iter()
                .any(|(k, p)| k != key && k.starts_with(MEMBER_NAME_PREFIX) && p.value == value)
            {
                return Err(failed(msg!("session.sketch.name_taken", name = name)));
            }
            s.knowledge_edit("name dimension", node, |tx| tx.set_param(node, &key, value))
        }
        None if params.get(&key).is_some() => {
            s.knowledge_edit("name dimension", node, |tx| tx.remove_param(node, &key))
        }
        None => Ok(s.report()),
    }
}

fn relations(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("relations.list", args, &["part"])?;
    let part = a.node("part")?;
    let doc = &s.open_ref()?.document;
    let part = part.unwrap_or(doc.root());
    doc.get(part)?;
    let list: Vec<Json> = doc
        .relations(part)
        .into_iter()
        .map(|r| {
            json!({
                "node": r.node.0,
                "param": r.param,
                "owner": r.path,
                "formula": r.formula,
                "value": plain(&r.value),
                "display": shown(doc, &r.value),
                "state": if r.error.is_some() { "error" } else { "ok" },
                "error": r.error,
            })
        })
        .collect();
    Ok(Report {
        data: json!(list),
        ..s.report()
    })
}

/// The knowledge commands, for [`crate::command_table`].
pub(crate) fn commands() -> Vec<SessionCommand> {
    let table: [(&str, &str, &str, CommandFn); 11] = [
        (
            "param.create",
            "New Parameter",
            "Add a user parameter",
            param_create,
        ),
        (
            "param.set",
            "Edit User Parameter",
            "Change a value or formula",
            param_set,
        ),
        (
            "param.clear_formula",
            "Clear Parameter Formula",
            "Keep the value of a user parameter, drop its formula",
            param_clear_formula,
        ),
        (
            "param.rename",
            "Rename Parameter",
            "Rename a user parameter",
            param_rename,
        ),
        (
            "param.delete",
            "Delete Parameter",
            "Delete a user parameter",
            param_delete,
        ),
        (
            "param.list",
            "List Parameters",
            "Values of the user parameters",
            param_list,
        ),
        (
            "feature.set_formula",
            "Edit Formula",
            "Drive a value by a formula",
            set_formula,
        ),
        (
            "feature.clear_formula",
            "Clear Formula",
            "Keep the value, drop the formula",
            clear_formula,
        ),
        (
            "sketch.set_formula",
            "Dimension Formula",
            "Drive a sketch dimension",
            sketch_set_formula,
        ),
        (
            "sketch.name_dimension",
            "Name Dimension",
            "Name a sketch dimension",
            name_dimension,
        ),
        (
            "relations.list",
            "Relations",
            "Every formula and its state",
            relations,
        ),
    ];
    table
        .into_iter()
        .map(|(id, label, tooltip, run)| SessionCommand {
            meta: CommandMeta::new(id, label, tooltip, "formula"),
            run,
        })
        .collect()
}
