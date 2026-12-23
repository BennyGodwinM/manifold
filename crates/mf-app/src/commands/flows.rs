//! What a session command does in the window: asks for a file or a
//! confirmation when called without arguments, and follows up on success.
//! With arguments it is the session command and nothing else.

use std::collections::BTreeSet;
use std::path::PathBuf;

use mf_cmd::Args;
use mf_doc::NodeId;
use mf_session::{DocId, Report};
use serde_json::{Value, json};

use super::text_arg;
use crate::doc::{self, run::run};
use crate::files::{FileRequest, Purpose};
use crate::layout::dialogs::{Confirm, Recoverable};
use crate::layout::properties::Properties;
use crate::state::AppState;
use crate::strings::{tr, tr_args};

/// `{name: value}`.
fn one(name: &str, value: impl Into<Value>) -> Args {
    Args::from([(name.to_owned(), value.into())])
}

pub fn session(s: &mut AppState, id: &str, args: &Args) -> Result<(), String> {
    let has = |name: &str| args.contains_key(name);
    match id {
        "doc.new_part" | "doc.new_product" => new_document(s, id, args),
        "doc.open" if !has("path") => ask(s, Purpose::Open),
        "doc.open" => open(s, args),
        "doc.save" if args.is_empty() && !has_file(s) => ask(s, Purpose::SaveAs),
        "doc.save_as" if !has("path") => ask(s, Purpose::SaveAs),
        "doc.save" | "doc.save_as" => save(s, id, args),
        "doc.close" => close(s, args),
        "doc.recover" => recover(s, args),
        "edit.undo" | "edit.redo" => history(s, id, args),
        "feature.delete" if !has("node") && s.sketch.is_some() => crate::sketcher::delete_chosen(s),
        "feature.delete" if !has("node") && s.tree.chosen.is_some() => {
            super::knowledge::delete_chosen(s)
        }
        "feature.delete" if !has("node") => delete_selected(s),
        "feature.rename" if !has("node") && s.tree.chosen.is_some() => {
            match s.tree.chosen.and_then(|id| s.tree.item(id)).cloned() {
                Some(crate::knowledge::Item::Parameter(name)) => {
                    crate::knowledge::dialog::edit(s, &name)
                }
                _ => Err(crate::strings::tr("ui.error.select_first")),
            }
        }
        "feature.rename" if !has("node") => {
            let node = selected(s)?;
            s.tree.begin_rename(node);
            Ok(())
        }
        "feature.suppress" if !has("node") => toggle_selected(s, id),
        "part.define_in_work" if !has("node") => {
            let node = selected(s)?;
            run(s, id, &one("node", node.0)).map(drop)
        }
        "feature.reorder" if args.is_empty() => Err(tr("ui.error.choose_move")),
        "node.set_visible" if !has("node") => toggle_selected(s, id),
        "feature.set_param" | "feature.set_params" if args.is_empty() => {
            let node = selected(s)?;
            crate::panel::open_edit(s, node)
        }
        "feature.insert" if args.is_empty() => Err(tr("ui.error.choose_feature")),
        "product.insert_instance" if !has("definition") && !has("path") => component(s),
        "measure.mass_properties" => measure(s, args),
        "debug.stress_product" => stress(s, args),
        _ => run(s, id, args).map(drop),
    }
}

fn ask(s: &mut AppState, purpose: Purpose) -> Result<(), String> {
    if purpose == Purpose::SaveAs && s.session.active().is_none() {
        return Err(tr("ui.error.no_document"));
    }
    s.request = Some(FileRequest::new(purpose));
    Ok(())
}

fn has_file(s: &AppState) -> bool {
    s.session.active().is_none_or(|d| d.path().is_some())
}

fn new_document(s: &mut AppState, id: &str, args: &Args) -> Result<(), String> {
    let mut args = args.clone();
    if !args.contains_key("name") {
        let name = s.next_name(id == "doc.new_product");
        args.insert("name".to_owned(), Value::from(name));
    }
    run(s, id, &args)?;
    let name = s.session.active().map(doc::title).unwrap_or_default();
    s.prompt = tr_args("ui.prompt.new_document", &[("name", &name)]);
    Ok(())
}

