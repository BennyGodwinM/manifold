//! Tokens to expression tree, with bounded recursion and tree height.

use crate::ast::{BinaryOp, Constant, Expr, Function};
use crate::error::{ParseError, position};
use crate::lexer::{self, Token, TokenKind};
use crate::options::Options;
use crate::units::Unit;
use mf_diag::msg;
use mf_diag::msg::Msg;

/// Parses a formula.
pub fn parse(text: &str, options: &Options) -> Result<Expr, ParseError> {
    if text.len() > options.max_len {
        let message = msg!("expr.parse.too_long", limit = options.max_len);
        return Err(ParseError::at(text, 0, message));
    }
    let tokens = lexer::tokens(text)?;
    let mut parser = Parser {
        text,
        tokens,
        next: 0,
        nesting: 0,
        options,
    };
    let (expr, _) = parser.binary(1)?;
    match parser.peek().kind {
        TokenKind::End => Ok(expr),
        TokenKind::Symbol(")") => Err(parser.error(msg!("expr.parse.unmatched"))),
        TokenKind::Symbol(",") => Err(parser.error(msg!("expr.parse.comma"))),
        _ => Err(parser.error(msg!("expr.parse.expected_operator"))),
    }
}

/// An expression with the height of its tree.
type Node = (Expr, usize);

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    next: usize,
    nesting: usize,
    options: &'a Options,
}

