//! Text to tokens.

use crate::error::ParseError;
use mf_diag::msg;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TokenKind {
    Number(f64),
    /// A parameter, function, unit or keyword. `quoted` names are only parameters.
    Name {
        text: String,
        quoted: bool,
    },
    Text(String),
    Symbol(&'static str),
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

const SYMBOLS: [&str; 13] = [
    "<=", ">=", "==", "!=", "<", ">", "+", "-", "*", "/", "^", "(", ")",
];

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub(crate) fn tokens(text: &str) -> Result<Vec<Token>, ParseError> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = char_at(text, at) {
        if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        }
        let start = at;
        let kind = if c.is_ascii_digit() || c == '.' {
            number(text, &mut at)?
        } else if is_name_start(c) || c == '`' {
            name(text, &mut at)?
        } else if c == '"' {
            string(text, &mut at)?
        } else {
            symbol(text, &mut at, c)?
        };
        out.push(Token {
            kind,
            start,
            end: at,
        });
    }
    out.push(Token {
        kind: TokenKind::End,
        start: text.len(),
        end: text.len(),
    });
    Ok(out)
}

fn char_at(text: &str, at: usize) -> Option<char> {
    text.get(at..).and_then(|rest| rest.chars().next())
}

fn skip_digits(text: &str, at: &mut usize) -> usize {
    let start = *at;
    while char_at(text, *at).is_some_and(|c| c.is_ascii_digit()) {
        *at += 1;
    }
    *at - start
}

fn number(text: &str, at: &mut usize) -> Result<TokenKind, ParseError> {
    let start = *at;
    skip_digits(text, at);
    if char_at(text, *at) == Some('.') {
        *at += 1;
        if skip_digits(text, at) == 0 {
            let message = msg!("expr.parse.decimal_digit");
            return Err(ParseError::at(text, *at, message));
        }
    }
    if matches!(char_at(text, *at), Some('e' | 'E')) {
        let mut ahead = *at + 1;
        if matches!(char_at(text, ahead), Some('+' | '-')) {
            ahead += 1;
        }
        // Otherwise the 'e' starts a unit or a name.
        if skip_digits(text, &mut ahead) > 0 {
            *at = ahead;
        }
    }
    if char_at(text, *at) == Some('.') {
        let message = msg!("expr.parse.two_points");
        return Err(ParseError::at(text, *at, message));
    }
    match text.get(start..*at).and_then(|s| s.parse::<f64>().ok()) {
        Some(value) if value.is_finite() => Ok(TokenKind::Number(value)),
        _ => Err(ParseError::at(text, start, msg!("expr.parse.number_large"))),
    }
}

fn name(text: &str, at: &mut usize) -> Result<TokenKind, ParseError> {
    let mut full = String::new();
    let mut quoted = false;
    loop {
        if char_at(text, *at) == Some('`') {
            quoted = true;
            full.push_str(&quoted_segment(text, at)?);
        } else {
            let start = *at;
            while let Some(c) = char_at(text, *at) {
                let dot = c == '.' && char_at(text, *at + 1).is_some_and(is_name_char);
                if !(is_name_char(c) || dot) {
                    break;
                }
                *at += c.len_utf8();
            }
            full.push_str(text.get(start..*at).unwrap_or_default());
        }
        if char_at(text, *at) != Some('\\') {
            break;
        }
        *at += 1;
        if !char_at(text, *at).is_some_and(|c| is_name_char(c) || c == '`') {
            let message = msg!("expr.parse.name_after_path");
            return Err(ParseError::at(text, *at, message));
        }
        full.push('\\');
    }
    Ok(TokenKind::Name { text: full, quoted })
}

fn quoted_segment(text: &str, at: &mut usize) -> Result<String, ParseError> {
    let open = *at;
    *at += 1;
    let start = *at;
    loop {
        match char_at(text, *at) {
            Some('`') => break,
            Some(c) if c.is_control() => {
                let message = msg!("expr.parse.name_control");
                return Err(ParseError::at(text, *at, message));
            }
            Some(c) => *at += c.len_utf8(),
            None => {
                let message = msg!("expr.parse.name_open");
                return Err(ParseError::at(text, open, message));
            }
        }
    }
    let inner = text.get(start..*at).unwrap_or_default().to_owned();
    *at += 1;
    if inner.is_empty() {
        return Err(ParseError::at(text, open, msg!("expr.parse.name_empty")));
    }
    Ok(inner)
}

fn string(text: &str, at: &mut usize) -> Result<TokenKind, ParseError> {
    let open = *at;
    let unterminated = || ParseError::at(text, open, msg!("expr.parse.text_open"));
    let mut out = String::new();
    *at += 1;
    loop {
        let c = char_at(text, *at).ok_or_else(unterminated)?;
        *at += c.len_utf8();
        match c {
            '"' => return Ok(TokenKind::Text(out)),
            '\\' => {
                let escaped = char_at(text, *at).ok_or_else(unterminated)?;
                out.push(match escaped {
                    '"' | '\\' => escaped,
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    _ => {
                        let message = msg!("expr.parse.escape");
                        return Err(ParseError::at(text, *at - 1, message));
                    }
                });
                *at += escaped.len_utf8();
            }
            _ => out.push(c),
        }
    }
}

fn symbol(text: &str, at: &mut usize, c: char) -> Result<TokenKind, ParseError> {
    let rest = text.get(*at..).unwrap_or_default();
    let found = SYMBOLS
        .into_iter()
        .chain([","])
        .find(|s| rest.starts_with(s));
    if let Some(found) = found {
        *at += found.len();
        return Ok(TokenKind::Symbol(found));
    }
    let message = match c {
        '=' => msg!("expr.parse.use_equals"),
        '&' => msg!("expr.parse.use_and"),
        '|' => msg!("expr.parse.use_or"),
        '!' => msg!("expr.parse.use_not"),
        _ => msg!(
            "expr.parse.character",
            character = c.escape_debug().to_string()
        ),
    };
    Err(ParseError::at(text, *at, message))
}
