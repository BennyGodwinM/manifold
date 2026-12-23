//! mf-cmd: command, settings and key-binding registries, independent of any UI
//! toolkit. See `docs/ARCHITECTURE.md`.

pub mod config;
pub mod keys;
pub mod layout;
pub mod recorder;
pub mod registry;
pub mod settings;
pub mod value;

pub use config::{ConfigError, UserConfig};
pub use keys::{KeyBindings, KeyError, Shortcut};
pub use layout::{ActionBarLayout, Section, Workbench};
pub use recorder::{RecordedCommand, Recorder, ReplayError};
pub use registry::{Args, CommandError, CommandMeta, CommandRegistry};
pub use settings::{SettingDef, SettingError, Settings};
pub use value::{SettingKind, SettingValue};
