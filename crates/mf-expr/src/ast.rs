//! The expression tree.

use crate::units::Unit;

/// Named constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constant {
    /// Circle constant.
    Pi,
    /// Base of the natural logarithm.
    E,
}

impl Constant {
    /// Value of the constant.
    pub fn value(self) -> f64 {
        match self {
            Self::Pi => std::f64::consts::PI,
            Self::E => std::f64::consts::E,
        }
    }

    /// Name in the language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pi => "pi",
            Self::E => "e",
        }
    }
}

/// Two-operand operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    /// `or`
    Or,
    /// `and`
    And,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `^`
    Pow,
}

impl BinaryOp {
    /// Every operator.
    pub const ALL: [BinaryOp; 13] = [
        Self::Or,
        Self::And,
        Self::Lt,
        Self::Le,
        Self::Gt,
        Self::Ge,
        Self::Eq,
        Self::Ne,
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Div,
        Self::Pow,
    ];

    /// Spelling in the language.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Or => "or",
            Self::And => "and",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Pow => "^",
        }
    }

    /// True for the left-associative operators, which form [`Expr::Chain`].
    pub(crate) fn chains(self) -> bool {
        matches!(
            self,
            Self::Or | Self::And | Self::Add | Self::Sub | Self::Mul | Self::Div
        )
    }

    /// Binding strength; `not` is 3 and unary minus 7.
    pub(crate) fn precedence(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Lt | Self::Le | Self::Gt | Self::Ge | Self::Eq | Self::Ne => 4,
            Self::Add | Self::Sub => 5,
            Self::Mul | Self::Div => 6,
            Self::Pow => 8,
        }
    }
}

macro_rules! functions {
    ($($variant:ident $name:literal $min:literal $max:expr),+ $(,)?) => {
        /// Built-in functions.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Function {
            $(#[doc = $name] $variant,)+
        }

        impl Function {
            /// Every function.
            pub const ALL: &'static [Function] = &[$(Self::$variant),+];

            /// Name in the language.
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)+ }
            }

            /// Smallest and largest argument count.
            pub fn arity(self) -> (usize, usize) {
                match self { $(Self::$variant => ($min, $max),)+ }
            }
        }
    };
}

functions! {
    If "if" 3 3, Sqrt "sqrt" 1 1, Abs "abs" 1 1, Min "min" 2 usize::MAX, Max "max" 2 usize::MAX,
    Sin "sin" 1 1, Cos "cos" 1 1, Tan "tan" 1 1, Asin "asin" 1 1, Acos "acos" 1 1,
    Atan "atan" 1 1, Atan2 "atan2" 2 2, Exp "exp" 1 1, Ln "ln" 1 1, Log10 "log10" 1 1,
    Floor "floor" 1 2, Ceil "ceil" 1 2, Round "round" 1 2, Mod "mod" 2 2, Hypot "hypot" 2 2,
}

impl Function {
    /// The function called `name`.
    pub fn from_name(name: &str) -> Option<Function> {
        Self::ALL.iter().copied().find(|f| f.name() == name)
    }
}

/// A parsed formula.
///
/// Number literals are finite and not negative (a minus sign is [`Expr::Neg`]);
/// trees built by hand must keep to that for printing to round-trip.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A plain number.
    Number(f64),
    /// A number with a unit, as written.
    Quantity(f64, Box<Unit>),
    /// `true` or `false`.
    Bool(bool),
    /// A quoted string.
    Text(String),
    /// `pi` or `e`.
    Constant(Constant),
    /// A parameter reference.
    Name(String),
    /// Unary minus.
    Neg(Box<Expr>),
    /// Logical negation.
    Not(Box<Expr>),
    /// A comparison or `^`.
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// A left-associative run of one precedence (`a - b + c`, `x and y and z`),
    /// kept flat so that its length adds nothing to the depth of the tree. Build
    /// with [`Expr::binary`], which keeps the form the parser produces.
    Chain(Box<Expr>, Vec<(BinaryOp, Expr)>),
    /// A function call.
    Call(Function, Vec<Expr>),
}

impl Expr {
    /// `a op b` in canonical form.
    pub fn binary(op: BinaryOp, a: Expr, b: Expr) -> Expr {
        if !op.chains() {
            return Self::Binary(op, Box::new(a), Box::new(b));
        }
        match a {
            Self::Chain(first, mut rest)
                if rest
                    .first()
                    .is_some_and(|(o, _)| o.precedence() == op.precedence()) =>
            {
                rest.push((op, b));
                Self::Chain(first, rest)
            }
            a => Self::Chain(Box::new(a), vec![(op, b)]),
        }
    }

    fn children(&self) -> Vec<&Expr> {
        match self {
            Self::Neg(a) | Self::Not(a) => vec![a],
            Self::Binary(_, a, b) => vec![a, b],
            Self::Chain(a, rest) => std::iter::once(&**a)
                .chain(rest.iter().map(|(_, e)| e))
                .collect(),
            Self::Call(_, args) => args.iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Parameter names used, in first-use order, without repeats.
    pub fn references(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        let mut stack = vec![self];
        while let Some(expr) = stack.pop() {
            if let Self::Name(name) = expr
                && seen.insert(name.as_str())
            {
                out.push(name.clone());
            }
            stack.extend(expr.children().into_iter().rev());
        }
        out
    }

    /// Names that would clash with a compound unit used in the expression.
    pub(crate) fn unit_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![self];
        while let Some(expr) = stack.pop() {
            if let Self::Quantity(_, unit) = expr {
                out.extend(unit.shadow_names().map(|(_, name)| name));
            }
            stack.extend(expr.children());
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Replaces every reference to `old` with `new`.
    pub fn rename(&mut self, old: &str, new: &str) {
        let mut stack = vec![self];
        while let Some(expr) = stack.pop() {
            match expr {
                Self::Name(name) if name == old => new.clone_into(name),
                Self::Neg(a) | Self::Not(a) => stack.push(a),
                Self::Binary(_, a, b) => stack.extend([&mut **a, &mut **b]),
                Self::Chain(a, rest) => {
                    stack.push(a);
                    stack.extend(rest.iter_mut().map(|(_, e)| e));
                }
                Self::Call(_, args) => stack.extend(args.iter_mut()),
                _ => {}
            }
        }
    }
}
