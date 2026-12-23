//! Folders used lately, newest first, kept in the settings folder.

use std::path::{Path, PathBuf};

const FILE: &str = "recent.json";
/// A larger list file is ignored.
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, Default, Clone)]
pub struct Recent {
    file: Option<PathBuf>,
    limit: usize,
    pub folders: Vec<PathBuf>,
}

impl Recent {
    /// Read the list from `config`; without a folder it stays in memory.
    pub fn load(config: Option<&Path>, limit: usize) -> Self {
        let file = config.map(|c| c.join(FILE));
        let folders = file
            .as_deref()
            .filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() <= MAX_BYTES))
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
            .map(|mut list| {
                list.truncate(limit);
                list
            })
            .unwrap_or_default();
        Self {
            file,
            limit,
            folders,
        }
    }

    /// Put `folder` first and save.
    pub fn add(&mut self, folder: &Path) {
        self.folders.retain(|f| f != folder);
        self.folders.insert(0, folder.to_path_buf());
        self.folders.truncate(self.limit);
        let Some(file) = &self.file else { return };
        let written = serde_json::to_vec_pretty(&self.folders)
            .map_err(std::io::Error::other)
            .and_then(|json| std::fs::write(file, json));
        if let Err(e) = written {
            log::warn!("{}: {e}", file.display());
        }
    }
}
