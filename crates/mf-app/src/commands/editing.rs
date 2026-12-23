//! Selection, the open panel and dialogs, and recovery.

use std::path::PathBuf;

use mf_cmd::{Args, CommandError};
use mf_doc::NodeId;
use serde_json::Value;

use super::{Registry, add, failed, flows, text_arg};
use crate::doc::run::run;
use crate::layout::dialogs::Confirm;
use crate::state::AppState;
use crate::strings::tr;

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "edit.select",
            "Select",
            "Select a part of the view; without an id, the next one",
            "feature",
        ),
        |s, args| select(s, args).map_err(failed),
    )?;
    add(
        r,
        ("edit.deselect", "Deselect", "Clear the selection", "close"),
        |s, _| deselect(s).map_err(failed),
    )?;
    add(
        r,
        (
            "feature.edit",
            "Edit",
            "Edit the values of a feature",
            "feature",
        ),
        |s, args| {
            let node = args.get("node").and_then(Value::as_u64).map(NodeId);
            let node = node.or_else(|| s.selection().first().copied());
            match node {
                Some(node) if crate::doc::node_kind(&s.session, node) == mf_feat::SKETCH => {
                    crate::sketcher::enter(s, node).map_err(failed)
                }
                Some(node) => crate::panel::open_edit(s, node).map_err(failed),
                None => Err(failed(tr("ui.error.select_first"))),
            }
        },
    )?;
    panel(r)?;
    confirmations(r)?;
    add(
        r,
        (
            "doc.discard_recovery",
            "Discard Recovery",
            "Delete a recovery journal",
            "delete",
        ),
        |s, args| discard_recovery(s, args).map_err(failed),
    )?;
    add(r, ("app.quit", "Quit", "Close Manifold", "quit"), |s, _| {
        if s.interactive {
            s.quitting = true;
        } else {
            s.quit = true;
        }
        Ok(())
    })
}

/// `id` 0 is empty space; `toggle` adds to or removes from the selection.
fn select(s: &mut AppState, args: &Args) -> Result<(), String> {
    if s.session.active().is_none() {
        return Ok(());
    }
    let toggle = args.get("toggle").and_then(Value::as_bool) == Some(true);
    let pick = match args.get("id") {
        Some(value) => value
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| tr("ui.error.bad_pick"))?,
        None => s.scene.next_pick().unwrap_or(0),
    };
    let node = s.scene.node_of(pick);
    let mut nodes: Vec<u64> = match toggle {
        true => s.selection().iter().map(|n| n.0).collect(),
        false => Vec::new(),
    };
    match node {
        Some(node) => {
            match nodes.iter().position(|&n| n == node.0) {
                Some(at) => drop(nodes.remove(at)),
                None => nodes.push(node.0),
            }
            s.tree.reveal = Some(node);
        }
        None if toggle => return Ok(()),
        None => {}
    }
    // Whole parts and single elements are not selected together.
    if !toggle {
        s.picks.selected.clear();
    }
    select_nodes(s, &nodes)
}

/// Replaces the selection.
pub fn select_nodes(s: &mut AppState, nodes: &[u64]) -> Result<(), String> {
    if nodes.is_empty() {
        run(s, "select.clear", &Args::new())
    } else {
        let args = Args::from([("nodes".to_owned(), Value::from(nodes.to_vec()))]);
        run(s, "select.set", &args)
    }
    .map(drop)
}

/// Escape: the panel first, then the properties, then the selection.
fn deselect(s: &mut AppState) -> Result<(), String> {
    if s.knowledge.take().is_some() {
        return Ok(());
    }
    if s.panel.is_some() {
        crate::panel::cancel(s);
    } else if s.sketch.is_some() || s.sketch_pick {
        crate::sketcher::escape(s);
    } else if s.properties.take().is_none() && !s.selection().is_empty() {
        select_nodes(s, &[])?;
    }
    Ok(())
}

