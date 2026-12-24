//! Typed setting values, their constraints and JSON form.

use mf_diag::msg;
use mf_diag::msg::Msg;
use serde_json::Value;

/// A setting's value.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    /// Unmultiplied RGBA.
    Color([u8; 4]),
    /// One of the strings listed by [`SettingKind::Choice`].
    Choice(String),
}

/// A setting's type together with its constraints.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingKind {
    Bool,
    Int { min: Option<i64>, max: Option<i64> },
    Float { min: Option<f64>, max: Option<f64> },
    Text,
    Color,
    Choice { choices: Vec<String> },
}

impl SettingKind {
    /// Short name of the type, used in error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int { .. } => "integer",
            Self::Float { .. } => "number",
            Self::Text => "text",
            Self::Color => "colour",
            Self::Choice { .. } => "choice",
        }
    }

    /// Check a value against this kind, returning why it is rejected.
    pub fn check(&self, value: &SettingValue) -> Result<(), Msg> {
        match (self, value) {
            (Self::Bool, SettingValue::Bool(_))
            | (Self::Text, SettingValue::Text(_))
            | (Self::Color, SettingValue::Color(_)) => Ok(()),
            (Self::Int { min, max }, SettingValue::Int(v)) => {
                if min.is_some_and(|m| *v < m) || max.is_some_and(|m| *v > m) {
                    Err(msg!("cmd.setting.range", value = *v))
                } else {
                    Ok(())
                }
            }
            (Self::Float { min, max }, SettingValue::Float(v)) => {
                if !v.is_finite() {
                    Err(msg!("cmd.setting.finite"))
                } else if min.is_some_and(|m| *v < m) || max.is_some_and(|m| *v > m) {
                    Err(msg!("cmd.setting.range", value = *v))
                } else {
                    Ok(())
                }
            }
            (Self::Choice { choices }, SettingValue::Choice(v)) => {
                if choices.iter().any(|c| c == v) {
                    Ok(())
                } else {
                    Err(msg!(
                        "cmd.setting.choice",
                        value = v,
                        choices = choices.join(", ")
                    ))
                }
            }
            _ => Err(msg!("cmd.setting.type", kind = self.type_name())),
        }
    }

    /// Read a JSON value as this kind (constraints are not checked here).
    pub fn parse(&self, json: &Value) -> Option<SettingValue> {
        match self {
            Self::Bool => json.as_bool().map(SettingValue::Bool),
            Self::Int { .. } => json.as_i64().map(SettingValue::Int),
            Self::Float { .. } => json.as_f64().map(SettingValue::Float),
            Self::Text => json.as_str().map(|s| SettingValue::Text(s.to_owned())),
            Self::Color => json.as_str().and_then(parse_color).map(SettingValue::Color),
            Self::Choice { .. } => json.as_str().map(|s| SettingValue::Choice(s.to_owned())),
        }
    }
}

impl SettingValue {
    /// JSON form; colours are written as `#rrggbbaa`.
    pub fn to_json(&self) -> Value {
        match self {
            Self::Bool(v) => Value::from(*v),
            Self::Int(v) => Value::from(*v),
            Self::Float(v) => Value::from(*v),
            Self::Text(v) | Self::Choice(v) => Value::from(v.clone()),
            Self::Color(c) => Value::from(format_color(*c)),
        }
    }
}

/// Format a colour as `#rrggbbaa`.
pub fn format_color([r, g, b, a]: [u8; 4]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// Parse `#rrggbb` or `#rrggbbaa` (the `#` is optional).
pub fn parse_color(text: &str) -> Option<[u8; 4]> {
    let hex = text.trim().trim_start_matches('#');
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let alpha = if hex.len() == 8 { byte(6)? } else { u8::MAX };
    Some([byte(0)?, byte(2)?, byte(4)?, alpha])
}
