//! A message before it has words: a key of the string table and named
//! arguments. Libraries report these; the program, a script report or the log
//! renders them in the current language, with lengths and angles in the units
//! of the document.
//!
//! The key doubles as the stable, machine-readable code of the message.

use std::borrow::Cow;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::i18n;

/// How numbers are written. Lengths come in millimetres, angles in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberFormat {
    /// Millimetres in one display unit.
    pub length_millimetres: f64,
    /// Symbol of the length unit.
    pub length_symbol: &'static str,
    /// Most decimals of a length.
    pub length_decimals: u8,
    /// Radians in one display unit.
    pub angle_radians: f64,
    /// Symbol of the angle unit.
    pub angle_symbol: &'static str,
    /// Most decimals of an angle.
    pub angle_decimals: u8,
}

impl Default for NumberFormat {
    /// The units of a new document: millimetres and degrees.
    fn default() -> Self {
        Self {
            length_millimetres: 1.0,
            length_symbol: "mm",
            length_decimals: 3,
            angle_radians: std::f64::consts::PI / 180.0,
            angle_symbol: "deg",
            angle_decimals: 2,
        }
    }
}

/// At most `decimals` decimals, trailing zeros dropped, never "-0". A value too
/// small or too large to read that way is written with an exponent.
fn fixed(value: f64, decimals: u8) -> String {
    if value.abs() >= 1e15 {
        return format!("{value:e}");
    }
    let mut text = format!("{value:.*}", usize::from(decimals));
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if text == "-0" {
        text.remove(0);
    }
    text
}

impl NumberFormat {
    /// "25.4 mm".
    pub fn length(&self, mm: f64) -> String {
        let value = fixed(mm / self.length_millimetres, self.length_decimals);
        format!("{value} {}", self.length_symbol)
    }

    /// "90 deg".
    pub fn angle(&self, radians: f64) -> String {
        let value = fixed(radians / self.angle_radians, self.angle_decimals);
        format!("{value} {}", self.angle_symbol)
    }
}

/// A plain number: the shortest form that reads back, never "-0".
pub fn number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else if value.abs() >= 1e15 || value.abs() < 1e-6 {
        format!("{value:e}")
    } else {
        value.to_string()
    }
}

/// One named value of a message.
///
/// The stored form (in files) is one tagged value: lengths in millimetres,
/// angles in radians, a node by its id and the name it had.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arg {
    /// A name or other text that is not translated.
    Text(String),
    /// A count.
    Int(i64),
    /// A number without a unit.
    Number(f64),
    /// A length in millimetres.
    Length(f64),
    /// An angle in radians.
    Angle(f64),
    /// A part that is itself a message.
    Msg(Box<Msg>),
    /// Several values, written with commas between them.
    List(Vec<Arg>),
    /// A node of a document, written by its name. The name is brought up to
    /// date with [`Msg::rename_nodes`] when the message is read from a file.
    Node {
        /// The node's id.
        id: u64,
        /// The name it had when the message was made.
        name: String,
    },
}

impl Arg {
    /// A node of a document.
    pub fn node(id: u64, name: impl Into<String>) -> Self {
        Self::Node {
            id,
            name: name.into(),
        }
    }

    fn known(&self) -> bool {
        match self {
            Self::Msg(m) => m.known(),
            Self::List(items) => items.iter().all(Self::known),
            _ => true,
        }
    }

    fn rename_nodes(&mut self, name_of: &dyn Fn(u64) -> Option<String>) {
        match self {
            Self::Node { id, name } => {
                if let Some(now) = name_of(*id) {
                    *name = now;
                }
            }
            Self::Msg(m) => m.rename_nodes(name_of),
            Self::List(items) => {
                for item in items {
                    item.rename_nodes(name_of);
                }
            }
            _ => {}
        }
    }

    fn render(&self, format: &NumberFormat) -> String {
        match self {
            Self::Text(t) => t.clone(),
            Self::Int(n) => n.to_string(),
            Self::Number(v) => number(*v),
            Self::Length(v) => format.length(*v),
            Self::Angle(v) => format.angle(*v),
            Self::Msg(m) => m.render(format),
            Self::Node { name, .. } => name.clone(),
            Self::List(items) => {
                let items: Vec<String> = items.iter().map(|a| a.render(format)).collect();
                items.join(", ")
            }
        }
    }
}

impl PartialEq for Arg {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Number(a), Self::Number(b))
            | (Self::Length(a), Self::Length(b))
            | (Self::Angle(a), Self::Angle(b)) => a.to_bits() == b.to_bits(),
            (Self::Msg(a), Self::Msg(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            (Self::Node { id: a, name: x }, Self::Node { id: b, name: y }) => a == b && x == y,
            _ => false,
        }
    }
}

impl Eq for Arg {}

macro_rules! from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Arg {
            fn from(n: $t) -> Self {
                Self::Int(i64::try_from(n).unwrap_or(i64::MAX))
            }
        }
    )*};
}
from_int!(i32, i64, u8, u32, u64, usize);

impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Self::Number(v)
    }
}

impl From<&str> for Arg {
    fn from(t: &str) -> Self {
        Self::Text(t.to_owned())
    }
}

impl From<String> for Arg {
    fn from(t: String) -> Self {
        Self::Text(t)
    }
}

impl From<&String> for Arg {
    fn from(t: &String) -> Self {
        Self::Text(t.clone())
    }
}

impl From<Msg> for Arg {
    fn from(m: Msg) -> Self {
        Self::Msg(Box::new(m))
    }
}

/// A key of the string table with the values of its `{name}`s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Msg(Box<Parts>);

/// Boxed, so that an error holding a message stays small in the frames of the
/// recursive readers and evaluators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Parts {
    key: Cow<'static, str>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    args: Vec<(Cow<'static, str>, Arg)>,
}

/// Key of text that comes from outside the program.
const VERBATIM: &str = "msg.verbatim";
/// Name of the argument that holds the message a wrapping message is about.
const CAUSE: &str = "cause";

impl Msg {
    /// A message without arguments.
    pub fn new(key: impl Into<Cow<'static, str>>) -> Self {
        Self(Box::new(Parts {
            key: key.into(),
            args: Vec::new(),
        }))
    }

    /// Text that is not the program's own, such as an operating system error.
    pub fn verbatim(text: impl fmt::Display) -> Self {
        Self::new(VERBATIM).arg("text", text.to_string())
    }

    /// Adds a named value.
    #[must_use]
    pub fn arg(mut self, name: &'static str, value: impl Into<Arg>) -> Self {
        self.0.args.push((Cow::Borrowed(name), value.into()));
        self
    }

    /// The stable code of the message: its key, or for a message that only says
    /// where something went wrong (it has a message as `cause`) the code of
    /// the cause.
    pub fn code(&self) -> &str {
        match self.get(CAUSE) {
            Some(Arg::Msg(cause)) => cause.code(),
            _ => &self.0.key,
        }
    }

    /// The key, without looking into a `cause`.
    pub fn key(&self) -> &str {
        &self.0.key
    }

    /// A copy in which `change` has replaced every part, however deeply
    /// nested, that it gives a new message for.
    pub fn replace(&self, change: &dyn Fn(&Msg) -> Option<Msg>) -> Msg {
        fn arg(a: &Arg, change: &dyn Fn(&Msg) -> Option<Msg>) -> Arg {
            match a {
                Arg::Msg(m) => Arg::Msg(Box::new(m.replace(change))),
                Arg::List(items) => Arg::List(items.iter().map(|a| arg(a, change)).collect()),
                other => other.clone(),
            }
        }
        if let Some(new) = change(self) {
            return new;
        }
        let mut out = self.clone();
        for (_, value) in &mut out.0.args {
            *value = arg(value, change);
        }
        out
    }

    /// The value of a named argument.
    pub fn get(&self, name: &str) -> Option<&Arg> {
        self.0.args.iter().find(|a| a.0 == name).map(|a| &a.1)
    }

    /// Whether the string table has this key and the keys of all its parts.
    pub fn known(&self) -> bool {
        i18n::tr(&self.0.key) != self.0.key && self.0.args.iter().all(|a| a.1.known())
    }

    /// Gives every node named in the message the name it has now.
    pub fn rename_nodes(&mut self, name_of: &dyn Fn(u64) -> Option<String>) {
        for (_, value) in &mut self.0.args {
            value.rename_nodes(name_of);
        }
    }

    /// The words, with numbers written by `format`.
    pub fn render(&self, format: &NumberFormat) -> String {
        let values: Vec<(&str, String)> = self
            .0
            .args
            .iter()
            .map(|(name, value)| (name.as_ref(), value.render(format)))
            .collect();
        let values: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
        i18n::tr_args(&self.0.key, &values)
    }

    /// Whether the words, in millimetres and degrees, hold `needle`.
    pub fn contains(&self, needle: &str) -> bool {
        self.to_string().contains(needle)
    }
}

impl fmt::Display for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render(&NumberFormat::default()))
    }
}

impl std::error::Error for Msg {}

/// `msg!("key")` or `msg!("key", name = value, ...)`: a [`Msg`].
#[macro_export]
macro_rules! msg {
    ($key:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::msg::Msg::new($key)$(.arg(stringify!($name), $value))*
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_units_and_never_show_minus_zero() {
        let mm = NumberFormat::default();
        assert_eq!(mm.length(-0.0), "0 mm");
        assert_eq!(mm.length(1e-9), "0 mm");
        assert_eq!(mm.length(25.4), "25.4 mm");
        let inch = NumberFormat {
            length_millimetres: 25.4,
            length_symbol: "in",
            ..mm
        };
        let message = msg!("msg.verbatim", text = Arg::Length(50.8));
        assert_eq!(message.render(&inch), "2 in");
        assert_eq!(message.to_string(), "50.8 mm");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(1e30), "1e30");
    }
}
