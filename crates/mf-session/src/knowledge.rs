//! Knowledge: user parameters, formulas on features and sketch dimensions,
//! and the list of relations.
//!
//! Numbers are in internal units (mm, rad, kg, s); wherever a value or limit
//! is taken it may also be text with units, such as `"80mm"` or `"30deg"`.
//! Formulas are stored as written and solved by the document; one that fails
//! is reported on its node while the last good value stays.

use mf_cmd::Args;
use mf_doc::{
    Document, MEMBER_NAME_PREFIX, MEMBER_PREFIX, NodeId, NodeSpec, PARAMETERS_KIND, Param,
    Transaction, Value, expr_value, param_type,
};
use mf_expr::{Dimension, DisplayUnits, Options, ParamType, UnitTable, evaluate_with, parse};
use mf_feat::{SKETCH, read_sketch};
use mf_sketch::{ConstraintId, Sketch};
use serde_json::{Value as Json, json};

use crate::document::OpenDocument;
use crate::error::{SessionError, failed};
use crate::session::{NodeError, Report, Session};

mod commands;

pub(crate) use commands::commands;

const MAX_NAME: usize = 256;
/// Longest text of a string parameter.
const MAX_TEXT: usize = 4096;
/// Name of the node that holds user parameters.
const SET_NAME: &str = "Parameters";

/// Parameter types by their command names.
const TYPES: [(&str, ParamType); 10] = [
    ("length", ParamType::Length),
    ("angle", ParamType::Angle),
    ("real", ParamType::Real),
    ("integer", ParamType::Integer),
    ("boolean", ParamType::Boolean),
    ("string", ParamType::String),
    ("mass", ParamType::Quantity(Dimension::MASS)),
    ("area", ParamType::Quantity(Dimension([2, 0, 0, 0]))),
    ("volume", ParamType::Quantity(Dimension([3, 0, 0, 0]))),
    ("density", ParamType::Quantity(Dimension([-3, 0, 1, 0]))),
];

fn type_name(value: &Value) -> &'static str {
    let ty = param_type(value);
    TYPES
        .iter()
        .find(|(_, t)| Some(*t) == ty)
        .map_or("quantity", |(name, _)| name)
}

/// The value a parameter of this type starts with.
fn blank(ty: ParamType) -> Value {
    match ty {
        ParamType::Length => Value::Length(0.0),
        ParamType::Angle => Value::Angle(0.0),
        ParamType::Real => Value::Real(0.0),
        ParamType::Integer => Value::Int(0),
        ParamType::Boolean => Value::Bool(false),
        ParamType::String => Value::Text(String::new()),
        ParamType::Quantity(d) => Value::Quantity {
            number: 0.0,
            dimension: d.0,
        },
    }
}

/// Text such as `"80mm"` as a value of type `ty`; no names are allowed.
fn constant(name: &str, ty: ParamType, text: &str) -> Result<mf_expr::Value, String> {
    let options = Options::default();
    let expr = parse(text, &options).map_err(|e| e.to_string())?;
    let value = evaluate_with(&expr, &|_| None, &options).map_err(|e| e.to_string())?;
    ty.accept(name, value, &options).map_err(|e| e.to_string())
}

/// A typed-in value of a parameter of the type of `like`.
fn literal(name: &str, like: &Value, json: &Json) -> Result<Value, SessionError> {
    let bad = |why: String| failed(format!("parameter '{name}': {why}"));
    let ty = param_type(like).ok_or_else(|| bad("cannot be typed in".to_owned()))?;
    let number = || {
        if let Some(text) = json.as_str() {
            return constant(name, ty, text).map(|v| v.number).map_err(bad);
        }
        json.as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| bad("expected a number".to_owned()))
    };
    Ok(match like {
        Value::Length(_) => Value::Length(number()?),
        Value::Angle(_) => Value::Angle(number()?),
        Value::Real(_) => Value::Real(number()?),
        Value::Quantity { dimension, .. } => Value::Quantity {
            number: number()?,
            dimension: *dimension,
        },
        Value::Int(_) => {
            let v = number()?;
            if v.fract() != 0.0 || v.abs() > 2f64.powi(53) {
                return Err(bad(format!("expected a whole number, not {v}")));
            }
            Value::Int(v as i64)
        }
        Value::Bool(_) => Value::Bool(
            json.as_bool()
                .ok_or_else(|| bad("expected true or false".to_owned()))?,
        ),
        Value::Text(_) => {
            let text = json.as_str().filter(|t| t.len() <= MAX_TEXT);
            Value::Text(
                text.ok_or_else(|| bad("expected text".to_owned()))?
                    .to_owned(),
            )
        }
        _ => return Err(bad("cannot be typed in".to_owned())),
    })
}

