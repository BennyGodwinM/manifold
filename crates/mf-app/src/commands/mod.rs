//! The commands of the shell. Buttons, search, shortcuts, `--run`, scripts and
//! macro replay all go through these. Every command of the session is here
//! under its own id.

pub mod editing;
pub mod flows;
mod interface;
mod knowledge;
pub mod parts;
pub mod pick;
mod session;
pub mod sketch;
mod sketch_edit;
#[cfg(test)]
mod tests;
mod view;

use mf_cmd::{ActionBarLayout, Args, CommandError, CommandMeta, CommandRegistry, SettingValue};
use serde_json::Value;

use crate::defaults::{SKETCHER, sketcher_bench};
use crate::state::AppState;
use crate::strings::{self, tr, tr_args};

pub type Registry = CommandRegistry<AppState>;

/// Commands that need arguments: scripts, macros and other widgets call them;
/// command search does not list them.
const SCRIPTED: &[&str] = &[
    "doc.activate",
    "doc.recover",
    "doc.discard_recovery",
    "feature.insert",
    "feature.set_param",
    "feature.set_params",
    "feature.delete_many",
    "feature.reorder",
    "feature.set_formula",
    "feature.clear_formula",
    "sketch.create",
    "sketch.edit",
    "sketch.measure",
    "sketch.frame",
    "sketch.support_at",
    "sketch.set_formula",
    "sketch.name_dimension",
    "sketch.annotate",
    "sketch.check_formula",
    "sketch.select",
    "sketch.select_constraints",
    "sketch.hover",
    "sketch.click",
    "sketch.constrain",
    "sketch.set_dimension",
    "sketch.analysis.select",
    "select.set",
    "select.add",
    "param.create",
    "param.set",
    "param.clear_formula",
    "param.rename",
    "param.delete",
    "hole.create",
    "panel.pick",
    "panel.pick_node",
    "panel.new_sketch",
    "pick.select",
    "pick.node",
];

/// Whether command search offers a command now: it takes no arguments, and it
/// belongs to what is open. Commands of the Sketcher and of the dialogs are
/// offered only there, so that no two listed commands share a label.
pub fn listed(state: &AppState, id: &str) -> bool {
    if SCRIPTED.contains(&id) {
        return false;
    }
    let sketching = state.sketch.is_some();
    match id {
        "sketch.enter" => !sketching,
        "feature.delete" => !sketching,
        "panel.ok" | "panel.cancel" | "panel.preview" => state.panel.is_some(),
        "knowledge.ok" | "knowledge.cancel" => state.knowledge.is_some(),
        _ if id.starts_with("sketch.") => sketching,
        _ if id.starts_with("part.") || id.starts_with("asm.") => !sketching,
        _ => true,
    }
}

/// `(id, label, tooltip, icon)`; the English text is registered as
/// `cmd.<id>.label` and `cmd.<id>.tooltip`.
type Row = (&'static str, &'static str, &'static str, &'static str);

pub fn registry(layout: &ActionBarLayout) -> Result<Registry, CommandError> {
    strings::register_all();
    let mut r = Registry::new();
    session::register(&mut r)?;
    parts::register(&mut r)?;
    view::register(&mut r)?;
    editing::register(&mut r)?;
    sketch::register(&mut r)?;
    sketch_edit::register(&mut r)?;
    pick::register(&mut r)?;
    knowledge::register(&mut r)?;
    interface::register(&mut r)?;
    workbenches(&mut r, layout)?;
    Ok(r)
}

fn meta((id, english, tooltip, icon): Row) -> CommandMeta {
    let label_key = format!("cmd.{id}.label");
    let tooltip_key = format!("cmd.{id}.tooltip");
    strings::register(&label_key, english);
    strings::register(&tooltip_key, tooltip);
    CommandMeta::new(id, &tr(&label_key), &tr(&tooltip_key), icon)
}

fn add(
    r: &mut Registry,
    row: Row,
    handler: impl Fn(&mut AppState, &Args) -> Result<(), CommandError> + 'static,
) -> Result<(), CommandError> {
    r.register(meta(row), handler)
}

/// A failure with a message for the user.
fn failed(message: String) -> CommandError {
    CommandError::Failed(message)
}

fn text_arg<'a>(args: &'a Args, name: &str) -> Option<&'a str> {
    args.get(name).and_then(Value::as_str)
}

fn workbenches(r: &mut Registry, layout: &ActionBarLayout) -> Result<(), CommandError> {
    // A saved arrangement may not know the Sketcher yet.
    let mut benches = layout.workbenches.clone();
    if !benches.iter().any(|b| b.id == SKETCHER) {
        benches.push(sketcher_bench());
    }
    for bench in &benches {
        strings::register(&format!("bench.{}", bench.id), &bench.label);
        for section in &bench.sections {
            strings::register(
                &format!("section.{}.{}", bench.id, section.id),
                &section.label,
            );
        }
        // The Sketcher is entered through a sketch, not from the compass.
        if bench.id == SKETCHER {
            continue;
        }
        let id = bench.id.clone();
        let name = tr(&format!("bench.{id}"));
        let tooltip = tr_args("cmd.workbench.tooltip", &[("name", &name)]);
        let meta = CommandMeta::new(&format!("workbench.{id}"), &name, &tooltip, &id);
        r.register(meta, move |s, _| {
            s.workbench = id.clone();
            s.prompt = tr_args("ui.prompt.workbench", &[("name", &name)]);
            Ok(())
        })?;
    }
    Ok(())
}

/// Flip a boolean setting.
fn set_flag(s: &mut AppState, id: &str) -> Result<(), CommandError> {
    let value = SettingValue::Bool(!s.flag(id));
    set(s, id, value)
}

fn set(s: &mut AppState, id: &str, value: SettingValue) -> Result<(), CommandError> {
    s.config
        .settings
        .set(id, value)
        .map_err(|e| failed(e.to_string()))
}
