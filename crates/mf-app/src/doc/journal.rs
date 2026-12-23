//! What a crash must not lose. The panic hook cannot reach the session, so a
//! copy of every changed document is kept here and written to its recovery
//! journal by the hook.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use mf_doc::{
    Document, RecoveryTarget, journal_owner_alive, keep_recovery, recovery_path, write_recovery,
};
use mf_session::{DocId, Session};

struct Held {
    document: Document,
    path: Option<PathBuf>,
    revision: u64,
}

#[derive(Default)]
struct State {
    held: BTreeMap<DocId, Held>,
    /// Revisions the autosave has already journaled.
    written: BTreeMap<DocId, u64>,
    /// Journals this run has written and may overwrite.
    own: Vec<PathBuf>,
    folder: PathBuf,
    keep: usize,
}

/// Shared with the panic hook.
#[derive(Clone, Default)]
pub struct Journals(Arc<Mutex<State>>);

impl Journals {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Brings the copies up to date with the session.
    pub fn update(&self, session: &Session) {
        let previewing = session.previewing().then(|| session.active()).flatten();
        let previewing = previewing.map(|d| d.id());
        let mut state = self.lock();
        state.folder.clone_from(&session.options().recovery_dir);
        state.keep = session.options().kept_recoveries;
        let mut open = BTreeMap::new();
        for document in session.documents() {
            let id = document.id();
            let held = state.held.remove(&id);
            if Some(id) == previewing {
                open.extend(held.map(|h| (id, h)));
                continue;
            }
            if !document.is_dirty() {
                continue;
            }
            let revision = document.document().revision();
            let path = document.path().map(PathBuf::from);
            let current = held.filter(|h| h.revision == revision && h.path == path);
            let copy = current.unwrap_or_else(|| Held {
                document: document.document().clone(),
                path,
                revision,
            });
            open.insert(id, copy);
        }
        state.held = open;
    }

    /// The autosave wrote a journal of a document at its present revision.
    pub fn autosaved(&self, session: &Session, journals: &[PathBuf]) {
        let mut state = self.lock();
        state.own.extend_from_slice(journals);
        state.own.sort();
        state.own.dedup();
        for document in session.documents().filter(|d| d.is_dirty()) {
            let revision = document.document().revision();
            state.written.insert(document.id(), revision);
        }
    }

    /// Writes the journals. Called while the program is going down: a failure
    /// is logged and the rest is still tried.
    pub fn flush(&self) {
        // The panicking thread may hold the lock; skipping beats hanging.
        let Ok(state) = self.0.try_lock() else {
            return;
        };
        for (id, held) in &state.held {
            if state.written.get(id) == Some(&held.revision) {
                continue;
            }
            // Another instance's live journal is left alone.
            let shared = held.path.as_deref().is_some_and(|p| {
                let journal = recovery_path(p);
                !state.own.contains(&journal) && journal_owner_alive(&journal)
            });
            let written = match held.path.as_ref().filter(|_| !shared) {
                Some(path) => {
                    // Never overwrite a journal of an earlier run.
                    let journal = recovery_path(path);
                    let kept = if journal.exists() && !state.own.contains(&journal) {
                        keep_recovery(path, state.keep).map(drop)
                    } else {
                        Ok(())
                    };
                    kept.and_then(|()| {
                        write_recovery(RecoveryTarget::Saved(path), &held.document, &[])
                    })
                }
                None => {
                    let key = format!("untitled-{}-{id}", std::process::id());
                    let target = RecoveryTarget::Unsaved {
                        folder: &state.folder,
                        key: &key,
                    };
                    write_recovery(target, &held.document, &[])
                }
            };
            match written {
                Ok(path) => log::info!("journal written: {}", path.display()),
                Err(e) => log::error!("journal of '{}' failed: {e}", held.document.name()),
            }
        }
    }
}