/// A formula as stored: not empty and able to be parsed.
fn formula(text: &str) -> Result<&str, SessionError> {
    let text = text.trim();
    parse(text, &Options::default()).map_err(|e| failed(format!("formula: {e}")))?;
    Ok(text)
}

/// Names of user parameters and dimensions.
fn check_name(name: &str) -> Result<(), SessionError> {
    let bad = name.trim() != name
        || name.is_empty()
        || name.len() > MAX_NAME
        || name
            .chars()
            .any(|c| c.is_control() || c == '`' || c == '\\')
        || name.starts_with(MEMBER_PREFIX)
        || name.starts_with(MEMBER_NAME_PREFIX);
    if bad {
        return Err(failed(format!(
            "{name:?} is not a usable name: 1 to 256 characters without backslashes, \
             backquotes or control characters, not starting 'dim.' or 'dimname.'"
        )));
    }
    Ok(())
}

/// Refuses to type over a value that a formula drives.
pub(crate) fn check_not_driven(
    doc: &Document,
    node: NodeId,
    name: &str,
) -> Result<(), SessionError> {
    match doc
        .node(node)
        .and_then(|n| n.params.get(name)?.expr.as_ref())
    {
        Some(text) => Err(failed(format!(
            "'{}' is driven by the formula '{text}'; clear or change the formula instead",
            doc.parameter_path(node, name)
        ))),
        None => Ok(()),
    }
}

/// Every formula error of the document, one entry per parameter.
pub(crate) fn formula_errors(open: &OpenDocument) -> Vec<NodeError> {
    let doc = &open.document;
    doc.formula_errors()
        .filter_map(|(id, _, message)| {
            let node = doc.node(id).filter(|n| !n.is_suppressed())?;
            Some(NodeError {
                node: id,
                name: node.name.clone(),
                message: message.to_owned(),
            })
        })
        .collect()
}

/// The node holding the user parameters of the part.
fn parameter_set(doc: &Document) -> Option<NodeId> {
    let root = doc.node(doc.root())?;
    root.children
        .iter()
        .copied()
        .find(|&c| doc.node(c).is_some_and(|n| n.kind == PARAMETERS_KIND))
}

fn shown(doc: &Document, value: &Value) -> String {
    let units = doc.units();
    let decimals = match value {
        Value::Angle(_) => units.angle_decimals,
        _ => units.length_decimals,
    };
    let display = DisplayUnits {
        length: units.length.symbol().to_owned(),
        angle: units.angle.symbol().to_owned(),
        decimals,
        ..DisplayUnits::default()
    };
    expr_value(value)
        .and_then(|v| v.format(&display, &UnitTable::default()).ok())
        .unwrap_or_default()
}

fn plain(value: &Value) -> Json {
    match value {
        Value::Bool(v) => json!(v),
        Value::Text(v) => json!(v),
        Value::Int(v) => json!(v),
        other => json!(other.as_number()),
    }
}

fn describe(doc: &Document, node: NodeId, name: &str, param: &Param) -> Json {
    let error = doc.formula_error(node, name);
    json!({
        "name": name,
        "type": type_name(&param.value),
        "value": plain(&param.value),
        "display": shown(doc, &param.value),
        "formula": param.expr,
        "state": if error.is_some() { "error" } else { "ok" },
        "error": error,
        "min": param.min,
        "max": param.max,
        "comment": param.comment,
    })
}

