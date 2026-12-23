//! Evaluation of operators; functions are in `functions`.

use crate::ast::{BinaryOp, Expr, Function};
use crate::dimension::Dimension;
use crate::error::EvalError;
use crate::functions;
use crate::infer::branches;
use crate::options::Options;
use crate::units::Unit;
use crate::value::{INTEGER_LIMIT, Kind, Value};

/// Evaluates with default options; `lookup` supplies parameter values.
pub fn evaluate(expr: &Expr, lookup: &dyn Fn(&str) -> Option<Value>) -> Result<Value, EvalError> {
    evaluate_with(expr, lookup, &Options::default())
}

/// Evaluates with the given tolerances and depth limit.
pub fn evaluate_with(
    expr: &Expr,
    lookup: &dyn Fn(&str) -> Option<Value>,
    options: &Options,
) -> Result<Value, EvalError> {
    let found = |name: &str| lookup(name).map_or(Found::Unknown, Found::Value);
    Evaluator {
        lookup: &found,
        options,
    }
    .eval(expr, options.depth())
}

/// What a name stands for.
pub(crate) enum Found {
    Value(Value),
    /// A parameter that exists but has an error.
    Failed,
    Unknown,
}

/// A finite numeric result, integer if asked for and exactly representable.
pub(crate) fn numeric(
    op: &str,
    number: f64,
    dimension: Dimension,
    integer: bool,
) -> Result<Value, EvalError> {
    if !number.is_finite() {
        return Err(EvalError::NotFinite { op: op.to_owned() });
    }
    let whole =
        integer && dimension.is_none() && number.fract() == 0.0 && number.abs() <= INTEGER_LIMIT;
    let mut value = Value::quantity(number, dimension);
    if whole {
        value.kind = Kind::Integer;
    }
    Ok(value)
}

pub(crate) fn need_number(op: &str, value: &Value) -> Result<(), EvalError> {
    if value.is_number() {
        return Ok(());
    }
    Err(EvalError::Type {
        op: op.to_owned(),
        detail: format!("needs a number, not {}", value.describe()),
    })
}

pub(crate) fn need_boolean(op: &str, value: &Value) -> Result<bool, EvalError> {
    if value.kind == Kind::Boolean {
        return Ok(value.number != 0.0);
    }
    Err(EvalError::Type {
        op: op.to_owned(),
        detail: format!("needs a true/false value, not {}", value.describe()),
    })
}

/// Both numbers, of one dimension.
pub(crate) fn same_dimension(op: &str, a: &Value, b: &Value) -> Result<(), EvalError> {
    need_number(op, a)?;
    need_number(op, b)?;
    if a.dimension == b.dimension {
        return Ok(());
    }
    Err(EvalError::Dimension {
        op: op.to_owned(),
        detail: format!(
            "cannot combine {} and {}",
            a.dimension.describe(),
            b.dimension.describe()
        ),
    })
}

pub(crate) struct Evaluator<'a> {
    pub lookup: &'a dyn Fn(&str) -> Found,
    pub options: &'a Options,
}

