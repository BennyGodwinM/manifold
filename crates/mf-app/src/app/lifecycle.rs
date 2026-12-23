//! What happens to documents over time: design mode after opening, autosave,
//! closing with unsaved changes and the file dialogs.

use std::path::Path;
use std::time::{Duration, Instant};

use egui::ViewportCommand;
use mf_cmd::Args;
use mf_session::{DocId, Mode};
use serde_json::Value;

use super::App;
use crate::files::{FileDialogs, Purpose};
use crate::layout::dialogs::Confirm;
use crate::strings::{tr, tr_args};

/// Frames a lightweight document is shown before its geometry is built.
const SHOWN_FIRST: u8 = 2;

/// `path` relative to the folder of `product`, with forward slashes.
fn relative(product: &Path, path: &Path) -> Option<String> {
    let folder = product.parent()?;
    let inside = path.strip_prefix(folder).ok()?;
    let parts: Vec<String> = inside
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

impl App {
    /// Builds the geometry of an opened document after it has been shown.
    pub(super) fn design_mode(&mut self, ctx: &egui::Context) {
        let open = self.state.session.active();
        let waiting = open
            .filter(|d| d.mode() != Mode::Design)
            .map(|d| d.id())
            .filter(|_| self.state.flag("files.auto_design_mode"));
        let Some(id) = waiting else {
            self.state.design_wait = None;
            return;
        };
        let left = match self.state.design_wait {
            Some((held, left)) if held == id => left,
            _ => SHOWN_FIRST,
        };
        ctx.request_repaint();
        if left > 0 {
            self.state.design_wait = Some((id, left - 1));
            return;
        }
        if let Err(e) = self.state.session.ensure_design_mode() {
            self.state.notify_error(e.to_string());
        }
        self.state.design_wait = None;
        self.state.refresh_all();
    }

    /// Journals unsaved work at the chosen interval.
    pub(super) fn autosave(&mut self, ctx: &egui::Context) {
        let seconds = self.state.config.settings.get_int("files.autosave_seconds");
        let seconds = u64::try_from(seconds.unwrap_or(0)).unwrap_or(0);
        // A picture run leaves nothing behind.
        let dirty = self.state.session.documents().any(|d| d.is_dirty());
        if seconds == 0 || !dirty || self.shot.is_some() {
            return;
        }
        let interval = Duration::from_secs(seconds);
        let report = self.state.session.autosave_tick(Instant::now(), interval);
        for (_, error) in &report.errors {
            let text = tr_args("ui.error.autosave", &[("error", &error.to_string())]);
            self.state.notify_error(text);
        }
        if !report.written.is_empty() {
            self.state
                .journals
                .autosaved(&self.state.session, &report.written);
        }
        ctx.request_repaint_after(interval);
    }

    /// Closing the window asks about unsaved changes first.
    pub(super) fn closing(&mut self, ctx: &egui::Context) {
        let dirty: Option<DocId> = self
            .state
            .session
            .documents()
            .find(|d| d.is_dirty())
            .map(|d| d.id());
        let asked = ctx.input(|i| i.viewport().close_requested());
        if asked && !self.state.quit && dirty.is_some() && self.shot.is_none() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.state.quitting = true;
        }
        let busy = self.state.confirm.is_some()
            || self.state.request.is_some()
            || self.state.close_after_save.is_some();
        if self.state.quitting && !busy {
            match dirty {
                Some(id) => {
                    let args = Args::from([("doc".to_owned(), Value::from(id.0))]);
                    let _ = self.execute("doc.activate", &args);
                    self.state.confirm = Some(Confirm::Close(id));
                    ctx.request_repaint();
                }
                None => {
                    self.state.quitting = false;
                    self.state.quit = true;
                }
            }
        }
        if self.state.quit && !self.closed {
            self.closed = true;
            self.close_all();
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// A clean exit leaves no journals behind.
    fn close_all(&mut self) {
        if self.shot.is_some() {
            return;
        }
        let ids: Vec<DocId> = self.state.session.documents().map(|d| d.id()).collect();
        for id in ids {
            if let Err(e) = self.state.session.close(Some(id), true) {
                log::warn!("closing: {e}");
            }
        }
        self.state.journals.update(&self.state.session);
    }

    /// Start a file dialog a command asked for, and pass on its answer.
    pub(super) fn dialogs(&mut self, ctx: &egui::Context, parent: Option<&eframe::Frame>) {
        let look = self.look.unwrap_or_default();
        if let Some(request) = self.state.request.take() {
            let native = self.state.flag("files.native_dialogs") && self.shot.is_none();
            let start = self.state.session.active().and_then(|d| d.path());
            let start = start.and_then(Path::parent);
            self.purpose = Some(request.purpose);
            if native {
                self.native.request(request.kind(), start);
            } else {
                self.browser.request(request.kind(), start);
            }
        }
        let result = self
            .native
            .poll(ctx, &look, parent)
            .or_else(|| self.browser.poll(ctx, &look, parent));
        let Some(result) = result else { return };
        let Some(purpose) = self.purpose.take() else {
            return;
        };
        ctx.request_repaint();
        match result.path {
            Some(path) => self.chosen(purpose, &path),
            None => {
                self.state.close_after_save = None;
                self.state.quitting = false;
            }
        }
    }

    pub(super) fn chosen(&mut self, purpose: Purpose, path: &Path) {
        let shown = path.display().to_string();
        let (command, value) = match purpose {
            Purpose::Open => ("doc.open", shown),
            Purpose::SaveAs => ("doc.save_as", shown),
            Purpose::Component => {
                let product = self.state.session.active().and_then(|d| d.path());
                let Some(relative) = product.and_then(|p| relative(p, path)) else {
                    self.state.notify_error(tr("ui.error.outside_folder"));
                    return;
                };
                ("product.insert_instance", relative)
            }
        };
        let args = Args::from([("path".to_owned(), Value::from(value))]);
        let _ = self.execute(command, &args);
    }
}
