//! Parameter schemas: what each feature kind takes, as data.

use mf_doc::{IDENTITY, Value};
use serde::Serialize;
use serde_json::{Value as Json, json};

/// Largest magnitude of a length or coordinate the built-in schemas accept
/// (mm). Plug-ins and hosts may register schemas with other limits.
pub const MAX_COORDINATE: f64 = 1e9;
/// Most points a sketch profile may have.
pub const MAX_PROFILE_POINTS: usize = 1000;
const MAX_PROFILE_TEXT: usize = 128 * 1024;
const MAX_TEXT: usize = 4096;

/// Type of a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ValueType {
    /// Millimetres.
    Length,
    /// Radians.
    Angle,
    /// Number.
    Real,
    /// Whole number.
    Int,
    /// Switch.
    Bool,
    /// Text.
    Text,
    /// Position `[x, y, z]`.
    Point,
    /// Direction `[x, y, z]`.
    Vector,
    /// Column-major 4x4 matrix, 16 numbers.
    Transform,
    /// Planar polygon `[[x, y], ...]`, stored as [`Value::Points2`]. Older
    /// files hold it as JSON text, which is still read.
    Profile,
}

/// Which display unit a UI applies to a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UnitKind {
    /// Dimensionless.
    None,
    /// Length unit of the document.
    Length,
    /// Angle unit of the document.
    Angle,
}

/// What evaluating a kind yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Produces {
    /// No result.
    Nothing,
    /// A reference frame.
    Frame,
    /// One solid, which is displayed.
    Solid,
    /// The collected solids of other features; not displayed a second time.
    Solids,
}

/// One parameter of a feature kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParamSpec {
    /// Name in the node's parameter map.
    pub name: String,
    /// String-table key of the label.
    pub label_key: String,
    /// Type.
    pub ty: ValueType,
    /// Value used when none is given.
    pub default: Value,
    /// Lower limit (of each component for points, vectors and transforms).
    pub min: Option<f64>,
    /// Upper limit, likewise.
    pub max: Option<f64>,
    /// Display unit.
    pub unit: UnitKind,
}

/// Description of a feature kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeatureSchema {
    /// Kind key, e.g. `prim.block`.
    pub kind: String,
    /// String-table key of the label.
    pub label_key: String,
    /// Icon name, interpreted by the UI.
    pub icon: String,
    /// Grouping in menus.
    pub category: String,
    /// Parameters in panel order.
    pub params: Vec<ParamSpec>,
    /// Whether the feature depends on the one before it.
    pub order_dependent: bool,
    /// Result type.
    pub produces: Produces,
}

impl FeatureSchema {
    /// The parameter of this name.
    pub fn param(&self, name: &str) -> Option<&ParamSpec> {
        self.params.iter().find(|p| p.name == name)
    }
}

/// Reads `[x, y, z]`-like arrays of `N` finite numbers.
fn numbers<const N: usize>(json: &Json) -> Result<[f64; N], String> {
    let wrong = || format!("expected an array of {N} numbers");
    let array = json.as_array().filter(|a| a.len() == N).ok_or_else(wrong)?;
    let mut out = [0.0; N];
    for (o, v) in out.iter_mut().zip(array) {
        *o = v.as_f64().filter(|v| v.is_finite()).ok_or_else(wrong)?;
    }
    Ok(out)
}

/// The polygon of a [`ValueType::Profile`] value: [`Value::Points2`], or the
/// JSON text older files used.
///
/// # Errors
/// The value is not a well-formed list of 3 to [`MAX_PROFILE_POINTS`] points.
pub fn profile_points(value: &Value) -> Result<Vec<[f64; 2]>, String> {
    let points: Vec<[f64; 2]> = match value {
        Value::Points2(points) => {
            if points.len() > MAX_PROFILE_POINTS {
                return Err(format!("a profile needs 3 to {MAX_PROFILE_POINTS} points"));
            }
            points.clone()
        }
        Value::Text(text) if text.len() > MAX_PROFILE_TEXT => {
            return Err("profile is too large".into());
        }
        Value::Text(text) => {
            serde_json::from_str(text).map_err(|e| format!("bad point list: {e}"))?
        }
        _ => return Err("expected a list of points".into()),
    };
    if !(3..=MAX_PROFILE_POINTS).contains(&points.len()) {
        return Err(format!("a profile needs 3 to {MAX_PROFILE_POINTS} points"));
    }
    if points.iter().flatten().any(|v| !v.is_finite()) {
        return Err("profile point is not finite".into());
    }
    Ok(points)
}

