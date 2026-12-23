//! Recovery journals.
//!
//! A journal is a complete `.mfd` container written atomically, so a crash
//! during autosave leaves the previous journal intact. Open it with
//! [`load_document`](crate::load_document). A clean
//! [`save_document`](crate::save_document) deletes it.

use crate::container::{Section, write_document};
use crate::document::Document;
use crate::error::Result;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Suffix appended to a file name to name its journal.
pub const RECOVERY_SUFFIX: &str = ".recover";

/// Which document a journal belongs to.
#[derive(Debug, Clone, Copy)]
pub enum RecoveryTarget<'a> {
    /// A document saved at this path; the journal sits beside it.
    Saved(&'a Path),
    /// A never-saved document; `key` distinguishes open documents.
    Unsaved {
        /// Folder for journals of unsaved documents.
        folder: &'a Path,
        /// Caller-chosen unique name.
        key: &'a str,
    },
}

/// A journal that holds work newer than the saved file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovery {
    /// Journal file.
    pub journal: PathBuf,
    /// When it was written.
    pub modified: SystemTime,
}

/// The journal path for a saved file: `<name>.mfd.recover`.
pub fn recovery_path(document_path: &Path) -> PathBuf {
    let mut name = OsString::from(document_path.as_os_str());
    name.push(RECOVERY_SUFFIX);
    PathBuf::from(name)
}

fn unsaved_path(folder: &Path, key: &str) -> PathBuf {
    let safe: String = key
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    folder.join(format!("{safe}.mfd{RECOVERY_SUFFIX}"))
}

/// Writes the journal and returns its path. The saved file is not touched.
///
/// # Errors
/// I/O and serialization failures.
pub fn write_recovery(
    target: RecoveryTarget<'_>,
    doc: &Document,
    extra_sections: &[Section],
) -> Result<PathBuf> {
    let path = match target {
        RecoveryTarget::Saved(p) => recovery_path(p),
        RecoveryTarget::Unsaved { folder, key } => {
            fs::create_dir_all(folder)?;
            unsaved_path(folder, key)
        }
    };
    write_document(&path, doc, extra_sections)?;
    Ok(path)
}

fn modified(path: &Path) -> io::Result<Option<SystemTime>> {
    match fs::metadata(path) {
        Ok(m) => m.modified().map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The journal of `document_path`, if it is at least as new as the file (or
/// the file is gone).
///
/// # Errors
/// File system errors other than absence.
pub fn find_recovery(document_path: &Path) -> Result<Option<Recovery>> {
    let journal = recovery_path(document_path);
    let Some(written) = modified(&journal)? else {
        return Ok(None);
    };
    let saved = modified(document_path)?;
    Ok(saved.is_none_or(|s| written >= s).then_some(Recovery {
        journal,
        modified: written,
    }))
}

/// All journals in a folder, e.g. of unsaved documents, newest first.
///
/// # Errors
/// File system errors; a missing folder yields an empty list.
pub fn find_unsaved_recoveries(folder: &Path) -> Result<Vec<Recovery>> {
    let entries = match fs::read_dir(folder) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().ends_with(RECOVERY_SUFFIX) {
            found.push(Recovery {
                journal: entry.path(),
                modified: entry.metadata()?.modified()?,
            });
        }
    }
    found.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.journal.cmp(&b.journal)));
    Ok(found)
}

/// Deletes the journal of a saved file, if there is one.
///
/// # Errors
/// File system errors other than absence.
pub fn discard_recovery(document_path: &Path) -> Result<()> {
    match fs::remove_file(recovery_path(document_path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
