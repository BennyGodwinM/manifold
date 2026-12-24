//! The static pass over code that is not run: the branch `if` does not take and
//! the side `and` / `or` skips.
//!
//! It reports what is wrong however the values turn out (unknown names,
//! ambiguous units, dimensions and types that cannot fit) and never a numeric
//! error. It returns a value standing for the result's type and dimension, whose
//! number means nothing, or `None` where that depends on a failed parameter or
//! on a value not worked out. It visits each node once.

use crate::ast::{BinaryOp, Expr, Function};
use crate::dimension::Dimension;
use crate::error::EvalError;
use crate::eval::{Evaluator, Found, need_boolean, need_number, same_dimension};
use crate::value::{Kind, Value};
use mf_diag::msg;
use mf_diag::msg::Msg;

type Shape = Result<Option<Value>, EvalError>;

fn number(dimension: Dimension) -> Option<Value> {
    Some(Value::quantity(0.0, dimension))
}

fn boolean() -> Option<Value> {
    Some(Value::boolean(false))
}

/// Two shapes that must be numbers of one dimension; either tells the result.
fn matching(op: &str, a: Option<Value>, b: Option<Value>) -> Shape {
    match (&a, &b) {
        (Some(x), Some(y)) => same_dimension(op, x, y)?,
        (Some(x), None) | (None, Some(x)) => need_number(op, x)?,
        (None, None) => {}
    }
    Ok(a.or(b))
}

/// The branches of an `if`: one sort, and for numbers one dimension.
pub(crate) fn branches(a: &Value, b: &Value) -> Result<(), EvalError> {
    if a.is_number() && b.is_number() {
        return same_dimension("if", a, b);
    }
    if a.kind == b.kind {
        return Ok(());
    }
    Err(EvalError::Type {
        op: "if".to_owned(),
        detail: msg!(
            "expr.eval.branches",
            first = a.describe(),
            second = b.describe()
        ),
    })
}