impl ParamSpec {
    /// Converts a JSON argument to a checked value.
    ///
    /// # Errors
    /// Wrong type, or outside the limits.
    pub fn parse_json(&self, json: &Json) -> Result<Value, String> {
        let number = || {
            json.as_f64()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "expected a number".to_owned())
        };
        let value = match self.ty {
            ValueType::Length => Value::Length(number()?),
            ValueType::Angle => Value::Angle(number()?),
            ValueType::Real => Value::Real(number()?),
            ValueType::Int => Value::Int(json.as_i64().ok_or("expected a whole number")?),
            ValueType::Bool => Value::Bool(json.as_bool().ok_or("expected true or false")?),
            ValueType::Text => Value::Text(json.as_str().ok_or("expected text")?.to_owned()),
            ValueType::Point => Value::Point(numbers(json)?),
            ValueType::Vector => Value::Vector(numbers(json)?),
            ValueType::Transform => Value::Transform(numbers(json)?),
            ValueType::Profile => {
                if json.as_array().is_none_or(|a| a.len() > MAX_PROFILE_POINTS) {
                    return Err("expected a list of points".into());
                }
                let points = json
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(numbers::<2>)
                    .collect::<Result<Vec<_>, _>>()?;
                Value::Points2(points)
            }
        };
        self.check(&value)?;
        Ok(value)
    }

    /// Checks the type and limits of a stored value.
    ///
    /// # Errors
    /// A description of the mismatch.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        let within = |v: f64| {
            if !v.is_finite() {
                Err("number is not finite".to_owned())
            } else if self.min.is_some_and(|m| v < m) {
                Err(format!(
                    "{v} is below the minimum {}",
                    self.min.unwrap_or(v)
                ))
            } else if self.max.is_some_and(|m| v > m) {
                Err(format!(
                    "{v} is above the maximum {}",
                    self.max.unwrap_or(v)
                ))
            } else {
                Ok(())
            }
        };
        match (self.ty, value) {
            (ValueType::Length, Value::Length(v))
            | (ValueType::Angle, Value::Angle(v))
            | (ValueType::Real, Value::Real(v)) => within(*v),
            (ValueType::Int, Value::Int(v)) => within(*v as f64),
            (ValueType::Bool, Value::Bool(_)) => Ok(()),
            (ValueType::Text, Value::Text(t)) if t.len() <= MAX_TEXT => Ok(()),
            (ValueType::Point, Value::Point(p)) | (ValueType::Vector, Value::Vector(p)) => {
                p.iter().try_for_each(|&v| within(v))
            }
            (ValueType::Transform, Value::Transform(m)) => m.iter().try_for_each(|&v| within(v)),
            (ValueType::Profile, v) => profile_points(v)?
                .iter()
                .flatten()
                .try_for_each(|&v| within(v)),
            _ => Err(format!("expected a {:?} value", self.ty)),
        }
    }

    /// JSON form of a value, the inverse of [`ParamSpec::parse_json`].
    pub fn to_json(&self, value: &Value) -> Json {
        match value {
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => json!(v),
            Value::Int(v) => json!(v),
            Value::Bool(v) => json!(v),
            Value::Text(t) if self.ty == ValueType::Profile => {
                serde_json::from_str(t).unwrap_or(Json::Null)
            }
            Value::Text(t) => json!(t),
            Value::Point(p) | Value::Vector(p) => json!(p),
            Value::Transform(m) => json!(m),
            Value::Points2(p) => json!(p),
            Value::Points3(p) => json!(p),
            Value::Ref(id) => json!(id.0),
            Value::RefList(ids) => json!(ids.iter().map(|i| i.0).collect::<Vec<_>>()),
        }
    }
}

fn spec(kind: &str, name: &str, ty: ValueType, default: Value) -> ParamSpec {
    let unit = match ty {
        ValueType::Length | ValueType::Point | ValueType::Profile => UnitKind::Length,
        ValueType::Angle => UnitKind::Angle,
        _ => UnitKind::None,
    };
    let (min, max) = match ty {
        ValueType::Length => (Some(0.0), Some(MAX_COORDINATE)),
        ValueType::Bool | ValueType::Text => (None, None),
        _ => (Some(-MAX_COORDINATE), Some(MAX_COORDINATE)),
    };
    ParamSpec {
        name: name.to_owned(),
        label_key: format!("feat.{kind}.{name}"),
        ty,
        default,
        min,
        max,
        unit,
    }
}

pub(crate) fn length(kind: &str, name: &str, default: f64) -> ParamSpec {
    spec(kind, name, ValueType::Length, Value::Length(default))
}

pub(crate) fn point(kind: &str, name: &str, default: [f64; 3]) -> ParamSpec {
    spec(kind, name, ValueType::Point, Value::Point(default))
}

pub(crate) fn vector(kind: &str, name: &str, default: [f64; 3]) -> ParamSpec {
    spec(kind, name, ValueType::Vector, Value::Vector(default))
}

pub(crate) fn placement(kind: &str) -> ParamSpec {
    spec(
        kind,
        "placement",
        ValueType::Transform,
        Value::Transform(IDENTITY),
    )
}

pub(crate) fn profile(kind: &str, name: &str, default: &[[f64; 2]]) -> ParamSpec {
    spec(
        kind,
        name,
        ValueType::Profile,
        Value::Points2(default.to_vec()),
    )
}
