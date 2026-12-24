//! The settings registry: typed keys with defaults, validation and JSON.

use mf_diag::msg;
use mf_diag::msg::Msg;
use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::value::{SettingKind, SettingValue};

/// Why a settings operation failed.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum SettingError {
    #[error("{}", self.msg())]
    Unknown(String),
    #[error("{}", self.msg())]
    Duplicate(String),
    #[error("{}", self.msg())]
    Invalid { id: String, reason: Msg },
}

impl SettingError {
    /// The message, with its stable code.
    pub fn msg(&self) -> Msg {
        match self {
            Self::Unknown(id) => msg!("cmd.setting.unknown", id = id),
            Self::Duplicate(id) => msg!("cmd.setting.duplicate", id = id),
            Self::Invalid { id, reason } => {
                msg!("cmd.setting.invalid", id = id, cause = reason.clone())
            }
        }
    }
}

/// Definition of one setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingDef {
    pub id: String,
    pub label: String,
    pub description: String,
    pub category: String,
    pub default: SettingValue,
    pub kind: SettingKind,
}

impl SettingDef {
    fn new(
        id: &str,
        category: &str,
        label: &str,
        default: SettingValue,
        kind: SettingKind,
    ) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            description: String::new(),
            category: category.to_owned(),
            default,
            kind,
        }
    }

    pub fn bool(id: &str, category: &str, label: &str, default: bool) -> Self {
        let value = SettingValue::Bool(default);
        Self::new(id, category, label, value, SettingKind::Bool)
    }

    pub fn int(id: &str, category: &str, label: &str, default: i64, min: i64, max: i64) -> Self {
        let kind = SettingKind::Int {
            min: Some(min),
            max: Some(max),
        };
        Self::new(id, category, label, SettingValue::Int(default), kind)
    }

    pub fn float(id: &str, category: &str, label: &str, default: f64, min: f64, max: f64) -> Self {
        let kind = SettingKind::Float {
            min: Some(min),
            max: Some(max),
        };
        Self::new(id, category, label, SettingValue::Float(default), kind)
    }

    pub fn text(id: &str, category: &str, label: &str, default: &str) -> Self {
        let value = SettingValue::Text(default.to_owned());
        Self::new(id, category, label, value, SettingKind::Text)
    }

    pub fn color(id: &str, category: &str, label: &str, default: [u8; 4]) -> Self {
        let value = SettingValue::Color(default);
        Self::new(id, category, label, value, SettingKind::Color)
    }

    pub fn choice(id: &str, category: &str, label: &str, default: &str, choices: &[&str]) -> Self {
        let kind = SettingKind::Choice {
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        };
        let value = SettingValue::Choice(default.to_owned());
        Self::new(id, category, label, value, kind)
    }

    /// Attach a description.
    pub fn describe(mut self, text: &str) -> Self {
        self.description = text.to_owned();
        self
    }
}

/// Registry of settings and the user's changes to them.
#[derive(Debug, Default, Clone)]
pub struct Settings {
    defs: Vec<SettingDef>,
    index: HashMap<String, usize>,
    values: HashMap<String, SettingValue>,
    /// Stored entries this version does not understand (unknown id or a value
    /// that fails validation). Written back unchanged so nothing is lost.
    preserved: Map<String, Value>,
    revision: u64,
}

impl Settings {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a definition. The default must satisfy the definition's own rules.
    pub fn define(&mut self, def: SettingDef) -> Result<(), SettingError> {
        if self.index.contains_key(&def.id) {
            return Err(SettingError::Duplicate(def.id));
        }
        def.kind
            .check(&def.default)
            .map_err(|reason| SettingError::Invalid {
                id: def.id.clone(),
                reason,
            })?;
        if let Some(stored) = self.preserved.remove(&def.id) {
            self.apply_stored(&def, stored);
        }
        self.index.insert(def.id.clone(), self.defs.len());
        self.defs.push(def);
        Ok(())
    }

    /// Definitions in the order they were added.
    pub fn defs(&self) -> &[SettingDef] {
        &self.defs
    }

    pub fn def(&self, id: &str) -> Option<&SettingDef> {
        self.index.get(id).and_then(|&i| self.defs.get(i))
    }

