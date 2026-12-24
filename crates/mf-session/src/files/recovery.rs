//! Autosave and recovery.

use super::*;
use mf_diag::msg;

impl Session {
    /// Writes a recovery journal for every changed document whose last
    /// journal is at least `interval` old.
    pub fn autosave_tick(&mut self, now: Instant, interval: Duration) -> AutosaveReport {
        let mut report = AutosaveReport::default();
        let dir = self.options.recovery_dir.clone();
        let retain = self.options.kept_recoveries;
        for (&id, open) in &mut self.documents {
            let revision = open.document.revision();
            // Tentative values are not work to be recovered.
            let due = open.preview.is_none()
                && open.is_dirty()
                && open.journaled_revision != Some(revision)
                && open
                    .last_autosave
                    .is_none_or(|t| now.saturating_duration_since(t) >= interval);
            if !due {
                continue;
            }
            let key = format!("untitled-{}-{id}", std::process::id());
            let written = journal(open, &dir, &key, retain, &self.features);
            open.last_autosave = Some(now);
            match written {
                Ok(journal) => {
                    // A journal recovered from an earlier run is now replaced.
                    if let Some(old) = open.journal.take().filter(|old| *old != journal) {
                        remove_file(&old);
                    }
                    open.journaled_revision = Some(revision);
                    open.journal = Some(journal.clone());
                    report.written.push(journal);
                }
                Err(e) => {
                    log::error!("autosave of '{}' failed: {e}", open.document.name());
                    report.errors.push((id, e));
                }
            }
        }
        report
    }

    /// The journal holding newer work than `path`, if any: this session's own,
    /// or one no running instance owns.
    ///
    /// # Errors
    /// File system errors.
    pub fn recoverable(&self, path: &Path) -> Result<Option<PathBuf>, SessionError> {
        let own = recovery_path(path);
        if self.own_journals().any(|j| *j == own) && own.exists() {
            return Ok(Some(own));
        }
        Ok(find_recovery(path)?.map(|r| r.journal))
    }

    /// Journals of documents that were never saved, newest first: this
    /// session's own and those no running instance owns.
    ///
    /// # Errors
    /// File system errors.
    pub fn recoverable_unsaved(&self) -> Result<Vec<PathBuf>, SessionError> {
        let folder = &self.options.recovery_dir;
        let found = find_unsaved_recoveries(folder)?;
        let mut out: Vec<PathBuf> = found.into_iter().map(|r| r.journal).collect();
        let own = self.own_journals();
        out.extend(
            own.filter(|j| j.parent() == Some(folder) && j.exists())
                .cloned(),
        );
        Ok(out)
    }

    /// Journals the open documents have written or recovered.
    fn own_journals(&self) -> impl Iterator<Item = &PathBuf> {
        self.documents.values().filter_map(|d| d.journal.as_ref())
    }

    /// Every journal of the file at `path`, newest first, set-aside ones
    /// included, with their timestamps.
    ///
    /// # Errors
    /// File system errors.
    pub fn recoveries(&self, path: &Path) -> Result<Vec<Recovery>, SessionError> {
        Ok(find_recoveries(path)?)
    }

    /// Opens one of [`Session::recoveries`] as the document at `path`,
    /// unsaved. A set-aside journal stays until retention removes it.
    ///
    /// # Errors
    /// Not a journal of this file, it cannot be read, or the file is open.
    pub fn recover_journal(&mut self, path: &Path, journal: &Path) -> Result<Report, SessionError> {
        let path = std::path::absolute(path)?;
        if self.document_at(&path).is_some() {
            return Err(failed(msg!("session.recover.close_first")));
        }
        let journal = std::path::absolute(journal)?;
        let found = self
            .recoveries(&path)?
            .into_iter()
            .find(|r| r.journal == journal)
            .ok_or_else(|| {
                failed(msg!(
                    "session.recover.not_journal_of",
                    path = path.display().to_string()
                ))
            })?;
        if found.kept.is_none() {
            return self.recover_from(found.journal, Some(path));
        }
        // Saving must not delete a live journal that was not looked at.
        let pending = find_recovery(&path)?.is_some();
        let report = self.recover_from(found.journal, Some(path))?;
        let open = self.open_mut()?;
        open.journal = None;
        open.owner = None;
        open.pending_recovery = pending;
        Ok(report)
    }

    /// Opens the journal of the file at `path` as that document, unsaved.
    ///
    /// # Errors
    /// There is no journal, it cannot be read, or the file is open.
    pub fn recover(&mut self, path: &Path) -> Result<Report, SessionError> {
        let path = std::path::absolute(path)?;
        if self.document_at(&path).is_some() {
            return Err(failed(msg!("session.recover.close_first")));
        }
        let journal = self.recoverable(&path)?.ok_or_else(|| {
            failed(msg!(
                "session.recover.nothing",
                path = path.display().to_string()
            ))
        })?;
        self.recover_from(journal, Some(path))
    }

    /// Opens a journal of a never-saved document.
    ///
    /// # Errors
    /// The journal cannot be read.
    pub fn recover_unsaved(&mut self, journal: &Path) -> Result<Report, SessionError> {
        let known: BTreeSet<PathBuf> = self.recoverable_unsaved()?.into_iter().collect();
        if !known.contains(journal) {
            return Err(DocError::InvalidDocument(msg!("session.recover.not_journal")).into());
        }
        self.recover_from(journal.to_path_buf(), None)
    }

    fn recover_from(
        &mut self,
        journal: PathBuf,
        path: Option<PathBuf>,
    ) -> Result<Report, SessionError> {
        let owner = JournalOwner::claim(&journal)?
            .ok_or_else(|| failed(msg!("session.recover.editing")))?;
        let loaded = load_document(&journal)?;
        let id = self.adopt_loaded(loaded)?;
        if let Some(open) = self.documents.get_mut(&id) {
            open.owner = Some(owner);
            open.path = path;
            open.saved_revision = None;
            open.journaled_revision = Some(open.document.revision());
            open.journal = Some(journal);
        }
        self.update_scene()?;
        Ok(self.report())
    }

    /// Deletes the journal of a file without recovering it.
    ///
    /// # Errors
    /// File system errors.
    pub fn discard_recovery(&mut self, path: &Path) -> Result<(), SessionError> {
        let path = std::path::absolute(path)?;
        discard_recovery(&path)?;
        if let Some(id) = self.document_at(&path)
            && let Some(open) = self.documents.get_mut(&id)
        {
            open.pending_recovery = false;
        }
        Ok(())
    }
}
