//! The questions asked before losing work, and the offer to recover it.

use std::path::{Path, PathBuf};

use egui::{Align2, Grid, Modal, Window};
use mf_cmd::Args;
use mf_doc::NodeId;
use mf_session::{DocId, Session};
use serde_json::Value;

use super::Ctx;
use crate::a11y::{self, Overlay};
use crate::doc;
use crate::strings::{tr, tr_args};

/// Nodes named in a deletion question before "and more".
const LISTED: usize = 12;

/// Something that needs a yes before it happens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Close a document with unsaved changes.
    Close(DocId),
    /// Delete nodes together with everything below them.
    Delete(Vec<NodeId>),
    /// Delete nodes that others use: with those, or without them.
    DeleteDependents {
        nodes: Vec<NodeId>,
        dependents: Vec<NodeId>,
    },
}

/// Unsaved work found in a recovery journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recoverable {
    /// The document file; `None` if it was never saved.
    pub path: Option<PathBuf>,
    pub journal: PathBuf,
}

impl Recoverable {
    /// The journal of a file, if it holds newer work.
    pub fn of_file(session: &Session, path: &Path) -> Option<Self> {
        match session.recoverable(path) {
            Ok(journal) => Some(Self {
                path: Some(path.to_path_buf()),
                journal: journal?,
            }),
            Err(e) => {
                log::warn!("recovery of {}: {e}", path.display());
                None
            }
        }
    }

    /// Everything to offer at start-up.
    pub fn find(session: &Session, recent: &[PathBuf]) -> Vec<Self> {
        let unsaved = session.recoverable_unsaved().unwrap_or_else(|e| {
            log::warn!("recovery folder: {e}");
            Vec::new()
        });
        let unsaved = unsaved.into_iter().map(|journal| Self {
            path: None,
            journal,
        });
        let saved = recent.iter().filter_map(|p| Self::of_file(session, p));
        unsaved.chain(saved).collect()
    }

    fn name(&self) -> String {
        match &self.path {
            Some(path) => path.display().to_string(),
            None => tr_args(
                "ui.recovery.unsaved",
                &[("journal", &self.journal.display().to_string())],
            ),
        }
    }

    fn args(&self) -> Args {
        let (key, path) = match &self.path {
            Some(path) => ("path", path),
            None => ("journal", &self.journal),
        };
        Args::from([(key.to_owned(), Value::from(path.display().to_string()))])
    }
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    confirm(ctx, cx);
    recovery(ctx, cx);
}

fn list(ui: &mut egui::Ui, cx: &Ctx, nodes: &[NodeId]) {
    for node in nodes.iter().take(LISTED) {
        let name = doc::node_name(&cx.state.session, *node);
        ui.label(format!("• {name}"));
    }
    if let Some(more) = nodes.len().checked_sub(LISTED).filter(|&n| n > 0) {
        let count = more.to_string();
        ui.label(tr_args("ui.confirm.more", &[("count", &count)]));
    }
}

/// The button a deletion question starts on, by the user's setting.
fn delete_default(cx: &Ctx) -> &'static str {
    match cx.state.config.settings.get_str("edit.delete_default") {
        Some("delete") => "app.confirm_delete",
        Some("keep") => "app.confirm_delete_keep",
        _ => "app.confirm_cancel",
    }
}

fn confirm(ctx: &egui::Context, cx: &mut Ctx) {
    let Some(question) = cx.state.confirm.clone() else {
        return;
    };
    let look = *cx.look;
    let mut answer = None;
    // Cancel is the choice that loses nothing.
    let mut start = "app.confirm_cancel";
    let modal = Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
        ui.set_width(look.s.dialog_width);
        let buttons: &[(&str, &str)] = match &question {
            Confirm::Close(id) => {
                let name = cx
                    .state
                    .session
                    .documents()
                    .find(|d| d.id() == *id)
                    .map(doc::title)
                    .unwrap_or_default();
                ui.label(tr_args("ui.confirm.close", &[("name", &name)]));
                &[
                    ("ui.save", "app.confirm_save"),
                    ("ui.discard", "app.confirm_discard"),
                    ("ui.cancel", "app.confirm_cancel"),
                ]
            }
            Confirm::Delete(nodes) => {
                ui.label(tr("ui.confirm.delete"));
                list(ui, cx, nodes);
                &[
                    ("ui.delete", "app.confirm_delete"),
                    ("ui.cancel", "app.confirm_cancel"),
                ]
            }
            Confirm::DeleteDependents { dependents, .. } => {
                ui.label(tr("ui.confirm.delete_dependents"));
                list(ui, cx, dependents);
                start = delete_default(cx);
                &[
                    ("ui.delete", "app.confirm_delete"),
                    ("ui.delete_keep", "app.confirm_delete_keep"),
                    ("ui.cancel", "app.confirm_cancel"),
                ]
            }
        };
        ui.separator();
        ui.horizontal(|ui| {
            for &(label, command) in buttons {
                let button = ui.button(tr(label));
                if command == start {
                    cx.state.focus.initial(Overlay::Confirm, &button);
                }
                if button.clicked() {
                    answer = Some(command);
                }
            }
        });
    });
    if modal.should_close() {
        answer = Some("app.confirm_cancel");
    }
    if let Some(command) = answer {
        cx.invoke(command);
    }
}

fn recovery(ctx: &egui::Context, cx: &mut Ctx) {
    if cx.state.recovery.is_empty() {
        return;
    }
    let look = *cx.look;
    let mut open = true;
    Window::new(tr("ui.recovery.title"))
        .id(egui::Id::unique("recovery"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            a11y::trap(ui);
            ui.set_width(look.s.browser_width.min(ctx.content_rect().width()));
            ui.label(tr("ui.recovery.intro"));
            ui.separator();
            Grid::new("journals").num_columns(1).show(ui, |ui| {
                for item in cx.state.recovery.iter() {
                    ui.add(egui::Label::new(item.name()).wrap());
                    ui.end_row();
                    ui.horizontal(|ui| {
                        let recover = ui.button(tr("ui.recovery.recover"));
                        cx.state.focus.initial(Overlay::Recovery, &recover);
                        if recover.clicked() {
                            cx.queue.push(("doc.recover".to_owned(), item.args()));
                        }
                        if let Some(path) = &item.path
                            && ui.button(tr("ui.recovery.open_saved")).clicked()
                        {
                            let path = Value::from(path.display().to_string());
                            let args = Args::from([("path".to_owned(), path)]);
                            cx.queue.push(("doc.open".to_owned(), args));
                        }
                        if ui.button(tr("ui.discard")).clicked() {
                            cx.queue
                                .push(("doc.discard_recovery".to_owned(), item.args()));
                        }
                    });
                    ui.end_row();
                }
            });
        });
    if !open {
        // Asked again at the next start.
        cx.state.recovery.clear();
    }
}
