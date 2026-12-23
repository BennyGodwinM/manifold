//! The commands on parameters and relations.

use mf_cmd::{Args, CommandError};
use serde_json::Value;

use super::{Registry, add, failed, text_arg};
use crate::doc::run::run;
use crate::knowledge::{Item, dialog};
use crate::state::AppState;
use crate::strings::tr;

/// Deletes the parameter or formula of the chosen tree row.
pub fn delete_chosen(s: &mut AppState) -> Result<(), String> {
    let item = s.tree.chosen.and_then(|id| s.tree.item(id)).cloned();
    match item {
        Some(Item::Parameter(name)) => {
            let args = Args::from([("name".to_owned(), Value::from(name))]);
            run(s, "param.delete", &args)?;
        }
        Some(Item::Relation { node, param, user }) => {
            let mut args = Args::from([("name".to_owned(), Value::from(param))]);
            if user {
                run(s, "param.clear_formula", &args)?;
            } else {
                args.insert("node".to_owned(), Value::from(node.0));
                run(s, "feature.clear_formula", &args)?;
            }
        }
        _ => return Err(tr("ui.error.select_first")),
    }
    s.tree.chosen = None;
    Ok(())
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "knowledge.new",
            "New Parameter",
            "Create a user parameter",
            "parameter",
        ),
        |s, _| dialog::new(s).map_err(failed),
    )?;
    add(
        r,
        (
            "knowledge.edit",
            "Edit Parameter",
            "Change a parameter's name, value or formula",
            "parameter",
        ),
        |s, args| {
            let name = text_arg(args, "name").unwrap_or_default().to_owned();
            dialog::edit(s, &name).map_err(failed)
        },
    )?;
    add(
        r,
        (
            "knowledge.delete",
            "Delete Parameter",
            "Delete the chosen parameter, or clear the chosen formula",
            "delete",
        ),
        |s, _| delete_chosen(s).map_err(failed),
    )?;
    add(
        r,
        ("knowledge.ok", "OK", "Accept the parameter", "parameter"),
        |s, _| {
            dialog::ok(s);
            Ok(())
        },
    )?;
    add(
        r,
        ("knowledge.cancel", "Cancel", "Leave the parameter", "close"),
        |s, _| {
            s.knowledge = None;
            Ok(())
        },
    )
}
