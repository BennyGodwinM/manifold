//! Short constructors of the parameter specifications of the built-in kinds.

use mf_doc::{IDENTITY, Value};
use serde_json::json;

use super::{MAX_COORDINATE, ParamSpec, UnitKind, ValueType};

pub(crate) fn support(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Support, Value::Bool(false))
}

pub(crate) fn sketch_ref(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::SketchRef, Value::Bool(false))
}

pub(crate) fn sketch_data(kind: &str, name: &str) -> ParamSpec {
    let empty = serde_json::to_value(mf_sketch::Sketch::new()).unwrap_or_default();
    spec(kind, name, ValueType::SketchData, Value::Data(empty))
}

pub(crate) fn elements(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Elements, Value::Data(json!([])))
}

pub(crate) fn axis(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Axis, Value::Int(-1))
}

pub(crate) fn flag(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Bool, Value::Bool(false))
}

pub(crate) fn angle(kind: &str, name: &str, default: f64, min: f64, max: f64) -> ParamSpec {
    ParamSpec {
        min: Some(min),
        max: Some(max),
        ..spec(kind, name, ValueType::Angle, Value::Angle(default))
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
        ValueType::Bool
        | ValueType::Text
        | ValueType::Support
        | ValueType::SketchRef
        | ValueType::SketchData
        | ValueType::Elements
        | ValueType::Axis
        | ValueType::Edges
        | ValueType::Faces
        | ValueType::Direction => (None, None),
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
        optional: false,
        choices: Vec::new(),
        shown_when: &[],
    }
}

pub(crate) fn edges(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Edges, Value::Bool(false))
}

pub(crate) fn faces(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Faces, Value::Bool(false))
}

/// Faces with thicknesses of their own; none by default.
pub(crate) fn other_thickness(kind: &str, name: &str) -> ParamSpec {
    optional(spec(
        kind,
        name,
        ValueType::OtherThickness,
        Value::Bool(false),
    ))
}

pub(crate) fn direction(kind: &str, name: &str) -> ParamSpec {
    optional(spec(kind, name, ValueType::Direction, Value::Bool(false)))
}

/// A reference that may be left unset.
pub(crate) fn optional(spec: ParamSpec) -> ParamSpec {
    ParamSpec {
        optional: true,
        ..spec
    }
}

/// A word out of a fixed set; the first is the default.
pub(crate) fn choice(kind: &str, name: &str, words: &[&str]) -> ParamSpec {
    let default = words.first().map_or_else(String::new, |w| (*w).to_owned());
    ParamSpec {
        choices: words.iter().map(|w| (*w).to_owned()).collect(),
        ..spec(kind, name, ValueType::Text, Value::Text(default))
    }
}

/// A length that may be negative.
pub(crate) fn offset(kind: &str, name: &str) -> ParamSpec {
    ParamSpec {
        min: Some(-MAX_COORDINATE),
        ..length(kind, name, 0.0)
    }
}

/// A switch that is on unless it is turned off.
pub(crate) fn switched_on(kind: &str, name: &str) -> ParamSpec {
    ParamSpec {
        default: Value::Bool(true),
        ..flag(kind, name)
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
