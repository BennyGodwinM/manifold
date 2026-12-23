//! Typed parameter values.

use crate::error::{DocError, Result};
use crate::node::NodeId;
use serde::de::{Deserializer, Error as _, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::marker::PhantomData;

/// Most points a [`Value::Points2`] or [`Value::Points3`] may hold. Reading a
/// file stops at this count; the list can also never be longer than the file
/// section it is read from, since every point is spelled out in it.
pub const MAX_POINTS: usize = 1_000_000;

/// Reads a point list, refusing more than [`MAX_POINTS`] entries without
/// collecting them.
fn points<'de, D, const N: usize>(deserializer: D) -> std::result::Result<Vec<[f64; N]>, D::Error>
where
    D: Deserializer<'de>,
    [f64; N]: Deserialize<'de>,
{
    struct Points<const N: usize>(PhantomData<[f64; N]>);

    impl<'de, const N: usize> Visitor<'de> for Points<N>
    where
        [f64; N]: Deserialize<'de>,
    {
        type Value = Vec<[f64; N]>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "a list of at most {MAX_POINTS} points")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(point) = seq.next_element::<[f64; N]>()? {
                if out.len() == MAX_POINTS {
                    return Err(A::Error::custom("point list is too long"));
                }
                if point.iter().any(|v| !v.is_finite()) {
                    return Err(A::Error::custom("point is not finite"));
                }
                out.push(point);
            }
            Ok(out)
        }
    }

    deserializer.deserialize_seq(Points::<N>(PhantomData))
}

/// The identity transform, column-major.
pub const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Longest persistent name a [`SubRef`] may hold, in bytes.
pub const MAX_SUB_NAME: usize = 16 * 1024;

/// A reference to a sub-shape (face, edge or vertex) of the result of another
/// node. The document model does not interpret the name; the feature layer
/// resolves it against the node's current result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubRef {
    /// The node whose result carries the sub-shape; creates a dependency.
    pub node: NodeId,
    /// The persistent name, as text.
    pub name: String,
    /// A point on the sub-shape when it was last seen, in millimetres.
    pub hint: [f64; 3],
}

