//! New, open, save, close, autosave and recovery.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mf_doc::{
    Codec, DocError, JournalOwner, LoadedDocument, Recovery, RecoveryTarget, Section,
    discard_recovery, find_recoveries, find_recovery, find_unsaved_recoveries, journal_owner_alive,
    keep_recovery, load_document, recovery_path, save_document, unsaved_recovery_path,
    write_recovery,
};
use mf_feat::{
    DISP_TAG, DisplayCache, lod_fingerprint, new_part_template, new_product_template,
    node_fingerprint,
};
use serde_json::json;

use crate::display;
use crate::document::{DocId, Mode, OpenDocument, Shown};
use crate::error::{SessionError, failed};
use crate::model::is_fresh;
use crate::session::{Report, Session};

const THUMBNAIL_TAG: [u8; 4] = *b"THMB";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What [`Session::autosave_tick`] did.
#[derive(Debug, Default)]
pub struct AutosaveReport {
    /// Journals written.
    pub written: Vec<PathBuf>,
    /// Documents that could not be journaled.
    pub errors: Vec<(DocId, SessionError)>,
}

/// The display cache of an open document.
fn display_cache(open: &OpenDocument) -> Result<DisplayCache, SessionError> {
    let lod_fingerprint = match open.mode {
        Mode::Lightweight => open.lod_fingerprint,
        Mode::Design => lod_fingerprint(open.cache.lods())?,
    };
    let mut out = DisplayCache {
        lod_fingerprint,
        ..DisplayCache::default()
    };
    for (&id, shown) in &open.shown {
        if open.document.node(id).is_none() {
            continue;
        }
        let mut entry = shown.entry.clone();
        entry.keys.retain(|&key| match open.cache.get(key) {
            Some(meshes) => {
                out.shapes.insert(key, meshes.clone());
                true
            }
            None => false,
        });
        out.nodes.insert(id, entry);
    }
    Ok(out)
}

/// Sections written beside the tree.
fn sections(open: &OpenDocument) -> Result<Vec<Section>, SessionError> {
    let mut out = vec![display_cache(open)?.to_section()?];
    out.extend(open.extra.iter().cloned());
    Ok(out)
}

/// Makes `open` the owner of `journal`; false if another instance holds it.
fn claim(open: &mut OpenDocument, journal: &Path) -> Result<bool, SessionError> {
    if open.owner.as_ref().is_some_and(|o| o.journal() == journal) {
        return Ok(true);
    }
    let Some(owner) = JournalOwner::claim(journal)? else {
        return Ok(false);
    };
    open.owner = Some(owner);
    Ok(true)
}

/// Journals `open` beside its file, or, for a document without one or whose
/// file another instance is journaling, in the folder of unsaved documents.
fn journal(
    open: &mut OpenDocument,
    folder: &Path,
    key: &str,
    retain: usize,
) -> Result<PathBuf, SessionError> {
    let sections = sections(open)?;
    if let Some(path) = open.path.clone()
        && claim(open, &recovery_path(&path))?
    {
        if open.pending_recovery {
            keep_recovery(&path, retain)?;
            open.pending_recovery = false;
        }
        let target = RecoveryTarget::Saved(&path);
        return Ok(write_recovery(target, &open.document, &sections)?);
    }
    if !claim(open, &unsaved_recovery_path(folder, key))? {
        return Err(failed("another instance holds the recovery journal"));
    }
    let target = RecoveryTarget::Unsaved { folder, key };
    Ok(write_recovery(target, &open.document, &sections)?)
}

fn remove_file(path: &Path) {
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("could not remove {}: {e}", path.display());
    }
}

impl Session {
    /// A new part with reference planes and an empty body.
    ///
    /// # Errors
    /// The template could not be built.
    pub fn new_part(&mut self, name: Option<&str>) -> Result<Report, SessionError> {
        let doc = new_part_template(name.unwrap_or("Part"))?;
        self.new_document(doc)
    }

    /// A new empty product.
    ///
    /// # Errors
    /// The template could not be built.
    pub fn new_product(&mut self, name: Option<&str>) -> Result<Report, SessionError> {
        let doc = new_product_template(name.unwrap_or("Product"))?;
        self.new_document(doc)
    }

    fn new_document(&mut self, mut doc: mf_doc::Document) -> Result<Report, SessionError> {
        let units = self.options.units;
        if doc.units() != units {
            doc.transact("template", |tx| tx.set_units(units))?;
            doc.clear_history();
        }
        let id = self.adopt(doc, Mode::Lightweight);
        if let Some(open) = self.documents.get_mut(&id) {
            open.ensure_design(&self.features, self.options.spare_shapes);
        }
        Ok(self.report())
    }

