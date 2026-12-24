//! Physical dimensions: integer exponents of length, angle, mass and time.

use serde::{Deserialize, Serialize};
use std::fmt;

use mf_diag::msg;
use mf_diag::msg::Msg;

/// Exponents of the four base dimensions, in the order length, angle, mass, time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Dimension(pub [i8; 4]);

impl Dimension {
    /// A pure number.
    pub const NONE: Dimension = Dimension([0, 0, 0, 0]);
    /// Length (millimetre).
    pub const LENGTH: Dimension = Dimension([1, 0, 0, 0]);
    /// Angle (radian).
    pub const ANGLE: Dimension = Dimension([0, 1, 0, 0]);
    /// Mass (kilogram).
    pub const MASS: Dimension = Dimension([0, 0, 1, 0]);
    /// Time (second).
    pub const TIME: Dimension = Dimension([0, 0, 0, 1]);

    /// True for a pure number.
    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    /// Dimension of a product; `None` if an exponent overflows.
    pub fn product(self, other: Dimension) -> Option<Dimension> {
        self.zip(other, i8::checked_add)
    }

    /// Dimension of a quotient; `None` if an exponent overflows.
    pub fn quotient(self, other: Dimension) -> Option<Dimension> {
        self.zip(other, i8::checked_sub)
    }

    /// Dimension raised to `power`; `None` unless every exponent stays an integer
    /// (within `slack`) and in range.
    pub fn power(self, power: f64, slack: f64) -> Option<Dimension> {
        let mut out = [0i8; 4];
        for (slot, exponent) in out.iter_mut().zip(self.0) {
            if exponent == 0 {
                continue;
            }
            let scaled = f64::from(exponent) * power;
            let whole = scaled.round();
            if (scaled - whole).abs() > slack || whole.abs() > f64::from(i8::MAX) {
                return None;
            }
            *slot = whole as i8;
        }
        Some(Dimension(out))
    }

    fn zip(self, other: Dimension, op: fn(i8, i8) -> Option<i8>) -> Option<Dimension> {
        let mut out = [0i8; 4];
        for ((slot, a), b) in out.iter_mut().zip(self.0).zip(other.0) {
            *slot = op(a, b)?;
        }
        Some(Dimension(out))
    }

    /// Noun phrase for messages: "a length", "an area", "a number".
    pub fn describe(self) -> Msg {
        Msg::new(match self.0 {
            [0, 0, 0, 0] => "expr.kind.number",
            [1, 0, 0, 0] => "expr.kind.length",
            [2, 0, 0, 0] => "expr.kind.area",
            [3, 0, 0, 0] => "expr.kind.volume",
            [0, 1, 0, 0] => "expr.kind.angle",
            [0, 0, 1, 0] => "expr.kind.mass",
            [0, 0, 0, 1] => "expr.kind.time",
            [-3, 0, 1, 0] => "expr.kind.density",
            _ => return msg!("expr.kind.other", dimension = self.to_string()),
        })
    }
}

impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (name, exponent) in ["length", "angle", "mass", "time"].iter().zip(self.0) {
            if exponent == 0 {
                continue;
            }
            if !first {
                f.write_str("*")?;
            }
            first = false;
            f.write_str(name)?;
            if exponent != 1 {
                write!(f, "^{exponent}")?;
            }
        }
        if first {
            f.write_str("dimensionless")?;
        }
        Ok(())
    }
}
