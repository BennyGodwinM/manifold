//! Shortcut strings and the user-editable command <-> shortcut map.

use mf_diag::msg;
use mf_diag::msg::Msg;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde_json::{Map, Value};

/// A shortcut string could not be parsed.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum KeyError {
    #[error("{}", self.msg())]
    Empty,
    #[error("{}", self.msg())]
    NoKey(String),
    #[error("{}", self.msg())]
    TwoKeys(String),
}

impl KeyError {
    /// The message, with its stable code.
    pub fn msg(&self) -> Msg {
        match self {
            Self::Empty => msg!("cmd.shortcut.empty"),
            Self::NoKey(text) => msg!("cmd.shortcut.no_key", shortcut = text),
            Self::TwoKeys(text) => msg!("cmd.shortcut.two_keys", shortcut = text),
        }
    }
}

/// A key with modifiers, e.g. `Ctrl+Shift+S`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Key name, normalised (`S`, `F3`, `Delete`, `,`).
    pub key: String,
}

impl Shortcut {
    /// Number of modifiers held.
    pub fn modifier_count(&self) -> usize {
        usize::from(self.ctrl) + usize::from(self.alt) + usize::from(self.shift)
    }
}

impl FromStr for Shortcut {
    type Err = KeyError;

    fn from_str(text: &str) -> Result<Self, KeyError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(KeyError::Empty);
        }
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let mut key: Option<String> = None;
        // A trailing "++" means the key itself is "+".
        let (body, plus) = match trimmed.strip_suffix("++") {
            Some(rest) => (rest, true),
            None if trimmed == "+" => ("", true),
            None => (trimmed, false),
        };
        let parts = body.split('+').filter(|p| !(plus && p.is_empty()));
        for part in parts.map(str::trim).chain(plus.then_some("Plus")) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "command" => ctrl = true,
                "alt" | "option" => alt = true,
                "shift" => shift = true,
                "" => return Err(KeyError::NoKey(text.to_owned())),
                _ => {
                    if key.replace(normalise_key(part)).is_some() {
                        return Err(KeyError::TwoKeys(text.to_owned()));
                    }
                }
            }
        }
        let key = key.ok_or_else(|| KeyError::NoKey(text.to_owned()))?;
        Ok(Self {
            ctrl,
            alt,
            shift,
            key,
        })
    }
}

fn normalise_key(part: &str) -> String {
    let mut chars = part.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        f.write_str(&self.key)
    }
}

/// Default shortcuts plus the user's overrides. `None` override = unbound.
#[derive(Debug, Default, Clone)]
pub struct KeyBindings {
    defaults: BTreeMap<String, Shortcut>,
    overrides: BTreeMap<String, Option<Shortcut>>,
    /// Stored entries that could not be parsed; written back unchanged.
    preserved: Map<String, Value>,
    revision: u64,
}

impl KeyBindings {
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare the factory shortcut of a command.
    pub fn set_default(&mut self, command: &str, shortcut: &str) -> Result<(), KeyError> {
        let parsed = shortcut.parse()?;
        self.defaults.insert(command.to_owned(), parsed);
        Ok(())
    }

    /// Effective shortcut of a command.
    pub fn shortcut(&self, command: &str) -> Option<&Shortcut> {
        match self.overrides.get(command) {
            Some(user) => user.as_ref(),
            None => self.defaults.get(command),
        }
    }

    /// First command (by id) bound to a shortcut.
    pub fn command(&self, shortcut: &str) -> Option<&str> {
        let wanted: Shortcut = shortcut.parse().ok()?;
        self.iter()
            .find(|(_, s)| **s == wanted)
            .map(|(command, _)| command)
    }

    /// All effective bindings, ordered by command id.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Shortcut)> {
        let mut ids: Vec<&String> = self.defaults.keys().chain(self.overrides.keys()).collect();
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| Some((id.as_str(), self.shortcut(id)?)))
    }

    /// Bind a command. Returns the other commands that already use the shortcut.
    pub fn bind(&mut self, command: &str, shortcut: &str) -> Result<Vec<String>, KeyError> {
        let parsed: Shortcut = shortcut.parse()?;
        let others = self
            .iter()
            .filter(|(id, s)| *id != command && **s == parsed)
            .map(|(id, _)| id.to_owned())
            .collect();
        self.preserved.remove(command);
        if self.defaults.get(command) == Some(&parsed) {
            self.overrides.remove(command);
        } else {
            self.overrides.insert(command.to_owned(), Some(parsed));
        }
        self.revision += 1;
        Ok(others)
    }

    /// Remove a command's shortcut.
    pub fn unbind(&mut self, command: &str) {
        self.preserved.remove(command);
        self.overrides.insert(command.to_owned(), None);
        self.revision += 1;
    }

    /// Return a command to its factory shortcut.
    pub fn reset(&mut self, command: &str) {
        self.preserved.remove(command);
        self.overrides.remove(command);
        self.revision += 1;
    }

    pub fn reset_all(&mut self) {
        self.preserved.clear();
        self.overrides.clear();
        self.revision += 1;
    }

    /// Shortcuts claimed by more than one command.
    pub fn conflicts(&self) -> Vec<(Shortcut, Vec<String>)> {
        let mut by_key: BTreeMap<&Shortcut, Vec<String>> = BTreeMap::new();
        for (id, shortcut) in self.iter() {
            by_key.entry(shortcut).or_default().push(id.to_owned());
        }
        by_key
            .into_iter()
            .filter(|(_, ids)| ids.len() > 1)
            .map(|(s, ids)| (s.clone(), ids))
            .collect()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The user's overrides; `null` marks an unbound command.
    pub fn to_json(&self) -> Map<String, Value> {
        let mut out = self.preserved.clone();
        for (id, shortcut) in &self.overrides {
            let value = match shortcut {
                Some(s) => Value::from(s.to_string()),
                None => Value::Null,
            };
            out.insert(id.clone(), value);
        }
        out
    }

    /// Replace the overrides with stored ones; returns rejected entries.
    pub fn load_json(&mut self, stored: &Map<String, Value>) -> Vec<String> {
        self.overrides.clear();
        self.preserved.clear();
        let mut warnings = Vec::new();
        for (id, json) in stored {
            let parsed = match json {
                Value::Null => Some(None),
                Value::String(text) => text.parse().ok().map(Some),
                _ => None,
            };
            match parsed {
                Some(shortcut) => {
                    self.overrides.insert(id.clone(), shortcut);
                }
                None => {
                    warnings.push(msg!("cmd.shortcut.ignored", id = id).to_string());
                    self.preserved.insert(id.clone(), json.clone());
                }
            }
        }
        self.revision += 1;
        warnings
    }
}