/// Sets the limits and comment given in the arguments; `null` removes one.
fn annotate(param: &mut Param, args: &Args, name: &str) -> Result<(), SessionError> {
    for key in ["min", "max"] {
        let Some(json) = args.get(key) else { continue };
        let limit = match json {
            Json::Null => None,
            json => {
                if matches!(param.value, Value::Bool(_) | Value::Text(_)) {
                    return Err(failed(format!("parameter '{name}' cannot have limits")));
                }
                // A limit of a whole number may be any number.
                let like = match param.value {
                    Value::Int(_) => Value::Real(0.0),
                    ref other => other.clone(),
                };
                literal(name, &like, json)?.as_number()
            }
        };
        match key {
            "min" => param.min = limit,
            _ => param.max = limit,
        }
    }
    if let Some(json) = args.get("comment") {
        param.comment = match json {
            Json::Null => None,
            json => Some(
                json.as_str()
                    .filter(|t| t.len() <= MAX_TEXT)
                    .ok_or_else(|| failed("a comment must be text of at most 4096 bytes"))?
                    .to_owned(),
            ),
        };
    }
    Ok(())
}

/// Adds or changes the parameter set and one parameter in it.
fn put(tx: &mut Transaction<'_>, name: &str, param: Param) -> mf_doc::Result<NodeId> {
    let set = match parameter_set(tx.document()) {
        Some(set) => set,
        None => {
            let root = tx.document().root();
            tx.add(root, NodeSpec::new(PARAMETERS_KIND, SET_NAME))?
        }
    };
    tx.set_param(set, name, param)?;
    Ok(set)
}

impl Session {
    /// The parameter set and parameter of this name.
    fn user_parameter(&self, name: &str) -> Result<(NodeId, Param), SessionError> {
        let doc = &self.open_ref()?.document;
        parameter_set(doc)
            .and_then(|set| Some((set, doc.node(set)?.params.get(name)?.clone())))
            .ok_or_else(|| failed(format!("there is no parameter '{name}'")))
    }

    fn knowledge_edit(
        &mut self,
        label: &str,
        node: NodeId,
        f: impl FnOnce(&mut Transaction<'_>) -> mf_doc::Result<()>,
    ) -> Result<Report, SessionError> {
        self.apply(label, None, true, |tx, _| f(tx))?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }

    fn store_parameter(
        &mut self,
        label: &str,
        name: &str,
        param: Param,
    ) -> Result<Report, SessionError> {
        let node = self.apply(label, None, true, |tx, _| put(tx, name, param))?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }

    fn sketch_dimension(
        &self,
        node: NodeId,
        constraint: &Json,
    ) -> Result<(Sketch, ConstraintId), SessionError> {
        let doc = &self.open_ref()?.document;
        let target = doc.get(node)?;
        if target.kind != SKETCH {
            return Err(failed(format!("'{}' is not a sketch", target.name)));
        }
        let sketch = target
            .params
            .value("sketch")
            .map_or_else(|| Ok(Sketch::new()), read_sketch)
            .map_err(failed)?;
        let named = |name: &str| {
            target.params.iter().find_map(|(key, p)| {
                let id = key.strip_prefix(MEMBER_NAME_PREFIX)?.parse().ok()?;
                (p.value == Value::Text(name.to_owned())).then_some(ConstraintId(id))
            })
        };
        let id = match constraint {
            Json::String(name) => named(name).or_else(|| name.parse().ok().map(ConstraintId)),
            other => other.as_u64().map(ConstraintId),
        }
        .ok_or_else(|| failed(format!("'{}' has no dimension {constraint}", target.name)))?;
        let found = sketch.constraint(id).map_err(|e| failed(e.to_string()))?;
        if found.kind.value().is_none() {
            return Err(failed(format!("constraint {} is not a dimension", id.0)));
        }
        Ok((sketch, id))
    }
}
