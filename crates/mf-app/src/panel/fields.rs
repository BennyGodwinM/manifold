//! One field per parameter of a feature kind, shown and read in the document's
//! display units.

use glam::DVec3;
use mf_doc::{Units, Value};
use mf_feat::{ParamSpec, UnitKind, ValueType, profile_points};
use serde_json::{Value as Json, json};

use crate::doc::units::{parse, show};
use crate::strings::{tr, tr_args};

/// Components of an orientation shorter than this have no direction.
const NO_DIRECTION: f64 = 1e-9;

/// What a picked field takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    Sketch,
    Axis,
    Support,
    Faces,
    Edges,
    /// Faces that each have a thickness of their own.
    Valued,
    /// A plane, a planar face or a straight edge.
    Direction,
    /// Features of the body.
    Features,
}

impl RefKind {
    pub fn list(self) -> bool {
        matches!(
            self,
            Self::Faces | Self::Edges | Self::Valued | Self::Features
        )
    }
}

pub struct Field {
    pub spec: ParamSpec,
    pub label: String,
    /// The typed texts: one, three (a point) or nine (a placement: origin,
    /// Z direction, X direction).
    pub texts: Vec<String>,
    initial: Vec<String>,
    /// The formula driving the value, without the leading `=`.
    pub formula: Option<String>,
    pub initial_formula: Option<String>,
    /// The placement as it was, so that an unchanged orientation stays exact.
    matrix: [f64; 16],
}

fn triple(units: Units, kind: UnitKind, v: [f64; 3]) -> [String; 3] {
    v.map(|c| show(units, kind, c))
}

impl Field {
    pub fn new(spec: &ParamSpec, value: &Value, units: Units) -> Self {
        let mut matrix = mf_doc::IDENTITY;
        let texts = match value {
            // How a schema says that a reference is not set.
            Value::Bool(_) if spec.ty != ValueType::Bool => vec![String::new()],
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => {
                vec![show(units, spec.unit, *v)]
            }
            Value::Int(v) => vec![v.to_string()],
            Value::Bool(v) => vec![v.to_string()],
            Value::Point(p) => triple(units, UnitKind::Length, *p).to_vec(),
            // A direction given by numbers, where one can also be picked.
            Value::Vector(p) if spec.ty != ValueType::Vector => vec![json!(p).to_string()],
            Value::Vector(p) => triple(units, UnitKind::None, *p).to_vec(),
            Value::Transform(m) => {
                matrix = *m;
                let mut texts = triple(units, UnitKind::Length, [m[12], m[13], m[14]]).to_vec();
                texts.extend(triple(units, UnitKind::None, [m[8], m[9], m[10]]));
                texts.extend(triple(units, UnitKind::None, [m[0], m[1], m[2]]));
                texts
            }
            _ if spec.ty == ValueType::Profile => {
                let points = profile_points(value).unwrap_or_default();
                let points: Vec<String> = points
                    .iter()
                    .map(|p| {
                        let [x, y] = p.map(|c| show(units, UnitKind::Length, c));
                        format!("{x}, {y}")
                    })
                    .collect();
                vec![points.join("; ")]
            }
            Value::Text(t) => vec![t.clone()],
            // A sketch is edited by its own commands, not as text.
            _ if spec.ty == ValueType::SketchData => vec![String::new()],
            // References and lists are shown and typed as JSON.
            _ => vec![match spec.to_json(value) {
                Json::Null => String::new(),
                // An empty list reads better as an empty field.
                Json::Array(items) if items.is_empty() => String::new(),
                json => json.to_string(),
            }],
        };
        Self {
            label: tr(&spec.label_key),
            spec: spec.clone(),
            initial: texts.clone(),
            texts,
            formula: None,
            initial_formula: None,
            matrix,
        }
    }

    /// The field of a value that a formula drives.
    pub fn driven(mut self, formula: Option<String>) -> Self {
        self.formula = formula.clone();
        self.initial_formula = formula;
        self
    }

    pub fn changed(&self) -> bool {
        self.texts != self.initial && self.formula.is_none() || self.formula != self.initial_formula
    }

    /// Whether a formula may drive the value.
    pub fn numeric(&self) -> bool {
        matches!(
            self.spec.ty,
            ValueType::Length | ValueType::Angle | ValueType::Real | ValueType::Int
        )
    }

    /// Takes over what was typed: `=...` is a formula, anything else a value.
    pub fn type_in(&mut self, typed: String) {
        match typed.trim_start().strip_prefix('=') {
            Some(formula) => self.formula = Some(formula.to_owned()),
            None => {
                self.formula = None;
                self.texts = vec![typed];
            }
        }
    }

