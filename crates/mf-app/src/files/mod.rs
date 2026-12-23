//! Choosing a `.mfd` file to open or save: the system dialogs, or the built-in
//! browser.

pub mod browser;
mod browser_ui;
pub mod recent;

use std::path::{Path, PathBuf};

use crate::strings::tr;
use crate::theme::Look;

pub const EXTENSION: &str = "mfd";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Open,
    Save,
}

impl DialogKind {
    /// The command that receives the chosen path.
    pub fn command(self) -> &'static str {
        match self {
            Self::Open => "file.open",
            Self::Save => "file.save_as",
        }
    }
}

/// How a dialog ended; `None` in `path` means cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogResult {
    pub kind: DialogKind,
    pub path: Option<PathBuf>,
}

pub trait FileDialogs {
    /// Ask for a file, starting in `start`.
    fn request(&mut self, kind: DialogKind, start: Option<&Path>);

    /// Call every frame: shows the dialog and returns its result once.
    fn poll(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        parent: Option<&eframe::Frame>,
    ) -> Option<DialogResult>;
}

/// The system's own dialogs; they block until closed.
#[derive(Debug, Default)]
pub struct NativeDialogs {
    pending: Option<(DialogKind, Option<PathBuf>)>,
}

impl FileDialogs for NativeDialogs {
    fn request(&mut self, kind: DialogKind, start: Option<&Path>) {
        self.pending = Some((kind, start.map(Path::to_path_buf)));
    }

    fn poll(
        &mut self,
        _ctx: &egui::Context,
        _look: &Look,
        parent: Option<&eframe::Frame>,
    ) -> Option<DialogResult> {
        let (kind, start) = self.pending.take()?;
        let title = match kind {
            DialogKind::Open => tr("ui.files.open"),
            DialogKind::Save => tr("ui.files.save"),
        };
        let mut dialog = rfd::FileDialog::new()
            .set_title(title)
            .add_filter(tr("ui.files.filter"), &[EXTENSION]);
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        if let Some(parent) = parent {
            dialog = dialog.set_parent(parent);
        }
        let path = match kind {
            DialogKind::Open => dialog.pick_file(),
            DialogKind::Save => dialog.save_file(),
        };
        Some(DialogResult { kind, path })
    }
}

pub use browser_ui::BrowserDialogs;
