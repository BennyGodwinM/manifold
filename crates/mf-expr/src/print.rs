//! Canonical text of an expression.

use crate::ast::{BinaryOp, Expr};
use crate::lexer::{self, TokenKind};
use crate::units::KEYWORDS;
use std::fmt::{self, Write};

const NOT: u8 = 3;
const NEG: u8 = 7;
const ATOM: u8 = 9;

fn precedence(expr: &Expr) -> u8 {
    match expr {
        Expr::Binary(op, ..) => op.precedence(),
        Expr::Chain(first, rest) => rest
            .first()
            .map_or_else(|| precedence(first), |(op, _)| op.precedence()),
        Expr::Not(_) => NOT,
        Expr::Neg(_) => NEG,
        _ => ATOM,
    }
}

fn wrapped(f: &mut fmt::Formatter<'_>, expr: &Expr, parens: bool) -> fmt::Result {
    if parens {
        write!(f, "({expr})")
    } else {
        write!(f, "{expr}")
    }
}

/// Shortest text that reads back as exactly this number.
fn number(f: &mut fmt::Formatter<'_>, value: f64) -> fmt::Result {
    let text = format!("{value:?}");
    f.write_str(text.strip_suffix(".0").unwrap_or(&text))
}

fn is_bare(name: &str) -> bool {
    if KEYWORDS.contains(&name) {
        return false;
    }
    match lexer::tokens(name).as_deref() {
        Ok([first, _end]) => {
            matches!(&first.kind, TokenKind::Name { text, quoted: false } if text == name)
                && first.end == name.len()
        }
        _ => false,
    }
}

fn string(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_char('"')?;
    for c in text.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            _ => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(v) => number(f, *v),
            Self::Quantity(v, unit) => {
                number(f, *v)?;
                write!(f, "{unit}")
            }
            Self::Bool(b) => write!(f, "{b}"),
            Self::Text(t) => string(f, t),
            Self::Constant(c) => f.write_str(c.name()),
            Self::Name(n) if is_bare(n) => f.write_str(n),
            Self::Name(n) => write!(f, "`{n}`"),
            Self::Neg(a) => {
                f.write_str("-")?;
                wrapped(f, a, precedence(a) < NEG)
            }
            Self::Not(a) => {
                f.write_str("not ")?;
                wrapped(f, a, precedence(a) < NOT)
            }
            Self::Binary(BinaryOp::Pow, a, b) => {
                // A bare `5mm^2` would read as square millimetres.
                let quantity = matches!(**a, Self::Quantity(..));
                wrapped(f, a, quantity || precedence(a) < ATOM)?;
                f.write_str("^")?;
                wrapped(f, b, precedence(b) < NEG)
            }
            Self::Binary(op, a, b) => {
                let p = op.precedence();
                // Comparisons do not chain.
                let left = precedence(a) < p || (p == 4 && precedence(a) == p);
                wrapped(f, a, left)?;
                write!(f, " {} ", op.symbol())?;
                wrapped(f, b, precedence(b) <= p)
            }
            Self::Chain(first, rest) => {
                let p = precedence(self);
                wrapped(f, first, precedence(first) < p)?;
                for (op, e) in rest {
                    write!(f, " {} ", op.symbol())?;
                    wrapped(f, e, precedence(e) <= p)?;
                }
                Ok(())
            }
            Self::Call(function, args) => {
                write!(f, "{}(", function.name())?;
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                f.write_str(")")
            }
        }
    }
}
