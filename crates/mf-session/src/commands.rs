//! Every operation by id, for UIs, scripts and macro replay.

use std::path::Path;

use mf_cmd::{Args, CommandError, CommandMeta, CommandRegistry};

use crate::args::Reader;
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
        _ => Err(a.bad("path", "give a path, a journal, or both")),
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

fn delete_many(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.delete_many", a, &["nodes"])?;
    s.delete_many(&a.nodes("nodes")?)
}

fn rename(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.rename", a, &["node", "name"])?;
    s.rename(a.need_node("node")?, a.need_text("name")?)
}

fn delete(s: &mut Session, a: &Args) -> Result<Report, SessionError> {
    let a = Reader::new("feature.delete", a, &["node"])?;
    s.delete(a.need_node("node")?)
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
                .map_err(|_| a.bad(name, "three numbers"))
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
        usize::try_from(n).map_err(|_| a.bad(name, "is too large"))
    };
    let detail = u32::try_from(count("detail", 1)?).map_err(|_| a.bad("detail", "is too large"))?;
    s.stress_product_detailed(count("shapes", 100)?, count("instances", 10_000)?, detail)
}

/// Every command of a session, in menu order.
pub fn command_table() -> Vec<SessionCommand> {
    let c = |id: &str, label: &str, tooltip: &str, icon: &str, run: CommandFn| SessionCommand {
        meta: CommandMeta::new(id, label, tooltip, icon),
        run,
    };
    let mut table = vec![
        c(
            "doc.new_part",
            "New Part",
            "Create a part",
            "new-part",
            new_part,
        ),
        c(
            "doc.new_product",
            "New Product",
            "Create a product",
            "new-product",
            new_product,
        ),
        c("doc.open", "Open", "Open a file", "open", open),
        c("doc.save", "Save", "Save the document", "save", save),
        c(
            "doc.save_as",
            "Save As",
            "Save to a new file",
            "save-as",
            save_as,
        ),
        c("doc.close", "Close", "Close the document", "close", close),
        c(
            "doc.activate",
            "Activate",
            "Switch document",
            "window",
            activate,
        ),
        c(
            "doc.recover",
            "Recover",
            "Recover unsaved work",
            "recover",
            recover,
        ),
        c(
            "doc.design_mode",
            "Design Mode",
            "Build all geometry",
            "design",
            design,
        ),
        c("edit.undo", "Undo", "Undo the last change", "undo", undo),
        c("edit.redo", "Redo", "Redo the change", "redo", redo),
        c(
            "feature.insert",
            "Insert Feature",
            "Add a feature",
            "insert",
            insert,
        ),
        c(
            "feature.set_param",
            "Edit Parameter",
            "Change a value",
            "edit",
            set_param,
        ),
        c(
            "feature.set_params",
            "Edit Parameters",
            "Change several values at once",
            "edit",
            set_params,
        ),
        c(
            "feature.delete_many",
            "Delete Together",
            "Delete nodes that use each other",
            "delete",
            delete_many,
        ),
        c(
            "feature.rename",
            "Rename",
            "Rename a node",
            "rename",
            rename,
        ),
        c(
            "feature.delete",
            "Delete",
            "Delete a node",
            "delete",
            delete,
        ),
        c(
            "feature.suppress",
            "Suppress",
            "Switch a feature off or on",
            "suppress",
            suppress,
        ),
        c(
            "sketch.create",
            "Sketch",
            "Sketch on a plane or planar face",
            "sketch",
            sketch_create,
        ),
        c(
            "sketch.edit",
            "Edit Sketch",
            "Change the contents of a sketch",
            "edit",
            sketch_edit,
        ),
        c(
            "sketch.measure",
            "Measure Sketch",
            "Freedom, state and profiles of a sketch",
            "measure",
            sketch_measure,
        ),
        c(
            "sketch.frame",
            "Sketch Plane",
            "The plane of a sketch",
            "measure",
            sketch_frame,
        ),
        c(
            "sketch.support_at",
            "Face Support",
            "The planar face a ray hits, for a new sketch",
            "measure",
            sketch_support_at,
        ),
        c(
            "part.define_in_work",
            "Define In Work Object",
            "End the body's solid at this feature",
            "in_work",
            define_in_work,
        ),
        c(
            "feature.reorder",
            "Reorder",
            "Move a feature within its body",
            "reorder",
            reorder,
        ),
        c(
            "node.set_visible",
            "Hide/Show",
            "Show or hide a node",
            "visibility",
            set_visible,
        ),
        c(
            "select.set",
            "Select",
            "Replace the selection",
            "select",
            select_set,
        ),
        c(
            "select.add",
            "Add to Selection",
            "Extend the selection",
            "select",
            select_add,
        ),
        c(
            "select.clear",
            "Clear Selection",
            "Select nothing",
            "select",
            select_clear,
        ),
        c(
            "product.insert_instance",
            "Insert Instance",
            "Place a part or definition",
            "instance",
            insert_instance,
        ),
        c(
            "product.refresh",
            "Refresh Links",
            "Read referenced files again",
            "refresh",
            refresh,
        ),
        c(
            "measure.mass_properties",
            "Mass Properties",
            "Volume, area, centroid and inertia",
            "measure",
            mass,
        ),
        c(
            "debug.stress_product",
            "Stress Product",
            "Large test product",
            "debug",
            stress,
        ),
    ];
    table.extend(crate::knowledge::commands());
    table.extend(crate::sketch_annotate::commands());
    table.extend(crate::hole::commands());
    for command in &mut table {
        let shortcut = match command.meta.id.as_str() {
            "doc.open" => "Ctrl+O",
            "doc.save" => "Ctrl+S",
            "edit.undo" => "Ctrl+Z",
            "edit.redo" => "Ctrl+Y",
            "feature.delete" => "Delete",
            _ => continue,
        };
        command.meta.default_shortcut = Some(shortcut.to_owned());
    }
    table
}

/// The table as an `mf-cmd` registry, for key bindings, search and macros.
///
/// # Errors
/// Two commands share an id.
pub fn command_registry() -> Result<CommandRegistry<Session>, CommandError> {
    let mut registry = CommandRegistry::new();
    for SessionCommand { meta, run } in command_table() {
        registry.register(meta, move |session: &mut Session, args: &Args| {
            run(session, args)
                .map(drop)
                .map_err(|e| CommandError::Failed(e.to_string()))
        })?;
    }
    Ok(registry)
}
