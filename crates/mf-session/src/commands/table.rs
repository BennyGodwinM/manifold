//! The table of commands and the registry built from it.

use super::*;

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