fn open(s: &mut AppState, args: &Args) -> Result<(), String> {
    let shown = text_arg(args, "path").unwrap_or_default().to_owned();
    let report = run(s, "doc.open", args)
        .map_err(|e| tr_args("ui.error.open", &[("path", &shown), ("error", &e)]))?;
    let path = s.session.active().and_then(|d| d.path()).map(PathBuf::from);
    if let Some(path) = path {
        s.add_recent(&path);
        if report.data["recovery_available"] == json!(true) {
            s.recovery.extend(Recoverable::of_file(&s.session, &path));
        }
    }
    s.prompt = tr_args("ui.prompt.opened", &[("path", &shown)]);
    Ok(())
}

fn save(s: &mut AppState, id: &str, args: &Args) -> Result<(), String> {
    let result = run(s, id, args);
    let waiting = s.close_after_save.take();
    let report = result?;
    let path = report.data["path"].as_str().unwrap_or_default().to_owned();
    s.add_recent(std::path::Path::new(&path));
    s.prompt = tr_args("ui.prompt.saved", &[("path", &path)]);
    if waiting.is_some() && waiting == report.document {
        close_now(s, waiting, false)?;
    }
    Ok(())
}

fn close_now(s: &mut AppState, document: Option<DocId>, discard: bool) -> Result<(), String> {
    let mut args = Args::new();
    if let Some(id) = document {
        args.insert("doc".to_owned(), Value::from(id.0));
    }
    if discard {
        args.insert("discard".to_owned(), Value::from(true));
    }
    run(s, "doc.close", &args).map(drop)
}

/// Unsaved changes are asked about before closing.
fn close(s: &mut AppState, args: &Args) -> Result<(), String> {
    let id = args
        .get("doc")
        .and_then(Value::as_u64)
        .map(DocId)
        .or_else(|| s.session.active().map(|d| d.id()));
    let discard = args.get("discard").and_then(Value::as_bool) == Some(true);
    // A tentative value is not a change to ask about.
    crate::panel::cancel(s);
    let dirty = s
        .session
        .documents()
        .any(|d| Some(d.id()) == id && d.is_dirty());
    match id {
        Some(id) if dirty && !discard && s.interactive => {
            s.confirm = Some(Confirm::Close(id));
            Ok(())
        }
        _ => run(s, "doc.close", args).map(drop),
    }
}

fn recover(s: &mut AppState, args: &Args) -> Result<(), String> {
    run(s, "doc.recover", args)?;
    let path = text_arg(args, "path").map(PathBuf::from);
    let journal = text_arg(args, "journal").map(PathBuf::from);
    s.recovery
        .retain(|r| !(path.is_some() && r.path == path || journal.as_deref() == Some(&r.journal)));
    s.prompt = tr("ui.prompt.recovered");
    Ok(())
}

/// The name of an undo step in the user's words.
pub fn step_name(step: &str) -> String {
    tr(&format!("step.{step}"))
}

fn history(s: &mut AppState, id: &str, args: &Args) -> Result<(), String> {
    let report = run(s, id, args)?;
    let undo = id == "edit.undo";
    s.prompt = match report.data["step"].as_str() {
        Some(step) => {
            let key = if undo {
                "ui.prompt.undone"
            } else {
                "ui.prompt.redone"
            };
            tr_args(key, &[("step", &step_name(step))])
        }
        None => tr(if undo {
            "ui.prompt.no_undo"
        } else {
            "ui.prompt.no_redo"
        }),
    };
    Ok(())
}

/// The first selected node.
fn selected(s: &AppState) -> Result<NodeId, String> {
    let selection = s.selection();
    let first = selection.first().copied();
    first.ok_or_else(|| tr("ui.error.select_first"))
}

fn toggle_selected(s: &mut AppState, id: &str) -> Result<(), String> {
    selected(s)?;
    for node in s.selection() {
        let Some(open) = s.session.active() else {
            break;
        };
        let Some(found) = open.document().node(node) else {
            continue;
        };
        let mut args = one("node", node.0);
        if id == "feature.suppress" {
            args.insert("suppressed".to_owned(), (!found.is_suppressed()).into());
        } else {
            args.insert("visible".to_owned(), (!found.visible).into());
        }
        run(s, id, &args)?;
    }
    Ok(())
}

