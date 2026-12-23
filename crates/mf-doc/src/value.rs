//! Typed parameter values.

use crate::error::{DocError, Result};
use crate::node::NodeId;
use serde::{Deserialize, Serialize};

/// The identity transform, column-major.
pub const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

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
    /// Position in millimetres.
    Point([f64; 3]),
    /// Direction or displacement.
    Vector([f64; 3]),
    /// 4x4 transform, column-major (the layout of `glam::DMat4::to_cols_array`).
    Transform([f64; 16]),
    /// Reference to another node; creates a dependency.
    Ref(NodeId),
    /// References to several nodes; each creates a dependency.
    RefList(Vec<NodeId>),
}

impl Value {
    /// Node ids this value refers to.
    pub fn refs(&self) -> &[NodeId] {
        match self {
            Value::Ref(id) => std::slice::from_ref(id),
            Value::RefList(ids) => ids,
            _ => &[],
        }
    }

    /// The number of a `Length`, `Angle`, `Real` or `Int` value.
    pub fn as_number(&self) -> Option<f64> {
        match *self {
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => Some(v),
            Value::Int(v) => Some(v as f64),
            _ => None,
        }
    }

    /// Whether every floating point component is finite.
    pub fn is_finite(&self) -> bool {
        match self {
            Value::Length(v) | Value::Angle(v) | Value::Real(v) => v.is_finite(),
            Value::Point(p) | Value::Vector(p) => p.iter().all(|v| v.is_finite()),
            Value::Transform(m) => m.iter().all(|v| v.is_finite()),
            _ => true,
        }
    }
}

/// A node parameter: a value with optional formula text and limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    /// Current value.
    pub value: Value,
    /// Formula text; stored now, evaluated in a later stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// Lower limit for numeric values, in internal units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Upper limit for numeric values, in internal units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl Param {
    /// A parameter with no formula and no limits.
    pub fn new(value: Value) -> Self {
        Self {
            value,
            expr: None,
            min: None,
            max: None,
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
