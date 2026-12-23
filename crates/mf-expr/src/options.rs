//! Limits, tolerances and the unit table.

use crate::units::UnitTable;

/// Largest [`Options::max_depth`] honoured; higher settings are clamped to it so
/// that no setting can overflow the stack.
pub const DEPTH_CEILING: usize = 256;

/// Settings for parsing and evaluation.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Longest formula in bytes. Default 65536.
    pub max_len: usize,
    /// Tallest expression tree (a chain `a + b + c` adds one level per operator);
    /// parentheses and prefix operators may nest twice this deep. Default 200.
    pub max_depth: usize,
    /// Relative tolerance of comparisons between numbers. Default 1e-9.
    pub equality_rel: f64,
    /// Absolute tolerance of comparisons, for values near zero. Default 1e-12.
    pub equality_abs: f64,
    /// How far from a whole number a value may be and still count as round-off,
    /// for integer parameters and for `floor`, `ceil` and `round`. Default 1e-9.
    pub integer_slack: f64,
    /// Units accepted after numbers.
    pub units: UnitTable,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_len: 64 * 1024,
            max_depth: 200,
            equality_rel: 1e-9,
            equality_abs: 1e-12,
            integer_slack: 1e-9,
            units: UnitTable::default(),
        }
    }
}

impl Options {
    pub(crate) fn depth(&self) -> usize {
        self.max_depth.min(DEPTH_CEILING)
    }

    /// Equality of two numbers under these tolerances.
    pub fn nearly_equal(&self, a: f64, b: f64) -> bool {
        a == b
            || (a - b).abs()
                <= self
                    .equality_abs
                    .max(self.equality_rel * a.abs().max(b.abs()))
    }
}
