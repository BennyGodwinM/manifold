//! Reading, checking and writing parameter values.

use super::*;

/// Reads `[x, y, z]`-like arrays of `N` finite numbers.
pub(super) fn numbers<const N: usize>(json: &Json) -> Result<[f64; N], String> {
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
    /// Whether there is no usable default: an insert must give a value. Such
    /// a parameter's default stands for "not set" and is `null` in JSON.
    pub fn is_required(&self) -> bool {
        !self.optional
            && matches!(
                self.ty,
                ValueType::Support
                    | ValueType::SketchRef
                    | ValueType::Axis
                    | ValueType::Edges
                    | ValueType::Faces
                    | ValueType::Direction
            )
    }

    /// Converts a JSON argument to a checked value.
    ///
    /// # Errors
    /// Wrong type, or outside the limits.
    pub fn parse_json(&self, json: &Json) -> Result<Value, String> {
        if json.is_null() && (self.is_required() || self.optional) {
            return Ok(self.default.clone());
        }
        let number = || {
            json.as_f64()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "expected a number".to_owned())
        };
        let value = match self.ty {
            ValueType::Features => features_value(json)?,
            ValueType::Places => Value::Data(json.clone()),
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
            ValueType::Support => match json.as_u64() {
                Some(id) => Value::Ref(NodeId(id)),
                None => sub_shape(json)?,
            },
            ValueType::SketchRef => Value::Ref(NodeId(
                json.as_u64().ok_or("expected the node id of a sketch")?,
            )),
            ValueType::SketchData => Value::Data(json.clone()),
            ValueType::Elements => Value::Data(json.clone()),
            ValueType::Axis => axis_value(json)?,
            ValueType::Edges => edge_list(json)?,
            ValueType::Faces if self.optional && json.as_array().is_some_and(Vec::is_empty) => {
                self.default.clone()
            }
            ValueType::Faces => face_list(json)?,
            ValueType::OtherThickness if json.as_array().is_some_and(Vec::is_empty) => {
                self.default.clone()
            }
            ValueType::OtherThickness => thickness_groups(json)?,
            ValueType::Direction => match json {
                Json::Array(_) => Value::Vector(numbers(json)?),
                Json::Number(_) => Value::Ref(NodeId(json.as_u64().ok_or("expected a node id")?)),
                _ => sub_shape(json)?,
            },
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
        if self.optional && *value == self.default {
            return Ok(());
        }
        match (self.ty, value) {
            (ValueType::Length, Value::Length(v))
            | (ValueType::Angle, Value::Angle(v))
            | (ValueType::Real, Value::Real(v)) => within(*v),
            (ValueType::Int, Value::Int(v)) => within(*v as f64),
            (ValueType::Bool, Value::Bool(_)) => Ok(()),
            (ValueType::Text, Value::Text(t)) if t.len() <= MAX_TEXT => {
                if self.choices.is_empty() || self.choices.contains(t) {
                    Ok(())
                } else {
                    Err(format!("'{t}' is not one of: {}", self.choices.join(", ")))
                }
            }
            (ValueType::Edges, Value::SubShapes(list)) if !list.items().is_empty() => Ok(()),
            (ValueType::Edges, _) => Err("a list of edges is required".to_owned()),
            (ValueType::Faces, Value::SubShapes(list)) if !list.items().is_empty() => Ok(()),
            (ValueType::Faces, _) => Err("a list of faces is required".to_owned()),
            (ValueType::OtherThickness, Value::ValuedSubShapes { list, values })
                if list.items().len() == values.len() =>
            {
                values.iter().try_for_each(|&v| within(v))
            }
            (ValueType::Direction, Value::Vector(p)) => p.iter().try_for_each(|&v| within(v)),
            (ValueType::Direction, Value::Ref(_) | Value::SubShape(_)) => Ok(()),
            (ValueType::Features, Value::RefList(ids)) if ids.len() <= MAX_EDGES => Ok(()),
            (ValueType::Places, Value::Data(list)) => places(list),
            (ValueType::Point, Value::Point(p)) | (ValueType::Vector, Value::Vector(p)) => {
                p.iter().try_for_each(|&v| within(v))
            }
            (ValueType::Transform, Value::Transform(m)) => m.iter().try_for_each(|&v| within(v)),
            (ValueType::Profile, v) => profile_points(v)?
                .iter()
                .flatten()
                .try_for_each(|&v| within(v)),
            (ValueType::Support | ValueType::SketchRef, Value::Ref(_))
            | (ValueType::Support | ValueType::Axis, Value::SubShape(_))
            | (ValueType::Axis, Value::Ref(_) | Value::Int(_)) => Ok(()),
            (ValueType::Support, _) => Err("a plane or planar face is required".to_owned()),
            (ValueType::SketchRef, _) => Err("a sketch is required".to_owned()),
            (ValueType::SketchData, v) => crate::sketch::read_sketch(v).map(drop),
            (ValueType::Elements, Value::Data(list)) => {
                let ok = list
                    .as_array()
                    .is_some_and(|a| a.len() <= MAX_ELEMENTS && a.iter().all(Json::is_u64));
                ok.then_some(())
                    .ok_or_else(|| "expected a list of entity ids".to_owned())
            }
            _ => Err(format!("expected a {:?} value", self.ty)),
        }
    }

    /// JSON form of a value, the inverse of [`ParamSpec::parse_json`].
    pub fn to_json(&self, value: &Value) -> Json {
        if (self.is_required() || self.optional) && *value == self.default {
            return Json::Null;
        }
        match value {
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => json!(v),
            Value::Quantity { number, .. } => json!(number),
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
            Value::Ref(id) if self.ty == ValueType::Axis => json!({ "node": id.0 }),
            Value::Ref(id) => json!(id.0),
            Value::RefList(ids) => json!(ids.iter().map(|i| i.0).collect::<Vec<_>>()),
            Value::SubShape(r) => reference_json(r),
            Value::SubShapes(list) => {
                Json::Array(list.items().iter().map(reference_json).collect())
            }
            Value::ValuedSubShapes { list, values } => thickness_json(list, values),
            Value::Data(v) => v.clone(),
        }
    }
}

/// Most places a pattern may leave out.
const MAX_PLACES: usize = 100_000;

/// A node id or a list of them.
pub(super) fn features_value(json: &Json) -> Result<Value, String> {
    let one = |v: &Json| {
        v.as_u64()
            .map(NodeId)
            .ok_or_else(|| "expected the node id of a feature".to_owned())
    };
    match json {
        Json::Array(list) if list.len() <= MAX_EDGES => list
            .iter()
            .map(one)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::RefList),
        value => one(value).map(|id| Value::RefList(vec![id])),
    }
}

/// Checks a list of pattern places.
pub(super) fn places(list: &Json) -> Result<(), String> {
    let place = |p: &Json| {
        p.as_array()
            .is_some_and(|a| a.len() == 2 && a.iter().all(|v| v.as_u64().is_some_and(|v| v >= 1)))
    };
    list.as_array()
        .is_some_and(|a| a.len() <= MAX_PLACES && a.iter().all(place))
        .then_some(())
        .ok_or_else(|| "expected a list of places [i, j] counted from 1".to_owned())
}