    /// What the field stands for, if it is filled by picking.
    pub fn reference(&self) -> Option<RefKind> {
        match self.spec.ty {
            ValueType::SketchRef => Some(RefKind::Sketch),
            ValueType::Axis => Some(RefKind::Axis),
            ValueType::Support => Some(RefKind::Support),
            ValueType::Edges => Some(RefKind::Edges),
            ValueType::Faces => Some(RefKind::Faces),
            ValueType::OtherThickness => Some(RefKind::Valued),
            ValueType::Direction => Some(RefKind::Direction),
            ValueType::Features => Some(RefKind::Features),
            _ => None,
        }
    }

    /// Whether the schema's "shown when" rules hold among `fields`.
    pub fn applies(&self, fields: &[Field]) -> bool {
        self.spec.shown_when.iter().all(|rule| {
            let other = fields.iter().find(|f| f.spec.name == rule.param);
            let held = other.and_then(|f| f.texts.first());
            held.is_none_or(|held| rule.values.contains(&held.as_str()))
        })
    }

    /// The value as JSON, `Null` while there is none.
    pub fn value(&self) -> Json {
        let text = self.texts.first().map_or("", String::as_str);
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn set_value(&mut self, value: &Json) {
        self.texts = vec![match value {
            Json::Null => String::new(),
            Json::Array(items) if items.is_empty() => String::new(),
            value => value.to_string(),
        }];
    }

    fn bad(&self, text: &str) -> String {
        tr_args(
            "panel.error.number",
            &[("name", &self.label), ("value", text)],
        )
    }

    fn number(&self, units: Units, kind: UnitKind, at: usize) -> Result<f64, String> {
        let text = self.texts.get(at).map_or("", String::as_str);
        parse(units, kind, text).ok_or_else(|| self.bad(text))
    }

    fn vector(&self, units: Units, kind: UnitKind, at: usize) -> Result<[f64; 3], String> {
        let mut out = [0.0; 3];
        for (i, v) in out.iter_mut().enumerate() {
            *v = self.number(units, kind, at + i)?;
        }
        Ok(out)
    }

    fn placement(&self, units: Units) -> Result<Json, String> {
        let o = self.vector(units, UnitKind::Length, 0)?;
        let mut m = self.matrix;
        if self.texts.get(3..) != self.initial.get(3..) {
            let z = DVec3::from_array(self.vector(units, UnitKind::None, 3)?);
            let x = DVec3::from_array(self.vector(units, UnitKind::None, 6)?);
            let flat = || tr_args("panel.error.direction", &[("name", &self.label)]);
            let z = z.try_normalize().ok_or_else(flat)?;
            let x = x - z * x.dot(z);
            if x.length() < NO_DIRECTION {
                return Err(flat());
            }
            let x = x.normalize();
            for (column, axis) in [x, z.cross(x), z].into_iter().enumerate() {
                m[column * 4..column * 4 + 3].copy_from_slice(&axis.to_array());
            }
        }
        m[12..15].copy_from_slice(&o);
        Ok(json!(m))
    }

    fn profile(&self, units: Units) -> Result<Json, String> {
        let text = self.texts.first().map_or("", String::as_str);
        let points = text
            .split(';')
            .filter(|p| !p.trim().is_empty())
            .map(|pair| {
                let (x, y) = pair.split_once(',').ok_or_else(|| self.bad(pair))?;
                let value = |t| parse(units, UnitKind::Length, t).ok_or_else(|| self.bad(pair));
                Ok([value(x)?, value(y)?])
            })
            .collect::<Result<Vec<[f64; 2]>, String>>()?;
        Ok(json!(points))
    }

    /// The argument for the session, in millimetres and radians.
    pub fn json(&self, units: Units) -> Result<Json, String> {
        let text = self.texts.first().map_or("", String::as_str);
        Ok(match self.spec.ty {
            ValueType::Length | ValueType::Angle | ValueType::Real => {
                json!(self.number(units, self.spec.unit, 0)?)
            }
            ValueType::Int => {
                json!(text.trim().parse::<i64>().map_err(|_| self.bad(text))?)
            }
            ValueType::Bool => json!(text == "true"),
            ValueType::Text => json!(text),
            ValueType::Point => json!(self.vector(units, UnitKind::Length, 0)?),
            ValueType::Vector => json!(self.vector(units, UnitKind::None, 0)?),
            ValueType::Transform => self.placement(units)?,
            ValueType::Profile => self.profile(units)?,
            // References and lists.
            _ if text.is_empty() => match &self.spec.default {
                Value::Data(Json::Array(_)) => json!([]),
                // Clearing an optional list empties it.
                _ if self.spec.optional && self.reference().is_some_and(RefKind::list) => {
                    json!([])
                }
                _ => Json::Null,
            },
            _ => serde_json::from_str(text).map_err(|_| self.bad(text))?,
        })
    }
}
