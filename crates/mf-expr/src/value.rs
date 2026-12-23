//! Values, parameter types and display formatting.

use crate::dimension::Dimension;
use crate::error::EvalError;
use crate::options::Options;
use crate::units::{Unit, UnitTable};
use serde::{Deserialize, Serialize};

/// Largest magnitude at which every whole number is representable.
pub(crate) const INTEGER_LIMIT: f64 = 9_007_199_254_740_992.0;

/// What sort of value this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Real number, possibly with a dimension.
    Real,
    /// Whole number without a dimension.
    Integer,
    /// True or false (`number` is 1 or 0).
    Boolean,
    /// Text.
    String,
}

/// The result of a formula, in internal units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Value {
    /// Sort of value.
    pub kind: Kind,
    /// Numeric value in mm, rad, kg, s.
    #[serde(default)]
    pub number: f64,
    /// Dimension of `number`.
    #[serde(default)]
    pub dimension: Dimension,
    /// Content of a string value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Value {
    fn of(kind: Kind, number: f64, dimension: Dimension) -> Self {
        Self {
            kind,
            number,
            dimension,
            text: None,
        }
    }

    /// A real number with a dimension.
    pub fn quantity(number: f64, dimension: Dimension) -> Self {
        Self::of(Kind::Real, number, dimension)
    }

    /// A dimensionless real.
    pub fn real(number: f64) -> Self {
        Self::quantity(number, Dimension::NONE)
    }

    /// A length in millimetres.
    pub fn length(mm: f64) -> Self {
        Self::quantity(mm, Dimension::LENGTH)
    }

    /// An angle in radians.
    pub fn angle(rad: f64) -> Self {
        Self::quantity(rad, Dimension::ANGLE)
    }

    /// A whole number.
    pub fn integer(n: i64) -> Self {
        Self::of(Kind::Integer, n as f64, Dimension::NONE)
    }

    /// A boolean.
    pub fn boolean(b: bool) -> Self {
        Self::of(Kind::Boolean, f64::from(u8::from(b)), Dimension::NONE)
    }

    /// A string.
    pub fn string(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::of(Kind::String, 0.0, Dimension::NONE)
        }
    }

    /// True for reals and integers.
    pub fn is_number(&self) -> bool {
        matches!(self.kind, Kind::Real | Kind::Integer)
    }

    /// Noun phrase for messages.
    pub fn describe(&self) -> String {
        match self.kind {
            Kind::Boolean => "a true/false value".to_owned(),
            Kind::String => "text".to_owned(),
            Kind::Real | Kind::Integer => self.dimension.describe(),
        }
    }

    /// Text in the chosen display units, e.g. `"25.400 mm"` or `"2.00 kg/m^3"`.
    pub fn format(&self, display: &DisplayUnits, table: &UnitTable) -> Result<String, EvalError> {
        match self.kind {
            Kind::Boolean => return Ok((self.number != 0.0).to_string()),
            Kind::String => return Ok(self.text.as_deref().unwrap_or_default().to_owned()),
            Kind::Integer => return Ok(format!("{:.0}", self.number)),
            Kind::Real => {}
        }
        let symbols = [
            &display.length,
            &display.angle,
            &display.mass,
            &display.time,
        ];
        let mut parts: Vec<(String, i8)> = symbols
            .iter()
            .zip(self.dimension.0)
            .filter(|(_, power)| *power != 0)
            .map(|(symbol, power)| ((*symbol).clone(), power))
            .collect();
        parts.sort_by_key(|(_, power)| *power < 0);
        let decimals = usize::from(display.decimals);
        if parts.is_empty() {
            return Ok(fixed(self.number, decimals));
        }
        let unknown = parts.iter().find(|(s, _)| table.get(s).is_none());
        if let Some((symbol, _)) = unknown {
            return Err(EvalError::UnknownUnit(symbol.clone()));
        }
        let unit = Unit::resolve(parts, table).ok_or(EvalError::NotFinite {
            op: "format".to_owned(),
        })?;
        Ok(format!(
            "{} {unit}",
            fixed(self.number / unit.factor, decimals)
        ))
    }
}

/// Fixed-point text that never shows a negative zero.
fn fixed(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => rest.to_owned(),
        _ => text,
    }
}

/// Unit symbols used to show values. Defaults: mm, deg, kg, s, 3 decimals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayUnits {
    /// Length unit.
    pub length: String,
    /// Angle unit.
    pub angle: String,
    /// Mass unit.
    pub mass: String,
    /// Time unit.
    pub time: String,
    /// Decimal places of reals.
    pub decimals: u8,
}

impl Default for DisplayUnits {
    fn default() -> Self {
        Self {
            length: "mm".to_owned(),
            angle: "deg".to_owned(),
            mass: "kg".to_owned(),
            time: "s".to_owned(),
            decimals: 3,
        }
    }
}

/// What a parameter holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamType {
    /// A length.
    Length,
    /// An angle.
    Angle,
    /// A dimensionless real.
    Real,
    /// A whole number.
    Integer,
    /// True or false.
    Boolean,
    /// Text.
    String,
    /// Any other dimension, such as a mass or an area.
    Quantity(Dimension),
}

impl ParamType {
    fn dimension(self) -> Dimension {
        match self {
            Self::Length => Dimension::LENGTH,
            Self::Angle => Dimension::ANGLE,
            Self::Quantity(d) => d,
            _ => Dimension::NONE,
        }
    }

    /// Checks that `value` may be assigned to the parameter `name` of this type
    /// and returns it in that type's kind.
    pub fn accept(self, name: &str, value: Value, options: &Options) -> Result<Value, EvalError> {
        let expected = match self {
            Self::Integer => "a whole number".to_owned(),
            Self::Boolean => "a true/false value".to_owned(),
            Self::String => "text".to_owned(),
            _ => self.dimension().describe(),
        };
        let mismatch = |found: String| EvalError::Mismatch {
            name: name.to_owned(),
            expected: expected.clone(),
            found,
        };
        match self {
            Self::Boolean if value.kind == Kind::Boolean => Ok(Value::boolean(value.number != 0.0)),
            Self::String if value.kind == Kind::String => Ok(value),
            Self::Boolean | Self::String => Err(mismatch(value.describe())),
            _ if !value.is_number() || value.dimension != self.dimension() => {
                Err(mismatch(value.describe()))
            }
            _ if !value.number.is_finite() => Err(EvalError::NotFinite {
                op: name.to_owned(),
            }),
            Self::Integer => {
                let whole = value.number.round();
                if (value.number - whole).abs() > options.integer_slack {
                    Err(mismatch(format!(
                        "{}; round it with round(), floor() or ceil()",
                        value.number
                    )))
                } else if whole.abs() > INTEGER_LIMIT {
                    Err(mismatch("a number too large to be exact".to_owned()))
                } else {
                    Ok(Value::of(Kind::Integer, whole + 0.0, Dimension::NONE))
                }
            }
            _ => Ok(Value::quantity(value.number, value.dimension)),
        }
    }
}
