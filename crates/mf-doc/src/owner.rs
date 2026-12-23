//! Who is writing a journal. The writing process holds an exclusive lock on
//! `<journal>.lock` for as long as the journal is its own. The operating system
//! releases the lock when the process ends, however it ends, so a journal
//! whose lock is free was left behind by a crash.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

/// Follows the journal's name in the name of its lock file.
const LOCK_SUFFIX: &str = ".lock";

fn lock_path(journal: &Path) -> PathBuf {
    let mut name = OsString::from(journal.as_os_str());
    name.push(LOCK_SUFFIX);
    PathBuf::from(name)
}

/// Ownership of one journal, held until dropped.
#[derive(Debug)]
pub struct JournalOwner {
    journal: PathBuf,
    /// Keeps the lock.
    file: File,
}

impl JournalOwner {
    /// Takes ownership of `journal`, which need not exist yet. `None` if
    /// someone else holds it.
    ///
    /// # Errors
    /// The lock file cannot be created or locked.
    pub fn claim(journal: &Path) -> io::Result<Option<Self>> {
        let path = lock_path(journal);
        if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(folder)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self {
                journal: journal.to_path_buf(),
                file,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// The journal owned.
    pub fn journal(&self) -> &Path {
        &self.journal
    }
}

impl Drop for JournalOwner {
    fn drop(&mut self) {
        // Removed while still locked, so that no one claims a doomed file.
        if let Err(e) = fs::remove_file(lock_path(&self.journal))
            && e.kind() != io::ErrorKind::NotFound
        {
            log::warn!("could not remove a journal lock: {e}");
        }
        if let Err(e) = self.file.unlock() {
            log::warn!("could not unlock a journal: {e}");
        }
    }
}

/// Whether a running program owns the journal. When that cannot be told, the
/// answer is no: offering live work is better than hiding lost work.
pub fn journal_owner_alive(journal: &Path) -> bool {
    let file = match OpenOptions::new().write(true).open(lock_path(journal)) {
        Ok(file) => file,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                log::warn!("journal lock of {}: {e}", journal.display());
            }
            return false;
        }
    };
    // A lock taken here is released when the file closes.
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn alive_while_held_and_stale_afterwards() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("p.mfd.recover");
        assert!(!journal_owner_alive(&journal));
        let owner = JournalOwner::claim(&journal).unwrap().unwrap();
        assert!(journal_owner_alive(&journal));
        assert!(JournalOwner::claim(&journal).unwrap().is_none());
        drop(owner);
        assert!(!journal_owner_alive(&journal));
        assert!(!lock_path(&journal).exists());
    }

    #[test]
    fn a_lock_file_left_by_a_crash_is_stale() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("p.mfd.recover");
        fs::write(lock_path(&journal), b"").unwrap();
        assert!(!journal_owner_alive(&journal));
        assert!(JournalOwner::claim(&journal).unwrap().is_some());
    }
}
