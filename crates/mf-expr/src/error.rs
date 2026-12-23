//! Error types.

use crate::units::Unit;
use thiserror::Error;

/// Why a formula could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("line {line}, column {column}: {message}")]
pub struct ParseError {
    /// Byte offset into the text.
    pub offset: usize,
    /// Line, from 1.
    pub line: usize,
    /// Column in characters, from 1.
    pub column: usize,
    /// What is wrong and what to do about it.
    pub message: String,
}

impl ParseError {
    pub(crate) fn at(text: &str, offset: usize, message: impl Into<String>) -> Self {
        let (line, column) = position(text, offset);
        Self {
            offset,
            line,
            column,
            message: message.into(),
        }
    }
}

/// Line and column (both from 1) of a byte offset.
pub(crate) fn position(text: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for (at, c) in text.char_indices() {
        if at >= offset {
            break;
        }
        if c == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

/// Why a formula has no value.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum EvalError {
    /// Operands whose dimensions do not fit the operation.
    #[error("{op}: {detail}")]
    Dimension {
        /// Operator or function.
        op: String,
        /// Explanation naming the dimensions.
        detail: String,
    },
    /// A boolean or text where a number was needed, or the reverse.
    #[error("{op}: {detail}")]
    Type {
        /// Operator or function.
        op: String,
        /// Explanation.
        detail: String,
    },
    /// The result does not suit the parameter it is assigned to.
    #[error("{name} expects {expected}, the formula gives {found}")]
    Mismatch {
        /// Parameter name.
        name: String,
        /// What the parameter holds.
        expected: String,
        /// What was computed.
        found: String,
    },
    /// Division or remainder by zero.
    #[error("{op}: division by zero")]
    DivisionByZero {
        /// Operator or function.
        op: String,
    },
    /// Argument outside the function's domain.
    #[error("{op}: {detail}")]
    Domain {
        /// Operator or function.
        op: String,
        /// Explanation.
        detail: String,
    },
    /// Infinity or not-a-number.
    #[error("{op}: the result is too large or undefined")]
    NotFinite {
        /// Operator or function.
        op: String,
    },
    /// A compound unit that could also mean arithmetic with a parameter.
    #[error(
        "{written} is ambiguous: {name} is also a parameter; write {spaced} \
         to use the parameter, or rename it"
    )]
    Ambiguous {
        /// The quantity as written in canonical form.
        written: String,
        /// The clashing parameter.
        name: String,
        /// The same text read as arithmetic.
        spaced: String,
    },
    /// A name with no value.
    #[error("unknown parameter {0}")]
    UnknownName(String),
    /// A referenced parameter has an error of its own.
    #[error("depends on failed parameter {0}")]
    FailedDependency(String),
    /// The parameter is part of a circular definition.
    #[error("circular definition: {0}")]
    Cycle(crate::set::Cycle),
    /// A hand-built expression nested beyond the limit.
    #[error("the expression is nested too deeply")]
    TooDeep,
    /// A unit symbol that is not in the table.
    #[error("unknown unit {0}")]
    UnknownUnit(String),
}

/// Why a parameter set refused a change.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum SetError {
    /// Empty, too long, or containing a backtick or control character.
    #[error("{0:?} is not a usable parameter name")]
    InvalidName(String),
    /// The name is taken.
    #[error("a parameter named {0} already exists")]
    Duplicate(String),
    /// No such parameter.
    #[error("no parameter named {0}")]
    Unknown(String),
    /// The formula does not parse.
    #[error("formula of {name}: {error}")]
    Parse {
        /// Parameter name.
        name: String,
        /// The parse error.
        error: crate::error::ParseError,
    },
    /// A literal that does not suit the parameter type.
    #[error(transparent)]
    Value(#[from] EvalError),
    /// The formula in canonical form exceeds the length limit.
    #[error("formula of {0} is too long")]
    TooLong(String),
}

impl EvalError {
    /// `at` is the index of the unit part that clashes with `name`.
    pub(crate) fn ambiguous(value: f64, unit: &Unit, at: usize, name: String) -> Self {
        let (head, tail) = unit.parts.split_at(at.min(unit.parts.len()));
        let joint = match tail.first() {
            Some((_, power)) if *power < 0 => "/",
            _ => "*",
        };
        // After the joint the first power is shown without its sign.
        let mut tail = tail.to_vec();
        if joint == "/" {
            for part in &mut tail {
                part.1 = part.1.saturating_neg();
            }
        }
        let text = |parts: &[(String, i8)]| {
            let unit = Unit {
                parts: parts.to_vec(),
                ..unit.clone()
            };
            unit.to_string()
        };
        Self::Ambiguous {
            written: format!("{value}{unit}"),
            spaced: format!("{value}{} {joint} {}", text(head), text(&tail)),
            name,
        }
    }
}
