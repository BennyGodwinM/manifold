//! The kernel's errors in the words of a user. Every reason the kernel gives is
//! data with a stable code; the code is the key of the string table that says
//! what is wrong and what to change. An error this version has no words for
//! (a variant added to the kernel) still says something: the kernel's text.

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_geom::GeomError;
use mf_geom::reason::{Field, Value};
use mf_math::FrameError;
use mf_ops::{Cause, OpsError};
use mf_topo::TopoError;

/// A value of a reason as the value of a message.
fn argument(value: Value) -> Arg {
    match value {
        Value::Length(v) => Arg::Length(v),
        Value::Angle(v) => Arg::Angle(v),
        Value::Number(v) => Arg::Number(v),
        Value::Count(n) => Arg::from(n),
        Value::Text(t) => Arg::Text(t),
        Value::List(items) => Arg::List(items.into_iter().map(argument).collect()),
        Value::Reason(code, args) => Arg::from(keyed(code, args)),
    }
}

/// The message of a reason: its code is the key.
pub(crate) fn keyed(code: &'static str, args: Vec<(&'static str, Value)>) -> Msg {
    args.into_iter()
        .fold(Msg::new(code), |message, (name, value)| {
            message.arg(name, argument(value))
        })
}

/// The message of `cause`, or the generic one with `detail` where the table
/// has no words for it.
fn worded(cause: &Cause, detail: &dyn std::fmt::Display) -> Msg {
    if let Value::Reason(code, args) = cause.value() {
        let message = keyed(code, args);
        if message.known() {
            return message;
        }
    }
    msg!("feat.kernel.other", detail = detail.to_string())
}

pub(crate) fn ops(error: &OpsError) -> Msg {
    worded(&Cause::ops(error), error)
}

pub(crate) fn topo(error: &TopoError) -> Msg {
    worded(&Cause::topo(error), error)
}

pub(crate) fn geom(error: &GeomError) -> Msg {
    worded(&Cause::geom(error), error)
}

/// A placement or axis that cannot be set up.
pub(crate) fn frame(_: &FrameError) -> Msg {
    Msg::new("geom.frame")
}

#[cfg(test)]
mod tests;
