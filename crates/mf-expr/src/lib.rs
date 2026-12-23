//! Formula language of the Manifold CAD system: parsing, units and evaluation
//! of the expressions that drive parameters.
//!
//! ```text
//! expr    := or
//! or      := and ("or" and)*
//! and     := not ("and" not)*
//! not     := "not" not | compare
//! compare := sum (("<" | "<=" | ">" | ">=" | "==" | "!=") sum)?
//! sum     := product (("+" | "-") product)*
//! product := unary (("*" | "/") unary)*
//! unary   := "-" unary | power
//! power   := primary ("^" unary)?
//! primary := number [unit] | string | "true" | "false" | "pi" | "e" | name
//!          | function "(" expr ("," expr)* ")" | "(" expr ")"
//! name    := segment ("\" segment)*
//! segment := identifier (may contain ".") | "`" any text "`"
//! unit    := factor (("*" | "/") factor)*          (no spaces inside)
//! factor  := symbol ["^" ["-"] digit | digit]
//! ```
//!
//! A unit may be separated from its number by spaces (`2.5 in`), but a compound
//! unit is written without spaces: `5kg/m3` is a density, `5kg / m3` divides
//! five kilograms by the parameter `m3`. `5mm^2` is an area; `(5mm)^2` squares a
//! length.
//!
//! A number takes the unit written after it: `5mm/h` is a speed. Only the first
//! symbol is always a unit. If a later symbol of a compound unit is also a
//! parameter (`h`, or `m3` for `m^3`), evaluation reports an ambiguity: write
//! `5mm / h` to divide, or rename the parameter.
//!
//! `if` runs only the branch it takes, and `and` / `or` stop as soon as the
//! answer is known, so guards such as `if(x == 0, 0mm, L / x)` work. The code not
//! run is still checked for what is wrong whatever the values: unknown names,
//! ambiguous units, and dimensions or types that do not fit (where a failed
//! parameter leaves them unknown, they are not checked).
//!
//! Internal units are millimetres, radians, kilograms and seconds. Angle is a
//! dimension of its own, so arc length is written `Radius * (Sweep / 1rad)`.

mod ast;
mod data;
mod dimension;
mod error;
mod eval;
mod functions;
mod graph;
mod infer;
mod lexer;
mod options;
mod parser;
mod print;
mod set;
mod units;
mod value;

pub use ast::{BinaryOp, Constant, Expr, Function};
pub use data::{ParameterData, SetData, SourceData};
pub use dimension::Dimension;
pub use error::{EvalError, ParseError, SetError};
pub use eval::{evaluate, evaluate_with};
pub use graph::{components, cycle_path};
pub use options::{DEPTH_CEILING, Options};
pub use parser::parse;
pub use set::{Cycle, ParameterSet, Source};
pub use units::{Unit, UnitDef, UnitTable};
pub use value::{DisplayUnits, Kind, ParamType, Value};
