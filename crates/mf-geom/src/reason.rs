//! Why the kernel refused something, as data: every reason is a variant with a
//! stable code and the values it is about. No sentence is written where an
//! error is raised. The English here is for logs and tests; the program words
//! each code from its string table.

use std::fmt;

/// A value of a reason, with what it measures.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A length in millimetres.
    Length(f64),
    /// An angle in radians.
    Angle(f64),
    /// A number without a unit.
    Number(f64),
    /// A count.
    Count(u64),
    /// An identifier, such as an entity or an option name. Not a sentence.
    Text(String),
    /// Several values.
    List(Vec<Value>),
    /// Another reason.
    Reason(&'static str, Vec<(&'static str, Value)>),
}

/// A type that can be a field of a reason.
pub trait Field {
    /// The value with its unit.
    fn value(&self) -> Value;
    /// A value for listing every reason.
    fn sample() -> Self;
}

/// A length in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mm(pub f64);

/// An angle in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rad(pub f64);

macro_rules! float_field {
    ($($t:ident => $value:ident),*) => {$(
        impl fmt::Display for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }
        impl fmt::LowerExp for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::LowerExp::fmt(&self.0, f)
            }
        }
        impl Field for $t {
            fn value(&self) -> Value {
                Value::$value(self.0)
            }
            fn sample() -> Self {
                Self(1.5)
            }
        }
    )*};
}
float_field!(Mm => Length, Rad => Angle);

impl Field for f64 {
    fn value(&self) -> Value {
        Value::Number(*self)
    }
    fn sample() -> Self {
        1.5
    }
}

macro_rules! count_field {
    ($($t:ty),*) => {$(
        impl Field for $t {
            fn value(&self) -> Value {
                Value::Count(u64::try_from(*self).unwrap_or(u64::MAX))
            }
            fn sample() -> Self {
                2
            }
        }
    )*};
}
count_field!(usize, u32, u64);

impl Field for &'static str {
    fn value(&self) -> Value {
        Value::Text((*self).to_owned())
    }
    fn sample() -> Self {
        "x"
    }
}

impl Field for String {
    fn value(&self) -> Value {
        Value::Text(self.clone())
    }
    fn sample() -> Self {
        "x".to_owned()
    }
}

/// Declares an enum of reasons. Each line is
/// `Variant { field: Type, .. } = "stable.code", "English with {field}";`.
/// The enum gets `code`, `args`, `samples` (one of every variant), `Display`
/// and [`Field`], so that a reason can carry another.
#[macro_export]
macro_rules! reasons {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $(
                $(#[$vmeta:meta])*
                $v:ident $({ $($f:ident : $t:ty),+ $(,)? })? = $code:literal, $text:literal;
            )+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        #[allow(missing_docs)]
        pub enum $name {
            $( $(#[$vmeta])* #[doc = $text] $v $({ $($f: $t),+ })?, )+
        }

        impl $name {
            /// The stable code, which is also the key of the user's wording.
            pub fn code(&self) -> &'static str {
                match self {
                    $( Self::$v { .. } => $code, )+
                }
            }

            /// The values, by name.
            pub fn args(&self) -> Vec<(&'static str, $crate::reason::Value)> {
                match self {
                    $( Self::$v $({ $($f),+ })? => vec![
                        $($( (stringify!($f), $crate::reason::Field::value($f)) ),+)?
                    ], )+
                }
            }

            /// One of every variant, with sample values.
            pub fn samples() -> Vec<Self> {
                vec![
                    $( Self::$v $({ $($f: <$t as $crate::reason::Field>::sample()),+ })?, )+
                ]
            }
        }

        impl std::fmt::Display for $name {
            #[allow(unused_variables)]
            fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match self {
                    $( Self::$v $({ $($f),+ })? => write!(out, $text), )+
                }
            }
        }

        impl $crate::reason::Field for $name {
            fn value(&self) -> $crate::reason::Value {
                $crate::reason::Value::Reason(self.code(), self.args())
            }
            fn sample() -> Self {
                Self::samples().swap_remove(0)
            }
        }
    };
}
