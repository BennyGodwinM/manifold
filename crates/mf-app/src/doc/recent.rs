//! Recently used documents, newest first, kept in the settings.

use std::path::{Path, PathBuf};

use mf_cmd::{SettingValue, Settings};

const LIST: &str = "files.recent_files";

pub fn list(settings: &Settings) -> Vec<PathBuf> {
    let text = settings.get_str(LIST).unwrap_or("[]");
    serde_json::from_str(text).unwrap_or_else(|e| {
        log::warn!("the recent file list is unreadable: {e}");
        Vec::new()
    })
}

/// Puts `path` first.
pub fn add(settings: &mut Settings, path: &Path) {
    let limit = settings.get_int("files.recent_files_max").unwrap_or(0);
    let limit = usize::try_from(limit).unwrap_or(0);
    let mut files = list(settings);
    files.retain(|f| f != path);
    files.insert(0, path.to_path_buf());
    files.truncate(limit);
    let written = serde_json::to_string(&files)
        .map_err(|e| e.to_string())
        .and_then(|text| {
            settings
                .set(LIST, SettingValue::Text(text))
                .map_err(|e| e.to_string())
        });
    if let Err(e) = written {
        log::warn!("recent files: {e}");
    }
}