/// A typed parameter value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "v")]
pub enum Value {
    /// Length in millimetres.
    Length(f64),
    /// Angle in radians.
    Angle(f64),
    /// Dimensionless number.
    Real(f64),
    /// Whole number.
    Int(i64),
    /// Switch.
    Bool(bool),
    /// Free text.
    Text(String),
    /// Any other physical quantity (mass, area, volume, density) in internal
    /// units: mm, rad, kg, s.
    Quantity {
        /// The number.
        number: f64,
        /// Exponents of length, angle, mass and time.
        dimension: [i8; 4],
    },
    /// Position in millimetres.
    Point([f64; 3]),
    /// Direction or displacement.
    Vector([f64; 3]),
    /// 4x4 transform, column-major (the layout of `glam::DMat4::to_cols_array`).
    Transform([f64; 16]),
    /// Planar points in millimetres, such as a sketch profile; at most
    /// [`MAX_POINTS`].
    Points2(#[serde(deserialize_with = "points")] Vec<[f64; 2]>),
    /// Positions in millimetres, such as a path; at most [`MAX_POINTS`].
    Points3(#[serde(deserialize_with = "points")] Vec<[f64; 3]>),
    /// Reference to another node; creates a dependency.
    Ref(NodeId),
    /// References to several nodes; each creates a dependency.
    RefList(Vec<NodeId>),
    /// Reference to a face, edge or vertex of a node's result; depends on the
    /// node.
    SubShape(SubRef),
    /// Structured data owned by one feature kind, such as a sketch. It holds
    /// no references to nodes.
    Data(serde_json::Value),
}

impl Value {
    /// Node ids this value refers to.
    pub fn refs(&self) -> &[NodeId] {
        match self {
            Value::Ref(id) => std::slice::from_ref(id),
            Value::RefList(ids) => ids,
            Value::SubShape(r) => std::slice::from_ref(&r.node),
            _ => &[],
        }
    }

    /// The number of a `Length`, `Angle`, `Real` or `Int` value.
    pub fn as_number(&self) -> Option<f64> {
        match *self {
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => Some(v),
            Value::Quantity { number, .. } => Some(number),
            Value::Int(v) => Some(v as f64),
            _ => None,
        }
    }

    /// Whether every floating point component is finite.
    pub fn is_finite(&self) -> bool {
        match self {
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => v.is_finite(),
            Value::Quantity { number, .. } => number.is_finite(),
            Value::Point(p) | Value::Vector(p) => p.iter().all(|v| v.is_finite()),
            Value::Transform(m) => m.iter().all(|v| v.is_finite()),
            Value::Points2(p) => p.iter().flatten().all(|v| v.is_finite()),
            Value::Points3(p) => p.iter().flatten().all(|v| v.is_finite()),
            Value::SubShape(r) => r.hint.iter().all(|v| v.is_finite()),
            _ => true,
        }
    }

    /// Applies `f` to every length in the value (`Length`, `Point`, `Points2`
    /// and `Points3`, which are stored in millimetres); other values are
    /// returned unchanged. Use it to convert to or from display units, e.g.
    /// `value.map_lengths(|v| units.length.from_mm(v))`.
    #[must_use]
    pub fn map_lengths(&self, f: impl Fn(f64) -> f64) -> Value {
        match self {
            Value::Length(v) => Value::Length(f(*v)),
            Value::Point(p) => Value::Point(p.map(&f)),
            Value::Points2(p) => Value::Points2(p.iter().map(|p| p.map(&f)).collect()),
            Value::Points3(p) => Value::Points3(p.iter().map(|p| p.map(&f)).collect()),
            other => other.clone(),
        }
    }
}

/// A node parameter: a value with optional formula text and limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    /// Current value.
    pub value: Value,
    /// Formula text; when present, `value` is its last good result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// Lower limit for numeric values, in internal units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Upper limit for numeric values, in internal units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Free text about the parameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

impl Param {
    /// A parameter with no formula and no limits.
    pub fn new(value: Value) -> Self {
        Self {
            value,
            expr: None,
            min: None,
            max: None,
            comment: None,
        }
    }

    /// Sets the formula text.
    #[must_use]
    pub fn with_expr(mut self, expr: impl Into<String>) -> Self {
        self.expr = Some(expr.into());
        self
    }

    /// Sets the limits for numeric values.
    #[must_use]
    pub fn with_limits(mut self, min: Option<f64>, max: Option<f64>) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// Checks finiteness, limit consistency and that the value is in range.
    ///
    /// # Errors
    /// [`DocError::InvalidValue`] or [`DocError::OutOfRange`].
    pub fn validate(&self) -> Result<()> {
        if !self.value.is_finite() {
            return Err(DocError::InvalidValue("number is not finite".into()));
        }
        let count = match &self.value {
            Value::Points2(p) => p.len(),
            Value::Points3(p) => p.len(),
            _ => 0,
        };
        if count > MAX_POINTS {
            return Err(DocError::InvalidValue(format!(
                "a point list holds at most {MAX_POINTS} points"
            )));
        }
        if let Value::SubShape(r) = &self.value
            && r.name.len() > MAX_SUB_NAME
        {
            return Err(DocError::InvalidValue("sub-shape name is too long".into()));
        }
        let limits = [self.min, self.max];
        if limits.iter().flatten().any(|v| !v.is_finite()) {
            return Err(DocError::InvalidValue("limit is not finite".into()));
        }
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(DocError::InvalidValue("minimum exceeds maximum".into()));
        }
        if let Some(v) = self.value.as_number()
            && (self.min.is_some_and(|m| v < m) || self.max.is_some_and(|m| v > m))
        {
            return Err(DocError::OutOfRange {
                value: v,
                min: self.min,
                max: self.max,
            });
        }
        Ok(())
    }
}

impl From<Value> for Param {
    fn from(value: Value) -> Self {
        Param::new(value)
    }
}