    /// Adds a loaded document, using its display cache when it is current and
    /// building the geometry otherwise.
    fn adopt_loaded(&mut self, loaded: LoadedDocument) -> Result<DocId, SessionError> {
        let LoadedDocument {
            mut document,
            extra_sections,
            ..
        } = loaded;
        // Older value forms are brought up to date before the document is
        // adopted; the display cache was keyed on the stored form.
        let stored = document.clone();
        let upgraded = match self.features.upgrade_legacy(&mut document) {
            Ok(nodes) => nodes,
            Err(e) => {
                log::warn!("old values were not upgraded: {e}");
                Vec::new()
            }
        };
        self.features.prepare(&mut document)?;
        document.clear_history();
        let id = self.adopt(document, Mode::Lightweight);
        let spare = self.options.spare_shapes;
        let features = &self.features;
        let Some(open) = self.documents.get_mut(&id) else {
            return Ok(id);
        };
        let mut display = None;
        for section in extra_sections {
            if section.tag() == DISP_TAG {
                match DisplayCache::from_section(&section) {
                    Ok(c) => display = Some(c),
                    Err(e) => log::warn!("display cache ignored: {e}"),
                }
            } else {
                open.extra.push(section);
            }
        }
        let fresh = display
            .as_ref()
            .is_some_and(|d| is_fresh(&stored, features, &open.cache, d));
        if let Some(display) = display {
            // Current meshes are reused even when some nodes are stale.
            if lod_fingerprint(open.cache.lods()).is_ok_and(|f| f == display.lod_fingerprint) {
                for (key, meshes) in display.shapes {
                    open.cache.insert(key, meshes);
                }
            }
            if fresh {
                for (node, mut entry) in display.nodes {
                    if let Some(n) = open.document.node(node)
                        && !upgraded.is_empty()
                    {
                        if display::is_body(features, n) {
                            entry.fingerprint = display::body_fingerprint(&open.document, node);
                        } else if upgraded.contains(&node)
                            && let Ok(f) = node_fingerprint(n, open.document.tolerance())
                        {
                            entry.fingerprint = f;
                        }
                    }
                    let shown = Shown {
                        entry,
                        ..Shown::default()
                    };
                    open.shown.insert(node, shown);
                }
            }
        }
        if !fresh {
            open.ensure_design(features, spare);
        }
        Ok(id)
    }

    /// Opens a file, or activates it if it is already open. `data.rebuilt`
    /// says whether geometry had to be built, `data.recovery_available`
    /// whether a newer journal exists, `data.kept_journals` lists set-aside
    /// ones, newest first.
    ///
    /// # Errors
    /// The file cannot be read.
    pub fn open(&mut self, path: &Path) -> Result<Report, SessionError> {
        let path = std::path::absolute(path)?;
        if let Some(id) = self.document_at(&path) {
            self.active = Some(id);
            return Ok(self.report());
        }
        let loaded = load_document(&path)?;
        let recovery = find_recovery(&path)?.is_some();
        // A folder that cannot be listed must not stop the file opening.
        let kept: Vec<String> = find_recoveries(&path)
            .unwrap_or_else(|e| {
                log::warn!("could not list recovery journals: {e}");
                Vec::new()
            })
            .into_iter()
            .filter(|r| r.kept.is_some())
            .map(|r| r.journal.display().to_string())
            .collect();
        let id = self.adopt_loaded(loaded)?;
        let mut rebuilt = false;
        if let Some(open) = self.documents.get_mut(&id) {
            open.path = Some(path);
            open.pending_recovery = recovery;
            rebuilt = open.mode == Mode::Design;
        }
        self.update_scene()?;
        Ok(Report {
            data: json!({
                "rebuilt": rebuilt,
                "recovery_available": recovery,
                "kept_journals": kept,
            }),
            ..self.report()
        })
    }

    fn document_at(&self, path: &Path) -> Option<DocId> {
        // The same file can be spelled in several ways.
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let wanted = real(path);
        self.documents
            .values()
            .find(|d| d.path.as_deref().is_some_and(|p| real(p) == wanted))
            .map(OpenDocument::id)
    }

    /// Saves the active document to its file.
    ///
    /// # Errors
    /// It has no file yet, or writing failed (the old file is then intact).
    pub fn save(&mut self, thumbnail: Option<&[u8]>) -> Result<Report, SessionError> {
        let path = self
            .open_ref()?
            .path
            .clone()
            .ok_or_else(|| failed("the document has no file yet; use save as"))?;
        self.write(path, thumbnail)
    }

