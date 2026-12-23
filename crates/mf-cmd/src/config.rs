//! The user's configuration file: settings, key bindings and action bar.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::keys::KeyBindings;
use crate::layout::ActionBarLayout;
use crate::settings::Settings;

/// Name of the configuration file inside the configuration folder.
pub const FILE_NAME: &str = "settings.json";

const SETTINGS: &str = "settings";
const KEYS: &str = "keybindings";
const LAYOUT: &str = "action_bar";

/// Why the configuration could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("configuration is not a valid JSON object: {0}")]
    Format(String),
}

/// Everything the user can customise.
#[derive(Debug, Default, Clone)]
pub struct UserConfig {
    pub settings: Settings,
    pub keys: KeyBindings,
    pub layout: ActionBarLayout,
    factory_layout: ActionBarLayout,
    /// Top-level entries written by other versions; kept as they are.
    extra: Map<String, Value>,
}

impl UserConfig {
    pub fn new(settings: Settings, keys: KeyBindings, layout: ActionBarLayout) -> Self {
        Self {
            settings,
            keys,
            factory_layout: layout.clone(),
            layout,
            extra: Map::new(),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut root = self.extra.clone();
        root.insert(SETTINGS.into(), Value::Object(self.settings.to_json()));
        root.insert(KEYS.into(), Value::Object(self.keys.to_json()));
        // The layout is stored only once the user has changed it, so that
        // untouched installations follow the factory layout of new versions.
        if self.layout != self.factory_layout {
            match serde_json::to_value(&self.layout) {
                Ok(v) => {
                    root.insert(LAYOUT.into(), v);
                }
                Err(e) => log::error!("action bar layout not saved: {e}"),
            }
        }
        Value::Object(root)
    }

    /// Apply stored text; returns a warning for each rejected entry.
    pub fn load_str(&mut self, text: &str) -> Result<Vec<String>, ConfigError> {
        let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| ConfigError::Format(e.to_string()))?;
        let Value::Object(mut root) = value else {
            return Err(ConfigError::Format("top level is not an object".into()));
        };
        let mut warnings = Vec::new();
        if let Some(Value::Object(map)) = root.remove(SETTINGS) {
            warnings.extend(self.settings.load_json(&map));
        }
        if let Some(Value::Object(map)) = root.remove(KEYS) {
            warnings.extend(self.keys.load_json(&map));
        }
        self.layout = self.factory_layout.clone();
        if let Some(stored) = root.remove(LAYOUT) {
            match serde_json::from_value::<ActionBarLayout>(stored.clone()) {
                Ok(mut layout) => {
                    layout.merge_missing(&self.factory_layout);
                    self.layout = layout;
                }
                Err(e) => {
                    warnings.push(format!("action bar layout ignored: {e}"));
                    root.insert("action_bar_rejected".into(), stored);
                }
            }
        }
        self.extra = root;
        Ok(warnings)
    }

    /// Load from a folder. A missing file is not an error.
    pub fn load(&mut self, dir: &Path) -> Result<Vec<String>, ConfigError> {
        let path = dir.join(FILE_NAME);
        match fs::read_to_string(&path) {
            Ok(text) => self.load_str(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(source) => Err(ConfigError::Io { path, source }),
        }
    }

    /// Save into a folder: write a temporary file, flush, rename.
    pub fn save(&self, dir: &Path) -> Result<(), ConfigError> {
        let path = dir.join(FILE_NAME);
        let io = |source| ConfigError::Io {
            path: path.clone(),
            source,
        };
        fs::create_dir_all(dir).map_err(io)?;
        let text = serde_json::to_string_pretty(&self.to_json())
            .map_err(|e| ConfigError::Format(e.to_string()))?;
        let temp = dir.join(format!("{FILE_NAME}.tmp"));
        let mut file = fs::File::create(&temp).map_err(io)?;
        file.write_all(text.as_bytes()).map_err(io)?;
        file.sync_all().map_err(io)?;
        drop(file);
        fs::rename(&temp, &path).map_err(io)
    }

    /// Changes whenever a setting or binding changes.
    pub fn revision(&self) -> (u64, u64) {
        (self.settings.revision(), self.keys.revision())
    }
}
