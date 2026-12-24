//! Recovery journals.
//!
//! A journal is a complete `.mfd` container written atomically, so a crash
//! during autosave leaves the previous journal intact. Open it with
//! [`load_document`](crate::load_document). A clean
//! [`save_document`](crate::save_document) deletes it.
//!
//! A journal that must not be overwritten is set aside with
//! [`keep_recovery`] as `<name>.mfd.recover.keptN`; [`find_recoveries`] lists
//! it, and only the newest [`DEFAULT_KEPT_RECOVERIES`] (or the caller's
//! count) are retained.

use crate::container::{Section, write_document};
use crate::document::Document;
use crate::error::Result;
use crate::owner::journal_owner_alive;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Suffix appended to a file name to name its journal.
pub const RECOVERY_SUFFIX: &str = ".recover";
/// Follows [`RECOVERY_SUFFIX`] in the name of a journal that was set aside.
const KEPT_SUFFIX: &str = ".kept";
/// Default number of set-aside journals retained per document.
pub const DEFAULT_KEPT_RECOVERIES: usize = 5;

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
    /// `N` of a set-aside `.keptN` journal; `None` for the live journal.
    pub kept: Option<u32>,
}

/// The journal path for a saved file: `<name>.mfd.recover`.
pub fn recovery_path(document_path: &Path) -> PathBuf {
    let mut name = OsString::from(document_path.as_os_str());
    name.push(RECOVERY_SUFFIX);
    PathBuf::from(name)
}

/// The journal path of a never-saved document in `folder`.
pub fn unsaved_recovery_path(folder: &Path, key: &str) -> PathBuf {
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
            unsaved_recovery_path(folder, key)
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
/// the file is gone) and no running program owns it
/// (see [`JournalOwner`](crate::JournalOwner)).
///
/// # Errors
/// File system errors other than absence.
pub fn find_recovery(document_path: &Path) -> Result<Option<Recovery>> {
    let journal = recovery_path(document_path);
    if journal_owner_alive(&journal) {
        return Ok(None);
    }
    let Some(written) = modified(&journal)? else {
        return Ok(None);
    };
    let saved = modified(document_path)?;
    Ok(saved.is_none_or(|s| written >= s).then_some(Recovery {
        journal,
        modified: written,
        kept: None,
    }))
}

/// `N` if `name` is `<journal>.keptN`.
fn kept_number(name: &str, journal: &str) -> Option<u32> {
    let head = name.get(..journal.len())?;
    // Windows file names do not depend on case.
    let same = if cfg!(windows) {
        head.eq_ignore_ascii_case(journal)
    } else {
        head == journal
    };
    let digits = name[journal.len()..].strip_prefix(KEPT_SUFFIX)?;
    (same && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// Newest first. File times are coarse, so two journals can share one: then
/// the live journal (not set aside) is the newer, since a journal is set
/// aside before the next one is written, and of two set-aside journals the
/// higher number is the newer.
fn newest_first(found: &mut [Recovery]) {
    found.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| newer_number_first(a.kept, b.kept))
            .then_with(|| a.journal.cmp(&b.journal))
    });
}

/// Orders two journals of one timestamp: live before set aside, then the
/// higher set-aside number first.
fn newer_number_first(a: Option<u32>, b: Option<u32>) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match (a, b) {
        (None, None) => Equal,
        (None, Some(_)) => Less,
        (Some(_), None) => Greater,
        (Some(a), Some(b)) => b.cmp(&a),
    }
}

/// The set-aside journals of `document_path`, newest first.
fn kept_recoveries(document_path: &Path) -> Result<Vec<Recovery>> {
    let journal = recovery_path(document_path);
    let Some(name) = journal
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
    else {
        return Ok(Vec::new());
    };
    let folder = match journal.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let mut found = Vec::new();
    for entry in entries(folder)? {
        let entry = entry?;
        let file = entry.file_name();
        if let Some(n) = kept_number(&file.to_string_lossy(), &name) {
            found.push(Recovery {
                journal: journal.with_file_name(&file),
                modified: entry.metadata()?.modified()?,
                kept: Some(n),
            });
        }
    }
    newest_first(&mut found);
    Ok(found)
}

