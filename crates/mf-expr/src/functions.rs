//! Built-in functions other than `if`.

use crate::ast::Function;
use crate::dimension::Dimension;
use crate::error::EvalError;
use crate::eval::{need_number, numeric, same_dimension};
use crate::options::Options;
use crate::value::{Kind, Value};
use mf_diag::msg;
use mf_diag::msg::Msg;

pub(crate) fn call(f: Function, args: &[Value], options: &Options) -> Result<Value, EvalError> {
    let name = f.name();
    let Some(x) = args.first() else {
        return Err(EvalError::Type {
            op: name.to_owned(),
            detail: msg!("expr.eval.one_argument"),
        });
    };
    need_number(name, x)?;
    let integer = args.iter().all(|a| a.kind == Kind::Integer);
    let second = || {
        args.get(1).ok_or_else(|| EvalError::Type {
            op: name.to_owned(),
            detail: msg!("expr.eval.two_arguments"),
        })
    };
    let domain = |key: &'static str| EvalError::Domain {
        op: name.to_owned(),
        detail: Msg::new(key),
    };
    let dimension_error = |detail: Msg| EvalError::Dimension {
        op: name.to_owned(),
        detail,
    };
    let pure = || {
        if x.dimension.is_none() {
            Ok(x.number)
        } else {
            Err(dimension_error(msg!(
                "expr.eval.needs_number",
                found = x.dimension.describe()
            )))
        }
    };
    let angle = || {
        if x.dimension == Dimension::ANGLE {
            return Ok(x.number);
        }
        let key = if x.dimension.is_none() {
            "expr.eval.needs_unit"
        } else {
            "expr.eval.needs"
        };
        Err(dimension_error(msg!(
            key,
            wanted = Dimension::ANGLE.describe(),
            found = x.dimension.describe()
        )))
    };
    let real = |number: f64, dimension: Dimension| numeric(name, number, dimension, false);
    // Arguments of asin and acos, forgiving round-off just beyond the ends.
    let unit_range = || {
        let v = pure()?;
        if v.abs() > 1.0 + options.equality_rel {
            return Err(domain("expr.eval.unit_range"));
        }
        Ok(v.clamp(-1.0, 1.0))
    };
    let positive = || {
        let v = pure()?;
        if v <= 0.0 {
            return Err(domain("expr.eval.positive"));
        }
        Ok(v)
    };
    match f {
        Function::Sqrt => {
            if x.number < 0.0 {
                return Err(domain("expr.eval.negative_root"));
            }
            let dimension = x.dimension.power(0.5, 0.0).ok_or_else(|| {
                dimension_error(msg!("expr.eval.no_root", found = x.dimension.describe()))
            })?;
            real(x.number.sqrt(), dimension)
        }
        Function::Abs => numeric(name, x.number.abs(), x.dimension, integer),
        Function::Min | Function::Max => {
            let mut best = x.number;
            for other in args.iter().skip(1) {
                same_dimension(name, x, other)?;
                best = if f == Function::Min {
                    best.min(other.number)
                } else {
                    best.max(other.number)
                };
            }
            numeric(name, best, x.dimension, integer)
        }
        Function::Sin => real(angle()?.sin(), Dimension::NONE),
        Function::Cos => real(angle()?.cos(), Dimension::NONE),
        Function::Tan => real(angle()?.tan(), Dimension::NONE),
        Function::Asin => real(unit_range()?.asin(), Dimension::ANGLE),
        Function::Acos => real(unit_range()?.acos(), Dimension::ANGLE),
        Function::Atan => real(pure()?.atan(), Dimension::ANGLE),
        Function::Atan2 => {
            let other = second()?;
            same_dimension(name, x, other)?;
            if x.number == 0.0 && other.number == 0.0 {
                return Err(domain("expr.eval.no_direction"));
            }
            real(x.number.atan2(other.number), Dimension::ANGLE)
        }
        Function::Hypot => {
            let other = second()?;
            same_dimension(name, x, other)?;
            real(x.number.hypot(other.number), x.dimension)
        }
        Function::Exp => real(pure()?.exp(), Dimension::NONE),
        Function::Ln => real(positive()?.ln(), Dimension::NONE),
        Function::Log10 => real(positive()?.log10(), Dimension::NONE),
        Function::Mod => {
            let other = second()?;
            same_dimension(name, x, other)?;
            let d = other.number;
            if d == 0.0 {
                return Err(EvalError::DivisionByZero {
                    op: name.to_owned(),
                });
            }
            // The result takes the sign of the divisor: mod(-30deg, 360deg) = 330deg.
            let r = x.number % d;
            let r = if r != 0.0 && (r < 0.0) != (d < 0.0) {
                r + d
            } else {
                r
            };
            numeric(name, r, x.dimension, integer)
        }
        Function::Floor | Function::Ceil | Function::Round => {
            let step = match args.get(1) {
                Some(step) => {
                    same_dimension(name, x, step)?;
                    if step.number == 0.0 {
                        return Err(EvalError::DivisionByZero {
                            op: name.to_owned(),
                        });
                    }
                    step.number.abs()
                }
                None if x.dimension.is_none() => 1.0,
                None => {
                    return Err(dimension_error(msg!(
                        "expr.eval.step",
                        found = x.dimension.describe(),
                        function = name
                    )));
                }
            };
            let q = x.number / step;
            // A quotient within round-off of a whole number is that number.
            let near = q.round();
            let whole = match f {
                _ if (q - near).abs() <= options.integer_slack => near,
                Function::Floor => q.floor(),
                Function::Ceil => q.ceil(),
                _ => near,
            };
            let whole_step = args.get(1).is_none_or(|s| s.kind == Kind::Integer);
            let integer = x.dimension.is_none() && whole_step;
            numeric(name, whole * step, x.dimension, integer)
        }
        Function::If => Err(domain("expr.eval.if_values")),
    }
}
