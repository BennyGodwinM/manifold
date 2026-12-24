//! Every operation by id, for UIs, scripts and macro replay.

pub use table::{command_registry, command_table};
mod table;

use std::path::Path;

use mf_cmd::{Args, CommandError, CommandMeta, CommandRegistry};
use mf_diag::{msg, msg::Msg};

use crate::args::Reader;
use crate::dependents::Dependents;
use crate::document::DocId;
use crate::error::SessionError;
use crate::session::{Report, Session};

/// The function behind a command.
pub type CommandFn = fn(&mut Session, &Args) -> Result<Report, SessionError>;

/// One command.
pub struct SessionCommand {
    /// Id, label, tooltip, icon and default shortcut.
    pub meta: CommandMeta,
    /// Runs it with JSON arguments.
    pub run: CommandFn,
}

fn new_part(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.new_part", a, &["name"])?;
    s.new_part(a.text("name")?)
}

fn new_product(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.new_product", a, &["name"])?;
    s.new_product(a.text("name")?)
}

fn open(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.open", a, &["path"])?;
    s.open(Path::new(a.need_text("path")?))
}

fn save(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    Reader::new("doc.save", a, &[])?;
    s.save(None)
}

fn save_as(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.save_as", a, &["path"])?;
    s.save_as(Path::new(a.need_text("path")?), None)
}

fn close(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.close", a, &["doc", "discard"])?;
    let doc = a.count("doc")?.map(DocId);
    s.close(doc, a.flag("discard")?.unwrap_or(false))
}

fn activate(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.activate", a, &["doc"])?;
    let doc = a.count("doc")?;
    s.activate(DocId(a.required("doc", doc)?))?;
    Ok(s.report())
}

fn recover(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("doc.recover", a, &["path", "journal"])?;
    match (a.text("path")?, a.text("journal")?) {
        (Some(path), None) => s.recover(Path::new(path)),
        (None, Some(journal)) => s.recover_unsaved(Path::new(journal)),
        (Some(path), Some(journal)) => s.recover_journal(Path::new(path), Path::new(journal)),
        _ => Err(a.bad("path", msg!("session.arg.recover"))),
    }
}

fn design(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    Reader::new("doc.design_mode", a, &[])?;
    s.ensure_design_mode()?;
    Ok(s.report())
}

fn undo(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    Reader::new("edit.undo", a, &[])?;
    s.undo()
}

fn redo(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    Reader::new("edit.redo", a, &[])?;
    s.redo()
}

fn insert(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.insert", a, &["kind", "parent", "params", "name"])?;
    let empty = serde_json::Map::new();
    let params = a.object("params")?.unwrap_or(&empty);
    s.insert_feature(
        a.need_text("kind")?,
        a.node("parent")?,
        params,
        a.text("name")?,
    )
}

fn set_param(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.set_param", a, &["node", "name", "value"])?;
    s.set_parameter(
        a.need_node("node")?,
        a.need_text("name")?,
        a.value("value")?,
    )
}

fn set_params(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.set_params", a, &["node", "params"])?;
    let params = a.object("params")?;
    s.set_parameters(a.need_node("node")?, a.required("params", params)?)
}

/// The `dependents` argument of the deletions; `refuse` without one.
fn dependents(a: &Reader<'_>) -> Result<Dependents, SessionError> {
    let text = a.text("dependents")?;
    text.map_or(Ok(Dependents::Refuse), |t| {
        t.parse().map_err(|e: Msg| a.bad("dependents", e))
    })
}

fn delete_many(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.delete_many", a, &["nodes", "dependents"])?;
    s.delete_with(&a.nodes("nodes")?, dependents(&a)?)
}

fn rename(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.rename", a, &["node", "name"])?;
    s.rename(a.need_node("node")?, a.need_text("name")?)
}

fn delete(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.delete", a, &["node", "dependents"])?;
    s.delete_with(&[a.need_node("node")?], dependents(&a)?)
}

fn suppress(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.suppress", a, &["node", "suppressed"])?;
    s.suppress(a.need_node("node")?, a.flag("suppressed")?.unwrap_or(true))
}

fn sketch_create(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("sketch.create", a, &["support", "parent", "name"])?;
    s.create_sketch(a.value("support")?, a.node("parent")?, a.text("name")?)
}

fn sketch_edit(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("sketch.edit", a, &["node", "ops"])?;
    let ops = a.list("ops")?;
    s.edit_sketch(a.need_node("node")?, ops)
}

fn sketch_measure(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("sketch.measure", a, &["node"])?;
    s.measure_sketch(a.need_node("node")?)
}

fn sketch_frame(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("sketch.frame", a, &["node"])?;
    s.sketch_frame(a.need_node("node")?)
}

fn sketch_support_at(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("sketch.support_at", a, &["node", "origin", "direction"])?;
    let vector = |name: &str| {
        a.value(name).and_then(|v| {
            serde_json::from_value::<[f64; 3]>(v.clone())
                .map(mf_math::DVec3::from_array)
                .map_err(|_| a.bad(name, msg!("session.arg.triple")))
        })
    };
    let (origin, direction) = (vector("origin")?, vector("direction")?);
    s.support_at(a.need_node("node")?, origin, direction)
}

fn define_in_work(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("part.define_in_work", a, &["node"])?;
    s.define_in_work(a.need_node("node")?)
}

fn reorder(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.reorder", a, &["node", "index"])?;
    let node = a.need_node("node")?;
    let index = a.count("index")?;
    let index = a.required("index", index)?;
    s.reorder(node, usize::try_from(index).unwrap_or(usize::MAX))
}

fn set_visible(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("node.set_visible", a, &["node", "visible"])?;
    let visible = a.flag("visible")?;
    s.set_visible(a.need_node("node")?, a.required("visible", visible)?)
}

fn select_set(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("select.set", a, &["nodes"])?;
    s.select(&a.nodes("nodes")?, false)
}

fn select_add(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("select.add", a, &["nodes"])?;
    s.select(&a.nodes("nodes")?, true)
}

fn select_clear(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    Reader::new("select.clear", a, &[])?;
    s.select(&[], false)
}

fn insert_instance(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "product.insert_instance",
        a,
        &["definition", "path", "placement", "parent", "name"],
    )?;
    s.insert_instance(
        a.node("definition")?,
        a.text("path")?,
        a.transform("placement")?,
        a.node("parent")?,
        a.text("name")?,
    )
}

fn refresh(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    Reader::new("product.refresh", a, &[])?;
    s.refresh_links()
}

fn mass(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("measure.mass_properties", a, &["node"])?;
    s.measure(a.need_node("node")?)
}

fn stress(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new(
        "debug.stress_product",
        a,
        &["shapes", "instances", "detail"],
    )?;
    let count = |name, default: u64| -> Result<usize, SessionError> {
        let n = a.count(name)?.unwrap_or(default);
        usize::try_from(n).map_err(|_| a.bad(name, msg!("session.arg.large")))
    };
    let detail = u32::try_from(count("detail", 1)?)
        .map_err(|_| a.bad("detail", msg!("session.arg.large")))?;
    s.stress_product_detailed(count("shapes", 100)?, count("instances", 10_000)?, detail)
}