/// The selected nodes, and everything that would be left referring to them.
fn doomed(s: &AppState) -> (Vec<NodeId>, bool) {
    let Some(open) = s.session.active() else {
        return (Vec::new(), false);
    };
    let doc = open.document();
    let mut nodes: Vec<NodeId> = open
        .selection()
        .iter()
        .copied()
        .filter(|&n| n != doc.root())
        .collect();
    let mut seen = BTreeSet::new();
    let mut stack = nodes.clone();
    let mut needed = false;
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(node) = doc.node(id) else { continue };
        needed |= !node.children.is_empty();
        stack.extend(node.children.iter().copied());
        for user in doc.dependents_of(id) {
            let refers = doc.node(user).is_some_and(|u| {
                u.params.iter().any(|(name, p)| {
                    // A body's in-work object is moved on, not a use.
                    !(name == mf_doc::IN_WORK && doc.is_sequence(user))
                        && p.value.refs().contains(&id)
                })
            });
            if refers {
                needed = true;
                nodes.push(user);
                stack.push(user);
            }
        }
    }
    nodes.sort_unstable();
    nodes.dedup();
    (nodes, needed)
}

fn delete_selected(s: &mut AppState) -> Result<(), String> {
    let (nodes, needed) = doomed(s);
    if nodes.is_empty() {
        return Err(tr("ui.error.select_first"));
    }
    if needed && s.interactive {
        s.confirm = Some(Confirm::Delete(nodes));
        return Ok(());
    }
    delete(s, &nodes)
}

/// Removes these nodes as one step.
pub fn delete(s: &mut AppState, nodes: &[NodeId]) -> Result<(), String> {
    match nodes {
        [node] => run(s, "feature.delete", &one("node", node.0)),
        _ => {
            let ids: Vec<u64> = nodes.iter().map(|n| n.0).collect();
            run(s, "feature.delete_many", &one("nodes", ids))
        }
    }
    .map(drop)
}

/// Asks for a part file to place; the product must have a folder to be
/// relative to.
fn component(s: &mut AppState) -> Result<(), String> {
    let product = s
        .session
        .active()
        .filter(|d| d.document().kind() == mf_doc::DocKind::Product)
        .ok_or_else(|| tr("ui.error.need_product"))?;
    if product.path().is_none() {
        return Err(tr("ui.error.save_product_first"));
    }
    ask(s, Purpose::Component)
}

/// Mass properties of the node asked for. From the interface, something with
/// no solid (a plane, a sketch) stands for the whole part, and a part without
/// one is a plain message saying what to select, not an error.
fn measure(s: &mut AppState, args: &Args) -> Result<(), String> {
    let mut args = args.clone();
    let root = s.session.active().map(|d| d.document().root());
    let asked = args.get("node").and_then(Value::as_u64).map(NodeId);
    let node = asked.or_else(|| s.selection().first().copied()).or(root);
    let mut node = node.ok_or_else(|| tr("ui.error.no_document"))?;
    let measurable = |s: &mut AppState, n: NodeId| s.session.mass_of(n).is_ok();
    if s.interactive && !measurable(s, node) {
        match root.filter(|&r| r != node && measurable(s, r)) {
            Some(r) => node = r,
            None => {
                let name = crate::doc::node_name(&s.session, root.unwrap_or(node));
                let text = tr_args("ui.prompt.nothing_to_measure", &[("name", &name)]);
                s.prompt.clone_from(&text);
                s.notify(text);
                return Ok(());
            }
        }
    }
    args.insert("node".to_owned(), Value::from(node.0));
    let report: Report = run(s, "measure.mass_properties", &args)?;
    s.properties = Some(Properties::measured(node, s.epoch, &report.data));
    Ok(())
}

fn stress(s: &mut AppState, args: &Args) -> Result<(), String> {
    let mut args = args.clone();
    if !args.contains_key("shapes") {
        let shapes = s.config.settings.get_int("debug.stress_shapes");
        args.insert("shapes".to_owned(), Value::from(shapes.unwrap_or(100)));
    }
    run(s, "debug.stress_product", &args).map(drop)
}