    /// Saves the active document to a new file. `thumbnail` is a PNG; without
    /// one the previous thumbnail is kept.
    ///
    /// # Errors
    /// As [`Session::save`].
    pub fn save_as(
        &mut self,
        path: &Path,
        thumbnail: Option<&[u8]>,
    ) -> Result<Report, SessionError> {
        let path = std::path::absolute(path)?;
        let id = self.active_id()?;
        if self.document_at(&path).is_some_and(|other| other != id) {
            return Err(failed(format!("'{}' is open", path.display())));
        }
        self.write(path, thumbnail)
    }

    fn write(&mut self, path: PathBuf, thumbnail: Option<&[u8]>) -> Result<Report, SessionError> {
        let id = self.active_id()?;
        let retain = self.options.kept_recoveries;
        let open = self.open_mut()?;
        if let Some(png) = thumbnail {
            if !png.starts_with(PNG_MAGIC) {
                return Err(failed("the thumbnail is not a PNG image"));
            }
            open.extra.retain(|s| s.tag() != THUMBNAIL_TAG);
            open.extra
                .push(Section::new(THUMBNAIL_TAG, Codec::Raw, png));
        }
        let moved = open.path.as_ref() != Some(&path);
        // Saving over a file whose journal we did not write or recover would
        // silently delete someone's unsaved work.
        let target = recovery_path(&path);
        if open.journal.as_ref() != Some(&target)
            && (open.pending_recovery || moved)
            && !journal_owner_alive(&target)
        {
            keep_recovery(&path, retain)?;
        }
        save_document(&path, &open.document, &sections(open)?)?;
        if let Some(journal) = open.journal.take() {
            remove_file(&journal);
        }
        open.owner = None;
        open.pending_recovery = false;
        open.saved_revision = Some(open.document.revision());
        open.journaled_revision = None;
        if moved {
            open.path = Some(path.clone());
            open.externals.clear();
            open.scene.invalidate();
        }
        // Other documents may reference the file just written.
        for other in self.documents.values_mut().filter(|d| d.id != id) {
            if other.externals.remove(&path).is_some() {
                other.scene.invalidate();
            }
        }
        self.update_scene()?;
        Ok(Report {
            data: json!({ "path": path.display().to_string() }),
            ..self.report()
        })
    }

    /// Closes a document (the active one by default). Unsaved changes are
    /// only thrown away with `discard`.
    ///
    /// # Errors
    /// [`SessionError::Unsaved`].
    pub fn close(&mut self, id: Option<DocId>, discard: bool) -> Result<Report, SessionError> {
        let id = match id {
            Some(id) => id,
            None => self.active_id()?,
        };
        let open = self
            .documents
            .get(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        if open.is_dirty() && !discard {
            return Err(SessionError::Unsaved(open.document.name().to_owned()));
        }
        if let Some(open) = self.documents.remove(&id)
            && let Some(journal) = open.journal
        {
            remove_file(&journal);
        }
        if self.active == Some(id) {
            self.active = self.documents.keys().next_back().copied();
        }
        Ok(self.report())
    }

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
            let written = journal(open, &dir, &key, retain);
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
            return Err(failed("close the document before recovering it"));
        }
        let journal = std::path::absolute(journal)?;
        let found = self
            .recoveries(&path)?
            .into_iter()
            .find(|r| r.journal == journal)
            .ok_or_else(|| failed(format!("not a journal of '{}'", path.display())))?;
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
            return Err(failed("close the document before recovering it"));
        }
        let journal = self
            .recoverable(&path)?
            .ok_or_else(|| failed(format!("nothing to recover for '{}'", path.display())))?;
        self.recover_from(journal, Some(path))
    }

    /// Opens a journal of a never-saved document.
    ///
    /// # Errors
    /// The journal cannot be read.
    pub fn recover_unsaved(&mut self, journal: &Path) -> Result<Report, SessionError> {
        let known: BTreeSet<PathBuf> = self.recoverable_unsaved()?.into_iter().collect();
        if !known.contains(journal) {
            return Err(DocError::InvalidDocument("not a recovery journal".into()).into());
        }
        self.recover_from(journal.to_path_buf(), None)
    }

    fn recover_from(
        &mut self,
        journal: PathBuf,
        path: Option<PathBuf>,
    ) -> Result<Report, SessionError> {
        let owner = JournalOwner::claim(&journal)?
            .ok_or_else(|| failed("another instance is editing this document"))?;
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