fn entries(folder: &Path) -> Result<Box<dyn Iterator<Item = io::Result<fs::DirEntry>>>> {
    match fs::read_dir(folder) {
        Ok(e) => Ok(Box::new(e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Box::new(std::iter::empty())),
        Err(e) => Err(e.into()),
    }
}

/// Every journal that can be recovered for `document_path`, newest first: the
/// live one as [`find_recovery`] reports it, and all set-aside ones.
///
/// # Errors
/// File system errors other than absence.
pub fn find_recoveries(document_path: &Path) -> Result<Vec<Recovery>> {
    let mut found = kept_recoveries(document_path)?;
    found.extend(find_recovery(document_path)?);
    newest_first(&mut found);
    Ok(found)
}

/// Sets the live journal of `document_path` aside so that it is not
/// overwritten, then deletes the oldest set-aside journals beyond `retain`
/// (at least 1; see [`DEFAULT_KEPT_RECOVERIES`]). Returns the new name, or
/// `None` if there was no journal.
///
/// # Errors
/// The folder cannot be read or the journal cannot be renamed. A journal that
/// cannot be pruned is only logged.
pub fn keep_recovery(document_path: &Path, retain: usize) -> Result<Option<PathBuf>> {
    let journal = recovery_path(document_path);
    if modified(&journal)?.is_none() {
        return Ok(None);
    }
    // Numbers only grow, so a later journal never takes an older one's name.
    let highest = kept_recoveries(document_path)?
        .iter()
        .filter_map(|r| r.kept)
        .max()
        .unwrap_or(0);
    let number = highest
        .checked_add(1)
        .ok_or_else(|| io::Error::other(mf_diag::msg!("doc.file.journal_numbers")))?;
    let mut name = journal.clone().into_os_string();
    name.push(format!("{KEPT_SUFFIX}{number}"));
    let kept = PathBuf::from(name);
    fs::rename(&journal, &kept)?;
    // The one just set aside stays, whatever its timestamp says.
    let older = kept_recoveries(document_path)?;
    let older = older.iter().filter(|r| r.kept != Some(number));
    for old in older.skip(retain.max(1) - 1) {
        if let Err(e) = fs::remove_file(&old.journal) {
            log::warn!("could not remove {}: {e}", old.journal.display());
        }
    }
    Ok(Some(kept))
}

/// All journals in a folder, e.g. of unsaved documents, newest first,
/// including set-aside ones and leaving out those a running program owns.
///
/// # Errors
/// File system errors; a missing folder yields an empty list.
pub fn find_unsaved_recoveries(folder: &Path) -> Result<Vec<Recovery>> {
    let mut found = Vec::new();
    for entry in entries(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let kept = name
            .rfind(KEPT_SUFFIX)
            .filter(|&at| name[..at].ends_with(RECOVERY_SUFFIX))
            .and_then(|at| kept_number(&name, &name[..at]));
        if (kept.is_some() || name.ends_with(RECOVERY_SUFFIX))
            && !journal_owner_alive(&entry.path())
        {
            found.push(Recovery {
                journal: entry.path(),
                modified: entry.metadata()?.modified()?,
                kept,
            });
        }
    }
    newest_first(&mut found);
    Ok(found)
}

/// Deletes the journal of a saved file, if there is one and no running program
/// owns it. An owner removes its own journal.
///
/// # Errors
/// File system errors other than absence.
pub fn discard_recovery(document_path: &Path) -> Result<()> {
    let journal = recovery_path(document_path);
    if journal_owner_alive(&journal) {
        return Ok(());
    }
    match fs::remove_file(journal) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, kept: Option<u32>, modified: SystemTime) -> Recovery {
        Recovery {
            journal: PathBuf::from(name),
            modified,
            kept,
        }
    }

    /// File times are coarse: journals written within one clock tick share a
    /// timestamp, and the live journal must still be listed first.
    #[test]
    fn journals_of_one_timestamp_list_the_live_one_first() {
        let tick = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
        let earlier = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(999);
        let mut found = vec![
            at("kept11", Some(11), tick),
            at("old", Some(3), earlier),
            at("kept12", Some(12), tick),
            at("live", None, tick),
        ];
        newest_first(&mut found);
        let order: Vec<Option<u32>> = found.iter().map(|r| r.kept).collect();
        assert_eq!(order, [None, Some(12), Some(11), Some(3)]);
    }
}
