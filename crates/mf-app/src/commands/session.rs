//! One adapter that puts every command of the session into the registry.

use mf_cmd::CommandError;
use mf_session::command_table;

use super::{Registry, failed, flows, meta};

/// The shell's icon for a session command's icon name.
fn icon(name: &str) -> &'static str {
    match name {
        "new-part" => "new",
        "new-product" => "product",
        "open" | "recover" => "open",
        "save" => "save",
        "save-as" => "save_as",
        "close" => "close",
        "window" => "part",
        "design" => "part_design",
        "undo" => "undo",
        "redo" => "redo",
        "delete" => "delete",
        "suppress" => "close",
        "in_work" => "part_design",
        "visibility" => "hide_show",
        "instance" => "component",
        "refresh" => "rotate",
        "measure" | "debug" => "measure",
        _ => "feature",
    }
}

/// Text the shell words differently from the session.
fn wording(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "product.insert_instance" => Some((
            "Existing Component",
            "Place an existing part file in the product",
        )),
        "node.set_visible" => Some(("Hide/Show", "Hide or show the selection")),
        // Scripting commands, named apart from the buttons that ask first.
        "sketch.create" => Some(("Create Sketch", "Create a sketch on a given support")),
        "hole.create" => Some(("Create Hole", "Create a hole from given values")),
        "sketch.edit" => Some(("Change Sketch", "Change the contents of a sketch")),
        "feature.set_param" => Some(("Change Parameter", "Set a value of a feature")),
        "param.create" => Some(("Create Parameter", "Create a parameter from given values")),
        "param.delete" => Some(("Remove Parameter", "Remove a parameter by name")),
        "select.set" => Some(("Set Selection", "Replace the selection")),
        _ => None,
    }
}

/// The command table lives for the whole program, so its text can too.
fn keep(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    for command in command_table() {
        let id = keep(command.meta.id);
        let (label, tooltip) =
            wording(id).unwrap_or_else(|| (keep(command.meta.label), keep(command.meta.tooltip)));
        let row = (id, label, tooltip, icon(&command.meta.icon));
        r.register(meta(row), move |s, args| {
            flows::session(s, id, args).map_err(failed)
        })?;
    }
    Ok(())
}