impl Evaluator<'_> {
    pub(crate) fn infer(&self, expr: &Expr, depth: usize) -> Shape {
        let depth = depth.checked_sub(1).ok_or(EvalError::TooDeep)?;
        Ok(match expr {
            Expr::Number(_) | Expr::Constant(_) => number(Dimension::NONE),
            Expr::Quantity(v, unit) => {
                self.unambiguous(*v, unit)?;
                number(unit.dimension)
            }
            Expr::Bool(_) => boolean(),
            Expr::Text(_) => Some(Value::string("")),
            Expr::Name(n) => match (self.lookup)(n) {
                Found::Value(v) => Some(v),
                Found::Failed => None,
                Found::Unknown => return Err(EvalError::UnknownName(n.clone())),
            },
            Expr::Neg(a) => matching("-", self.infer(a, depth)?, None)?,
            Expr::Not(a) => {
                if let Some(a) = self.infer(a, depth)? {
                    need_boolean("not", &a)?;
                }
                boolean()
            }
            Expr::Binary(op, a, b) => {
                let (x, y) = (self.infer(a, depth)?, self.infer(b, depth)?);
                self.infer_binary(*op, x, y, b)?
            }
            Expr::Chain(first, rest) => {
                let mut shape = self.infer(first, depth)?;
                for (op, e) in rest {
                    let next = self.infer(e, depth)?;
                    shape = self.infer_binary(*op, shape, next, e)?;
                }
                shape
            }
            Expr::Call(function, args) => {
                let shapes = args
                    .iter()
                    .map(|a| self.infer(a, depth))
                    .collect::<Result<Vec<_>, _>>()?;
                self.infer_call(*function, shapes)?
            }
        })
    }

    fn infer_binary(
        &self,
        op: BinaryOp,
        a: Option<Value>,
        b: Option<Value>,
        exponent: &Expr,
    ) -> Shape {
        let name = op.symbol();
        Ok(match op {
            BinaryOp::And | BinaryOp::Or => {
                for side in [a, b].iter().flatten() {
                    need_boolean(name, side)?;
                }
                boolean()
            }
            BinaryOp::Add | BinaryOp::Sub => matching(name, a, b)?,
            BinaryOp::Mul | BinaryOp::Div => {
                for side in [&a, &b].into_iter().flatten() {
                    need_number(name, side)?;
                }
                let (Some(a), Some(b)) = (a, b) else {
                    return Ok(None);
                };
                let dimension = if op == BinaryOp::Mul {
                    a.dimension.product(b.dimension)
                } else {
                    a.dimension.quotient(b.dimension)
                };
                dimension.and_then(number)
            }
            BinaryOp::Pow => {
                for side in [&a, &b].into_iter().flatten() {
                    need_number(name, side)?;
                }
                if let Some(b) = b.filter(|b| !b.dimension.is_none()) {
                    return Err(EvalError::Dimension {
                        op: name.to_owned(),
                        detail: msg!("expr.eval.exponent", found = b.dimension.describe()),
                    });
                }
                match a {
                    Some(a) if a.dimension.is_none() => number(Dimension::NONE),
                    Some(a) => self
                        .constant(exponent)
                        .and_then(|p| a.dimension.power(p, self.options.equality_rel))
                        .and_then(number),
                    None => None,
                }
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                if let (Some(a), Some(b)) = (a, b) {
                    if a.is_number() || b.is_number() {
                        same_dimension(name, &a, &b)?;
                    } else if a.kind != b.kind {
                        return Err(EvalError::Type {
                            op: name.to_owned(),
                            detail: msg!(
                                "expr.eval.compare",
                                first = a.describe(),
                                second = b.describe()
                            ),
                        });
                    }
                }
                boolean()
            }
            _ => {
                matching(name, a, b)?;
                boolean()
            }
        })
    }

    /// The value of an exponent made only of numbers, parameters and arithmetic.
    fn constant(&self, expr: &Expr) -> Option<f64> {
        let apply = |op: BinaryOp, a: f64, b: f64| match op {
            BinaryOp::Add => Some(a + b),
            BinaryOp::Sub => Some(a - b),
            BinaryOp::Mul => Some(a * b),
            BinaryOp::Div => Some(a / b),
            _ => None,
        };
        match expr {
            Expr::Number(v) => Some(*v),
            Expr::Name(n) => match (self.lookup)(n) {
                Found::Value(v) if v.is_number() && v.dimension.is_none() => Some(v.number),
                _ => None,
            },
            Expr::Neg(a) => self.constant(a).map(|a| -a),
            Expr::Chain(first, rest) => {
                rest.iter().try_fold(self.constant(first)?, |a, (op, e)| {
                    apply(*op, a, self.constant(e)?)
                })
            }
            _ => None,
        }
    }

    fn infer_call(&self, f: Function, shapes: Vec<Option<Value>>) -> Shape {
        let name = f.name();
        let mut rest = shapes.into_iter();
        let first = rest.next().flatten();
        let dimension_error = |detail: Msg| EvalError::Dimension {
            op: name.to_owned(),
            detail,
        };
        // A single argument that must be a number of exactly this dimension.
        let needs = |x: &Option<Value>, wanted: Dimension| {
            let Some(x) = x else { return Ok(()) };
            need_number(name, x)?;
            if x.dimension == wanted {
                return Ok(());
            }
            let key = if wanted == Dimension::ANGLE && x.dimension.is_none() {
                "expr.eval.needs_unit"
            } else {
                "expr.eval.needs"
            };
            Err(dimension_error(msg!(
                key,
                wanted = wanted.describe(),
                found = x.dimension.describe()
            )))
        };
        Ok(match f {
            Function::If => {
                if let Some(c) = &first {
                    need_boolean(name, c)?;
                }
                let a = rest.next().flatten();
                let b = rest.next().flatten();
                if let (Some(a), Some(b)) = (&a, &b) {
                    branches(a, b)?;
                }
                a.or(b)
            }
            Function::Sqrt => {
                let Some(x) = first else { return Ok(None) };
                need_number(name, &x)?;
                let root = x.dimension.power(0.5, 0.0).ok_or_else(|| {
                    dimension_error(msg!("expr.eval.no_root", found = x.dimension.describe()))
                })?;
                number(root)
            }
            Function::Abs => matching(name, first, None)?,
            Function::Min | Function::Max | Function::Mod | Function::Hypot => {
                rest.try_fold(first, |a, b| matching(name, a, b))?
            }
            Function::Atan2 => {
                matching(name, first, rest.next().flatten())?;
                number(Dimension::ANGLE)
            }
            Function::Sin | Function::Cos | Function::Tan => {
                needs(&first, Dimension::ANGLE)?;
                number(Dimension::NONE)
            }
            Function::Asin | Function::Acos | Function::Atan => {
                needs(&first, Dimension::NONE)?;
                number(Dimension::ANGLE)
            }
            Function::Exp | Function::Ln | Function::Log10 => {
                needs(&first, Dimension::NONE)?;
                number(Dimension::NONE)
            }
            Function::Floor | Function::Ceil | Function::Round => match rest.next() {
                Some(step) => matching(name, first, step)?,
                None => {
                    if let Some(x) = &first {
                        need_number(name, x)?;
                        if x.dimension != Dimension::NONE && x.kind != Kind::Boolean {
                            return Err(dimension_error(msg!(
                                "expr.eval.step",
                                found = x.dimension.describe(),
                                function = name
                            )));
                        }
                    }
                    number(Dimension::NONE)
                }
            },
        })
    }
}