    /// Current value: the user's if set, otherwise the default.
    pub fn get(&self, id: &str) -> Option<&SettingValue> {
        self.values
            .get(id)
            .or_else(|| self.def(id).map(|d| &d.default))
    }

    pub fn get_bool(&self, id: &str) -> Option<bool> {
        match self.get(id)? {
            SettingValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn get_int(&self, id: &str) -> Option<i64> {
        match self.get(id)? {
            SettingValue::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn get_float(&self, id: &str) -> Option<f64> {
        match self.get(id)? {
            SettingValue::Float(v) => Some(*v),
            _ => None,
        }
    }

    /// Text or choice value.
    pub fn get_str(&self, id: &str) -> Option<&str> {
        match self.get(id)? {
            SettingValue::Text(v) | SettingValue::Choice(v) => Some(v),
            _ => None,
        }
    }

    pub fn get_color(&self, id: &str) -> Option<[u8; 4]> {
        match self.get(id)? {
            SettingValue::Color(v) => Some(*v),
            _ => None,
        }
    }

    /// Change a setting after validating the value.
    pub fn set(&mut self, id: &str, value: SettingValue) -> Result<(), SettingError> {
        let def = self
            .def(id)
            .ok_or_else(|| SettingError::Unknown(id.to_owned()))?;
        def.kind
            .check(&value)
            .map_err(|reason| SettingError::Invalid {
                id: id.to_owned(),
                reason,
            })?;
        if self.get(id) != Some(&value) {
            self.revision += 1;
        }
        self.preserved.remove(id);
        if def_default(&self.defs, &self.index, id) == Some(&value) {
            self.values.remove(id);
        } else {
            self.values.insert(id.to_owned(), value);
        }
        Ok(())
    }

    /// Restore one setting to its default.
    pub fn reset(&mut self, id: &str) -> Result<(), SettingError> {
        if !self.index.contains_key(id) {
            return Err(SettingError::Unknown(id.to_owned()));
        }
        let changed = self.values.remove(id).is_some();
        if self.preserved.remove(id).is_some() || changed {
            self.revision += 1;
        }
        Ok(())
    }

    /// Restore every known setting to its default. Unknown entries stay.
    pub fn reset_all(&mut self) {
        for def in &self.defs {
            self.preserved.remove(&def.id);
        }
        self.values.clear();
        self.revision += 1;
    }

    /// True when the user's value differs from the default.
    pub fn is_modified(&self, id: &str) -> bool {
        self.values.contains_key(id)
    }

    /// Increases every time a value changes.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Changed values plus preserved entries, keyed by id.
    pub fn to_json(&self) -> Map<String, Value> {
        let mut out = self.preserved.clone();
        for (id, value) in &self.values {
            out.insert(id.clone(), value.to_json());
        }
        out
    }

    /// Replace the user's values with stored ones. Missing keys take defaults;
    /// returns a message for every entry that was rejected.
    pub fn load_json(&mut self, stored: &Map<String, Value>) -> Vec<String> {
        self.values.clear();
        self.preserved.clear();
        let mut warnings = Vec::new();
        for (id, json) in stored {
            match self.def(id).cloned() {
                Some(def) => warnings.extend(self.apply_stored(&def, json.clone())),
                None => {
                    self.preserved.insert(id.clone(), json.clone());
                }
            }
        }
        self.revision += 1;
        warnings
    }

    fn apply_stored(&mut self, def: &SettingDef, json: Value) -> Option<String> {
        let checked = match def.kind.parse(&json) {
            Some(value) => def.kind.check(&value).map(|()| value),
            None => Err(msg!("cmd.setting.type", kind = def.kind.type_name())),
        };
        match checked {
            Ok(value) => {
                if value != def.default {
                    self.values.insert(def.id.clone(), value);
                }
                None
            }
            Err(reason) => {
                self.preserved.insert(def.id.clone(), json);
                Some(msg!("cmd.setting.default_used", id = &def.id, cause = reason).to_string())
            }
        }
    }
}

fn def_default<'a>(
    defs: &'a [SettingDef],
    index: &HashMap<String, usize>,
    id: &str,
) -> Option<&'a SettingValue> {
    index.get(id).and_then(|&i| defs.get(i)).map(|d| &d.default)
}