impl Evaluator<'_> {
    pub(crate) fn eval(&self, expr: &Expr, depth: usize) -> Result<Value, EvalError> {
        let depth = depth.checked_sub(1).ok_or(EvalError::TooDeep)?;
        match expr {
            Expr::Number(v) => numeric("number", *v, Dimension::NONE, true),
            Expr::Quantity(v, unit) => {
                self.unambiguous(*v, unit)?;
                numeric("quantity", v * unit.factor, unit.dimension, false)
            }
            Expr::Bool(b) => Ok(Value::boolean(*b)),
            Expr::Text(t) => Ok(Value::string(t.as_str())),
            Expr::Constant(c) => Ok(Value::real(c.value())),
            Expr::Name(n) => match (self.lookup)(n) {
                Found::Value(v) => Ok(v),
                Found::Failed => Err(EvalError::FailedDependency(n.clone())),
                Found::Unknown => Err(EvalError::UnknownName(n.clone())),
            },
            Expr::Neg(a) => {
                let a = self.eval(a, depth)?;
                need_number("-", &a)?;
                numeric("-", -a.number, a.dimension, a.kind == Kind::Integer)
            }
            Expr::Not(a) => {
                let a = self.eval(a, depth)?;
                Ok(Value::boolean(!need_boolean("not", &a)?))
            }
            Expr::Binary(op, a, b) => {
                let a = self.eval(a, depth)?;
                self.apply(*op, a, b, depth)
            }
            Expr::Chain(first, rest) => rest
                .iter()
                .try_fold(self.eval(first, depth)?, |a, (op, b)| {
                    self.apply(*op, a, b, depth)
                }),
            Expr::Call(Function::If, args) => self.condition(args, depth),
            Expr::Call(function, args) => {
                let values = args
                    .iter()
                    .map(|a| self.eval(a, depth))
                    .collect::<Result<Vec<_>, _>>()?;
                functions::call(*function, &values, self.options)
            }
        }
    }

    /// Refuses a compound unit whose later symbols are also parameter names.
    pub(crate) fn unambiguous(&self, value: f64, unit: &Unit) -> Result<(), EvalError> {
        for (at, name) in unit.shadow_names() {
            if !matches!((self.lookup)(&name), Found::Unknown) {
                return Err(EvalError::ambiguous(value, unit, at, name));
            }
        }
        Ok(())
    }

    /// `if`: only the taken branch is run; the other is checked statically.
    fn condition(&self, args: &[Expr], depth: usize) -> Result<Value, EvalError> {
        let [condition, yes, no] = args else {
            return Err(EvalError::Type {
                op: "if".to_owned(),
                detail: "takes 3 arguments".to_owned(),
            });
        };
        let chosen = need_boolean("if", &self.eval(condition, depth)?)?;
        let (taken, other) = if chosen { (yes, no) } else { (no, yes) };
        let value = self.eval(taken, depth)?;
        if let Some(other) = self.infer(other, depth)? {
            branches(&value, &other)?;
        }
        Ok(value)
    }

    /// One operator applied to a left value and a right expression.
    fn apply(&self, op: BinaryOp, a: Value, b: &Expr, depth: usize) -> Result<Value, EvalError> {
        let name = op.symbol();
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let left = need_boolean(name, &a)?;
            if left == (op == BinaryOp::Or) {
                if let Some(skipped) = self.infer(b, depth)? {
                    need_boolean(name, &skipped)?;
                }
                return Ok(Value::boolean(left));
            }
            let right = need_boolean(name, &self.eval(b, depth)?)?;
            return Ok(Value::boolean(right));
        }
        let b = self.eval(b, depth)?;
        let integer = a.kind == Kind::Integer && b.kind == Kind::Integer;
        match op {
            BinaryOp::Add | BinaryOp::Sub => {
                same_dimension(name, &a, &b)?;
                let sum = if op == BinaryOp::Add {
                    a.number + b.number
                } else {
                    a.number - b.number
                };
                numeric(name, sum, a.dimension, integer)
            }
            BinaryOp::Mul | BinaryOp::Div => {
                need_number(name, &a)?;
                need_number(name, &b)?;
                let multiply = op == BinaryOp::Mul;
                if !multiply && b.number == 0.0 {
                    return Err(EvalError::DivisionByZero {
                        op: name.to_owned(),
                    });
                }
                let dimension = if multiply {
                    a.dimension.product(b.dimension)
                } else {
                    a.dimension.quotient(b.dimension)
                };
                let dimension = dimension.ok_or_else(|| EvalError::Dimension {
                    op: name.to_owned(),
                    detail: "the dimension is out of range".to_owned(),
                })?;
                let number = if multiply {
                    a.number * b.number
                } else {
                    a.number / b.number
                };
                numeric(name, number, dimension, integer && multiply)
            }
            BinaryOp::Pow => self.power(&a, &b),
            _ => self.compare(op, &a, &b),
        }
    }

    fn power(&self, a: &Value, b: &Value) -> Result<Value, EvalError> {
        need_number("^", a)?;
        need_number("^", b)?;
        let op = || "^".to_owned();
        if !b.dimension.is_none() {
            return Err(EvalError::Dimension {
                op: op(),
                detail: format!(
                    "the exponent must be a number, not {}",
                    b.dimension.describe()
                ),
            });
        }
        if a.number == 0.0 && b.number < 0.0 {
            return Err(EvalError::DivisionByZero { op: op() });
        }
        if a.number < 0.0 && b.number.fract() != 0.0 {
            return Err(EvalError::Domain {
                op: op(),
                detail: "a negative number cannot take a fractional power".to_owned(),
            });
        }
        let dimension = a
            .dimension
            .power(b.number, self.options.equality_rel)
            .ok_or_else(|| EvalError::Dimension {
                op: op(),
                detail: format!(
                    "{} to the power {} has no whole-number dimension",
                    a.dimension.describe(),
                    b.number
                ),
            })?;
        let integer = a.kind == Kind::Integer && b.kind == Kind::Integer && b.number >= 0.0;
        numeric("^", a.number.powf(b.number), dimension, integer)
    }

    fn compare(&self, op: BinaryOp, a: &Value, b: &Value) -> Result<Value, EvalError> {
        let name = op.symbol();
        let equality = matches!(op, BinaryOp::Eq | BinaryOp::Ne);
        let equal = if a.is_number() || !equality {
            same_dimension(name, a, b)?;
            self.options.nearly_equal(a.number, b.number)
        } else if a.kind == b.kind {
            a.number == b.number && a.text == b.text
        } else {
            return Err(EvalError::Type {
                op: name.to_owned(),
                detail: format!("cannot compare {} with {}", a.describe(), b.describe()),
            });
        };
        let less = !equal && a.number < b.number;
        let more = !equal && a.number > b.number;
        Ok(Value::boolean(match op {
            BinaryOp::Lt => less,
            BinaryOp::Le => less || equal,
            BinaryOp::Gt => more,
            BinaryOp::Ge => more || equal,
            BinaryOp::Ne => !equal,
            _ => equal,
        }))
    }
}