fn panel(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        ("panel.ok", "OK", "Accept the values", "feature"),
        |s, _| {
            crate::panel::ok(s);
            Ok(())
        },
    )?;
    add(
        r,
        ("panel.cancel", "Cancel", "Undo the preview", "close"),
        |s, _| {
            s.knowledge = None;
            crate::panel::cancel(s);
            Ok(())
        },
    )?;
    add(
        r,
        ("panel.preview", "Preview", "Show the values", "fit_all"),
        |s, _| {
            crate::panel::apply(s);
            Ok(())
        },
    )?;
    add(
        r,
        (
            "panel.pick",
            "Pick Reference",
            "Put the picked element into the panel",
            "feature",
        ),
        |s, args| {
            let (element, _) = super::pick::element_of(args).map_err(failed)?;
            crate::panel::take(s, &element).map_err(failed)
        },
    )?;
    add(
        r,
        (
            "panel.pick_node",
            "Pick Object",
            "Put the picked object into the panel",
            "feature",
        ),
        |s, args| {
            if let Some(node) = args.get("node").and_then(Value::as_u64) {
                crate::panel::take_node(s, NodeId(node));
            }
            Ok(())
        },
    )?;
    add(
        r,
        (
            "panel.new_sketch",
            "New Sketch",
            "Sketch a profile for the panel",
            "sketch",
        ),
        |s, args| {
            let field = args.get("field").and_then(Value::as_u64);
            let field = usize::try_from(field.unwrap_or_default()).unwrap_or_default();
            crate::panel::new_sketch(s, field).map_err(failed)
        },
    )?;
    add(
        r,
        (
            "app.close_properties",
            "Close Properties",
            "Close the properties panel",
            "close",
        ),
        |s, _| {
            s.properties = None;
            Ok(())
        },
    )
}

fn confirmations(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "app.confirm_save",
            "Save and Close",
            "Save the changes, then close",
            "save",
        ),
        |s, _| {
            let Some(Confirm::Close(id)) = s.confirm.take() else {
                return Ok(());
            };
            if s.session.active().map(|d| d.id()) != Some(id) {
                let args = Args::from([("doc".to_owned(), Value::from(id.0))]);
                run(s, "doc.activate", &args).map_err(failed)?;
            }
            s.close_after_save = Some(id);
            flows::session(s, "doc.save", &Args::new()).map_err(failed)
        },
    )?;
    add(
        r,
        (
            "app.confirm_discard",
            "Discard and Close",
            "Close and lose the changes",
            "delete",
        ),
        |s, _| {
            let Some(Confirm::Close(id)) = s.confirm.take() else {
                return Ok(());
            };
            let args = Args::from([
                ("doc".to_owned(), Value::from(id.0)),
                ("discard".to_owned(), Value::from(true)),
            ]);
            run(s, "doc.close", &args).map(drop).map_err(failed)
        },
    )?;
    add(
        r,
        (
            "app.confirm_delete",
            "Delete All",
            "Delete the listed nodes",
            "delete",
        ),
        |s, _| match s.confirm.take() {
            Some(Confirm::Delete(nodes)) => flows::delete(s, &nodes, None).map_err(failed),
            Some(Confirm::DeleteDependents { nodes, .. }) => {
                flows::delete(s, &nodes, Some("delete")).map_err(failed)
            }
            _ => Ok(()),
        },
    )?;
    add(
        r,
        (
            "app.confirm_delete_keep",
            "Keep Dependents",
            "Delete only what is selected; what uses it stays and reports what is missing",
            "delete",
        ),
        |s, _| match s.confirm.take() {
            Some(Confirm::DeleteDependents { nodes, .. }) => {
                flows::delete(s, &nodes, Some("keep")).map_err(failed)
            }
            other => {
                s.confirm = other;
                Ok(())
            }
        },
    )?;
    add(
        r,
        (
            "app.confirm_cancel",
            "Keep",
            "Do not close or delete",
            "close",
        ),
        |s, _| {
            s.confirm = None;
            s.close_after_save = None;
            s.quitting = false;
            Ok(())
        },
    )
}

/// Deletes the journal of a file, or of a document that was never saved.
fn discard_recovery(s: &mut AppState, args: &Args) -> Result<(), String> {
    let path = text_arg(args, "path").map(PathBuf::from);
    let journal = text_arg(args, "journal").map(PathBuf::from);
    match (&path, &journal) {
        (Some(path), _) => s
            .session
            .discard_recovery(path)
            .map_err(|e| e.to_string())?,
        (None, Some(journal)) => {
            // Only a file the session lists as a journal is ever removed.
            let known = s.session.recoverable_unsaved().map_err(|e| e.to_string())?;
            if !known.contains(journal) {
                return Err(tr("ui.error.not_a_journal"));
            }
            std::fs::remove_file(journal).map_err(|e| e.to_string())?;
        }
        (None, None) => return Err(tr("ui.error.not_a_journal")),
    }
    s.recovery
        .retain(|r| !(path.is_some() && r.path == path || journal.as_ref() == Some(&r.journal)));
    Ok(())
}
