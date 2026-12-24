//! Error types.

use crate::units::Unit;
use mf_diag::msg;
use mf_diag::msg::Msg;
use thiserror::Error;

/// Why a formula could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{}", self.msg())]
pub struct ParseError {
    /// Byte offset into the text.
    pub offset: usize,
    /// Line, from 1.
    pub line: usize,
    /// Column in characters, from 1.
    pub column: usize,
    /// What is wrong and what to do about it.
    pub message: Msg,
}

impl ParseError {
    pub(crate) fn at(text: &str, offset: usize, message: Msg) -> Self {
        let (line, column) = position(text, offset);
        Self {
            offset,
            line,
            column,
            message,
        }
    }

    /// The whole message, with its place.
    pub fn msg(&self) -> Msg {
        let message = self.message.clone();
        msg!(
            "expr.parse.at",
            line = self.line,
            column = self.column,
            cause = message
        )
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
    #[error("{}", self.msg())]
    Dimension {
        /// Operator or function.
        op: String,
        /// Explanation naming the dimensions.
        detail: Msg,
    },
    /// A boolean or text where a number was needed, or the reverse.
    #[error("{}", self.msg())]
    Type {
        /// Operator or function.
        op: String,
        /// Explanation.
        detail: Msg,
    },
    /// The result does not suit the parameter it is assigned to.
    #[error("{}", self.msg())]
    Mismatch {
        /// Parameter name.
        name: String,
        /// What the parameter holds.
        expected: Msg,
        /// What was computed.
        found: Msg,
    },
    /// Division or remainder by zero.
    #[error("{}", self.msg())]
    DivisionByZero {
        /// Operator or function.
        op: String,
    },
    /// Argument outside the function's domain.
    #[error("{}", self.msg())]
    Domain {
        /// Operator or function.
        op: String,
        /// Explanation.
        detail: Msg,
    },
    /// Infinity or not-a-number.
    #[error("{}", self.msg())]
    NotFinite {
        /// Operator or function.
        op: String,
    },
    /// A compound unit that could also mean arithmetic with a parameter.
    #[error("{}", self.msg())]
    Ambiguous {
        /// The quantity as written in canonical form.
        written: String,
        /// The clashing parameter.
        name: String,
        /// The same text read as arithmetic.
        spaced: String,
    },
    /// A name with no value.
    #[error("{}", self.msg())]
    UnknownName(String),
    /// A referenced parameter has an error of its own.
    #[error("{}", self.msg())]
    FailedDependency(String),
    /// The parameter is part of a circular definition.
    #[error("{}", self.msg())]
    Cycle(crate::set::Cycle),
    /// A hand-built expression nested beyond the limit.
    #[error("{}", self.msg())]
    TooDeep,
    /// A unit symbol that is not in the table.
    #[error("{}", self.msg())]
    UnknownUnit(String),
}

/// Why a parameter set refused a change.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum SetError {
    /// Empty, too long, or containing a backtick or control character.
    #[error("{}", self.msg())]
    InvalidName(String),
    /// The name is taken.
    #[error("{}", self.msg())]
    Duplicate(String),
    /// No such parameter.
    #[error("{}", self.msg())]
    Unknown(String),
    /// The formula does not parse.
    #[error("{}", self.msg())]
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
    #[error("{}", self.msg())]
    TooLong(String),
}

impl SetError {
    /// The message, with its stable code.
    pub fn msg(&self) -> Msg {
        match self {
            Self::InvalidName(name) => msg!("expr.set.invalid_name", name = name),
            Self::Duplicate(name) => msg!("expr.set.duplicate", name = name),
            Self::Unknown(name) => msg!("expr.set.unknown", name = name),
            Self::Parse { name, error } => {
                msg!("expr.set.formula", name = name, cause = error.msg())
            }
            Self::Value(error) => error.msg(),
            Self::TooLong(name) => msg!("expr.set.too_long", name = name),
        }
    }
}

impl EvalError {
    /// The message, with its stable code.
    pub fn msg(&self) -> Msg {
        match self {
            Self::Dimension { op, detail }
            | Self::Type { op, detail }
            | Self::Domain { op, detail } => {
                msg!("expr.eval.operation", op = op, cause = detail.clone())
            }
            Self::Mismatch {
                name,
                expected,
                found,
            } => msg!(
                "expr.eval.mismatch",
                name = name,
                expected = expected.clone(),
                found = found.clone()
            ),
            Self::DivisionByZero { op } => msg!("expr.eval.division_by_zero", op = op),
            Self::NotFinite { op } => msg!("expr.eval.not_finite", op = op),
            Self::Ambiguous {
                written,
                name,
                spaced,
            } => msg!(
                "expr.eval.ambiguous",
                written = written,
                name = name,
                spaced = spaced
            ),
            Self::UnknownName(name) => msg!("expr.eval.unknown_name", name = name),
            Self::FailedDependency(name) => msg!("expr.eval.failed_dependency", name = name),
            Self::Cycle(cycle) => msg!("expr.eval.cycle", cycle = cycle.to_string()),
            Self::TooDeep => msg!("expr.eval.too_deep"),
            Self::UnknownUnit(unit) => msg!("expr.eval.unknown_unit", unit = unit),
        }
    }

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
