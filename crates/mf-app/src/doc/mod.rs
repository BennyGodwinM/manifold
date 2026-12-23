//! The app's view of the session: what the viewport and the tree show, the one
//! path every document command takes, units, recent files and crash journals.

pub mod journal;
pub mod planes;
pub mod recent;
pub mod run;
pub mod scene;
pub mod tree;
pub mod units;

use mf_doc::NodeId;
use mf_session::{OpenDocument, Session};

/// Selected nodes of the active document.
pub fn selection(session: &Session) -> Vec<NodeId> {
    session
        .active()
        .map(|d| d.selection().to_vec())
        .unwrap_or_default()
}

/// The name of a node in the active document.
pub fn node_name(session: &Session, id: NodeId) -> String {
    session
        .active()
        .and_then(|d| d.document().node(id))
        .map(|n| n.name.clone())
        .unwrap_or_default()
}

/// The kind of a node in the active document.
pub fn node_kind(session: &Session, id: NodeId) -> String {
    session
        .active()
        .and_then(|d| d.document().node(id))
        .map(|n| n.kind.clone())
        .unwrap_or_default()
}

/// The title of a document: its file name, or its own name while unsaved.
pub fn title(document: &OpenDocument) -> String {
    let file = document.path().and_then(|p| p.file_stem());
    file.map_or_else(
        || document.document().name().to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// [`title`] with a marker while there are unsaved changes.
pub fn marked_title(document: &OpenDocument) -> String {
    let marker = if document.is_dirty() { " *" } else { "" };
    format!("{}{marker}", title(document))
}