impl Parser<'_> {
    fn peek(&self) -> &Token {
        // The list always ends with `End`, which is never consumed past.
        const END: &Token = &Token {
            kind: TokenKind::End,
            start: 0,
            end: 0,
        };
        self.tokens.get(self.next).unwrap_or(END)
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if token.kind != TokenKind::End {
            self.next += 1;
        }
        token
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let found = matches!(self.peek().kind, TokenKind::Symbol(s) if s == symbol);
        if found {
            self.next += 1;
        }
        found
    }

    fn error(&self, message: Msg) -> ParseError {
        ParseError::at(self.text, self.peek().start, message)
    }

    fn too_deep(&self) -> ParseError {
        let limit = self.options.depth();
        self.error(msg!("expr.parse.too_deep", limit = limit))
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.nesting += 1;
        if self.nesting > self.options.depth() * 2 + 1 {
            return Err(self.too_deep());
        }
        Ok(())
    }

    fn node(&self, expr: Expr, below: usize) -> Result<Node, ParseError> {
        if below >= self.options.depth() {
            return Err(self.too_deep());
        }
        Ok((expr, below + 1))
    }

    fn operator(&self) -> Option<BinaryOp> {
        let spelled = match &self.peek().kind {
            TokenKind::Symbol(s) => s,
            TokenKind::Name {
                text,
                quoted: false,
            } => text.as_str(),
            _ => return None,
        };
        BinaryOp::ALL
            .into_iter()
            .find(|op| op.symbol() == spelled && *op != BinaryOp::Pow)
    }

    fn keyword(&self, word: &str) -> bool {
        matches!(&self.peek().kind, TokenKind::Name { text, quoted: false } if text == word)
    }

    fn binary(&mut self, min: u8) -> Result<Node, ParseError> {
        // Every recursive descent passes here or through a prefix operator, so
        // this bounds the stack before any tree is built.
        self.enter()?;
        let node = self.operators(min)?;
        self.nesting -= 1;
        Ok(node)
    }

    fn operators(&mut self, min: u8) -> Result<Node, ParseError> {
        let mut left = if self.keyword("not") {
            if min > 3 {
                return Err(self.error(msg!("expr.parse.wrap_not")));
            }
            self.advance();
            let (inner, height) = self.binary(3)?;
            self.node(Expr::Not(Box::new(inner)), height)?
        } else {
            self.unary()?
        };
        let mut compared = false;
        while let Some(op) = self.operator() {
            let precedence = op.precedence();
            if precedence < min {
                break;
            }
            if precedence == 4 {
                if compared {
                    return Err(self.error(msg!("expr.parse.chained")));
                }
                compared = true;
            }
            self.advance();
            let (right, height) = self.binary(precedence + 1)?;
            // A chain grows sideways: its own left part adds no level.
            let extends = op.chains()
                && matches!(&left.0, Expr::Chain(_, rest)
                    if rest.first().is_some_and(|(o, _)| o.precedence() == precedence));
            let below = if extends {
                height.max(left.1.saturating_sub(1))
            } else {
                left.1.max(height)
            };
            let expr = Expr::binary(op, left.0, right);
            left = self.node(expr, below)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Node, ParseError> {
        if self.eat("-") {
            self.enter()?;
            let (inner, height) = self.unary()?;
            self.nesting -= 1;
            return self.node(Expr::Neg(Box::new(inner)), height);
        }
        let base = self.primary()?;
        if !self.eat("^") {
            return Ok(base);
        }
        self.enter()?;
        let (exponent, height) = self.unary()?;
        self.nesting -= 1;
        let below = base.1.max(height);
        let expr = Expr::Binary(BinaryOp::Pow, Box::new(base.0), Box::new(exponent));
        self.node(expr, below)
    }

    fn primary(&mut self) -> Result<Node, ParseError> {
        let at = self.peek().start;
        match self.peek().kind.clone() {
            TokenKind::Number(value) => {
                let number = self.advance();
                let expr = self.suffix(value, &number)?;
                Ok((expr, 1))
            }
            TokenKind::Text(text) => {
                self.advance();
                Ok((Expr::Text(text), 1))
            }
            TokenKind::Name { text, quoted } => {
                self.advance();
                self.named(text, quoted, at)
            }
            TokenKind::Symbol("(") => {
                self.advance();
                let inner = self.binary(1)?;
                self.close(at, false)?;
                Ok(inner)
            }
            TokenKind::End => Err(self.error(msg!("expr.parse.ends_early"))),
            TokenKind::Symbol("+") => Err(self.error(msg!("expr.parse.plus"))),
            TokenKind::Symbol(s) => Err(self.error(msg!("expr.parse.value_before", token = s))),
        }
    }

    fn close(&mut self, open: usize, list: bool) -> Result<(), ParseError> {
        if self.eat(")") {
            return Ok(());
        }
        let (line, column) = position(self.text, open);
        let key = match (list, line) {
            (false, 1) => "expr.parse.close",
            (false, _) => "expr.parse.close_line",
            (true, 1) => "expr.parse.close_list",
            (true, _) => "expr.parse.close_list_line",
        };
        Err(self.error(msg!(key, line = line, column = column)))
    }

    fn named(&mut self, name: String, quoted: bool, at: usize) -> Result<Node, ParseError> {
        if !quoted {
            match name.as_str() {
                "true" => return Ok((Expr::Bool(true), 1)),
                "false" => return Ok((Expr::Bool(false), 1)),
                "pi" => return Ok((Expr::Constant(Constant::Pi), 1)),
                "e" => return Ok((Expr::Constant(Constant::E), 1)),
                "and" | "or" | "not" => {
                    let message = msg!("expr.parse.value_before", token = &name);
                    return Err(ParseError::at(self.text, at, message));
                }
                _ => {}
            }
            let open = self.peek().start;
            if self.eat("(") {
                let function = Function::from_name(&name).ok_or_else(|| {
                    ParseError::at(
                        self.text,
                        at,
                        msg!("expr.parse.unknown_function", name = &name),
                    )
                })?;
                return self.call(function, at, open);
            }
            if name == "if" {
                return Err(self.error(msg!("expr.parse.if_paren")));
            }
        }
        Ok((Expr::Name(name), 1))
    }

    fn call(&mut self, function: Function, at: usize, open: usize) -> Result<Node, ParseError> {
        let mut args = Vec::new();
        let mut height = 0;
        if !self.eat(")") {
            loop {
                let (arg, h) = self.binary(1)?;
                height = height.max(h);
                args.push(arg);
                if !self.eat(",") {
                    break;
                }
            }
            self.close(open, true)?;
        }
        let (least, most) = function.arity();
        if args.len() < least || args.len() > most {
            let key = match (least, most) {
                (1, 1) => "expr.parse.args_one",
                (a, b) if a == b => "expr.parse.args",
                (_, usize::MAX) => "expr.parse.args_least",
                _ => "expr.parse.args_either",
            };
            let message = msg!(
                key,
                function = function.name(),
                count = least,
                other = most,
                given = args.len()
            );
            return Err(ParseError::at(self.text, at, message));
        }
        self.node(Expr::Call(function, args), height)
    }

    /// Reads the unit following a number, if there is one.
    fn suffix(&mut self, value: f64, number: &Token) -> Result<Expr, ParseError> {
        let start = self.peek().start;
        let Some(first) = self.unit_factor(self.next)? else {
            if let TokenKind::Name {
                text,
                quoted: false,
            } = &self.peek().kind
                && !matches!(text.as_str(), "and" | "or")
            {
                let message = msg!("expr.parse.not_a_unit", name = text);
                return Err(self.error(message));
            }
            return Ok(Expr::Number(value));
        };
        let mut parts = vec![(first.0, first.1)];
        self.next = first.2;
        // Compound units continue only while nothing is separated by spaces.
        while let Some([joint, after]) = self.tokens.get(self.next..self.next + 2) {
            let divide = match joint.kind {
                TokenKind::Symbol("*") => false,
                TokenKind::Symbol("/") => true,
                _ => break,
            };
            let previous_end = self.tokens.get(self.next - 1).map(|t| t.end);
            if previous_end != Some(joint.start) || joint.end != after.start {
                break;
            }
            let Some((symbol, power, next)) = self.unit_factor(self.next + 1)? else {
                break;
            };
            parts.push((symbol, if divide { -power } else { power }));
            self.next = next;
        }
        let bad = |key: &'static str| ParseError::at(self.text, start, Msg::new(key));
        let unit = Unit::resolve(parts, &self.options.units)
            .ok_or_else(|| bad("expr.parse.unit_range"))?;
        if !(value * unit.factor).is_finite() {
            let message = msg!("expr.parse.quantity_large");
            return Err(ParseError::at(self.text, number.start, message));
        }
        Ok(Expr::Quantity(value, Box::new(unit)))
    }

    /// The unit at token `index`: symbol, power and the index after it.
    fn unit_factor(&self, index: usize) -> Result<Option<(String, i8, usize)>, ParseError> {
        let Some(token) = self.tokens.get(index) else {
            return Ok(None);
        };
        let TokenKind::Name {
            text,
            quoted: false,
        } = &token.kind
        else {
            return Ok(None);
        };
        let called = matches!(
            self.tokens.get(index + 1),
            Some(t) if t.kind == TokenKind::Symbol("(")
        );
        let symbol = text.trim_end_matches(|c: char| c.is_ascii_digit());
        if called || self.options.units.get(symbol).is_none() {
            return Ok(None);
        }
        let digits = text.get(symbol.len()..).unwrap_or_default();
        let range = || {
            let message = msg!("expr.parse.unit_power");
            ParseError::at(self.text, token.start, message)
        };
        let checked = |power: f64| {
            if power == 0.0 || power > 9.0 {
                Err(range())
            } else {
                Ok(power as i8)
            }
        };
        // `m1` is left as a parameter name.
        if digits == "1" {
            return Ok(None);
        }
        if !digits.is_empty() {
            let power = checked(digits.parse().map_err(|_| range())?)?;
            return Ok(Some((symbol.to_owned(), power, index + 1)));
        }
        // `^2` or `^-1` written against the symbol.
        let mut at = index + 1;
        let mut end = token.end;
        let mut adjacent = |at: &mut usize, wanted: &dyn Fn(&TokenKind) -> bool| {
            let found = self
                .tokens
                .get(*at)
                .filter(|t| t.start == end && wanted(&t.kind));
            if let Some(t) = found {
                end = t.end;
                *at += 1;
            }
            found
        };
        if adjacent(&mut at, &|k| *k == TokenKind::Symbol("^")).is_some() {
            let negative = adjacent(&mut at, &|k| *k == TokenKind::Symbol("-")).is_some();
            let whole = |k: &TokenKind| matches!(k, TokenKind::Number(n) if n.fract() == 0.0);
            if let Some(TokenKind::Number(n)) = adjacent(&mut at, &whole).map(|t| &t.kind) {
                let power = checked(*n)?;
                let power = if negative { -power } else { power };
                return Ok(Some((symbol.to_owned(), power, at)));
            }
        }
        Ok(Some((symbol.to_owned(), 1, index + 1)))
    }
}
