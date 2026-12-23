//! The commands of the shell. Buttons, search, shortcuts, `--run` and macro
//! replay all go through these.

mod files;
mod interface;
#[cfg(test)]
mod tests;
mod view;

use mf_cmd::{ActionBarLayout, Args, CommandError, CommandMeta, CommandRegistry, SettingValue};
use serde_json::Value;

use crate::layout::panels::{CommandPanel, Field};
use crate::state::AppState;
use crate::strings::{self, tr, tr_args};

pub type Registry = CommandRegistry<AppState>;

/// `(id, label, tooltip, icon)`; the English text is registered as
/// `cmd.<id>.label` and `cmd.<id>.tooltip`.
type Row = (&'static str, &'static str, &'static str, &'static str);

/// Commands that only announce themselves until their feature exists.
const STUBS: &[Row] = &[
    ("edit.undo", "Undo", "Undo the last change", "undo"),
    ("edit.redo", "Redo", "Redo the undone change", "redo"),
    (
        "part.sketch",
        "Sketch",
        "Draw a sketch on a plane",
        "sketch",
    ),
    (
        "part.pocket",
        "Pocket",
        "Remove material along a direction",
        "pocket",
    ),
    ("part.shaft", "Shaft", "Revolve a profile", "shaft"),
    (
        "part.groove",
        "Groove",
        "Remove a revolved profile",
        "groove",
    ),
    ("part.hole", "Hole", "Drill a hole", "hole"),
    ("part.plane", "Plane", "Create a reference plane", "plane"),
    ("part.point", "Point", "Create a reference point", "point"),
    ("part.line", "Line", "Create a reference line", "line"),
    ("part.translate", "Translate", "Move a body", "translate"),
    (
        "part.rotate",
        "Rotate",
        "Turn a body about an axis",
        "rotate",
    ),
    ("part.scale", "Scale", "Resize a body", "scale"),
    ("part.mirror", "Mirror", "Mirror about a plane", "mirror"),
    (
        "part.pattern",
        "Pattern",
        "Repeat features in a pattern",
        "pattern",
    ),
    ("part.fillet", "Edge Fillet", "Round edges", "fillet"),
    ("part.chamfer", "Chamfer", "Bevel edges", "chamfer"),
    ("part.shell", "Shell", "Hollow a body", "shell"),
    ("part.draft", "Draft", "Taper faces", "draft"),
    (
        "review.measure",
        "Measure",
        "Measure distances and angles",
        "measure",
    ),
    (
        "review.section",
        "Section",
        "Cut the view with a plane",
        "section",
    ),
    (
        "asm.component",
        "Component",
        "Insert a component",
        "component",
    ),
    (
        "asm.constraint",
        "Constraint",
        "Constrain two components",
        "constraint",
    ),
];

pub fn registry(layout: &ActionBarLayout) -> Result<Registry, CommandError> {
    strings::register_all();
    let mut r = Registry::new();
    files::register(&mut r)?;
    for &row in STUBS {
        add(&mut r, row, move |s, _| {
            s.prompt = unavailable(row.0);
            Ok(())
        })?;
    }
    documents(&mut r)?;
    view::register(&mut r)?;
    editing(&mut r)?;
    interface::register(&mut r)?;
    workbenches(&mut r, layout)?;
    pad(&mut r)?;
    Ok(r)
}

/// The command's translated name.
fn label(id: &str) -> String {
    tr(&format!("cmd.{id}.label"))
}

fn unavailable(id: &str) -> String {
    tr_args("ui.prompt.unavailable", &[("label", &label(id))])
}

fn meta((id, english, tooltip, icon): Row) -> CommandMeta {
    let tooltip_key = format!("cmd.{id}.tooltip");
    strings::register(&format!("cmd.{id}.label"), english);
    strings::register(&tooltip_key, tooltip);
    CommandMeta::new(id, &label(id), &tr(&tooltip_key), icon)
}

fn add(
    r: &mut Registry,
    row: Row,
    handler: impl Fn(&mut AppState, &Args) -> Result<(), CommandError> + 'static,
) -> Result<(), CommandError> {
    r.register(meta(row), handler)
}

fn bad_argument(name: &str) -> CommandError {
    CommandError::BadArgument {
        name: name.to_owned(),
        reason: "missing or invalid".to_owned(),
    }
}

fn workbenches(r: &mut Registry, layout: &ActionBarLayout) -> Result<(), CommandError> {
    for bench in &layout.workbenches {
        strings::register(&format!("bench.{}", bench.id), &bench.label);
        for section in &bench.sections {
            strings::register(
                &format!("section.{}.{}", bench.id, section.id),
                &section.label,
            );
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

fn documents(r: &mut Registry) -> Result<(), CommandError> {
    add(r, ("file.new", "New", "New part", "new"), |s, _| {
        s.new_document();
        s.prompt = tr_args("ui.prompt.new_document", &[("name", s.document_name())]);
        Ok(())
    })?;
    add(r, ("app.quit", "Quit", "Close Manifold", "quit"), |s, _| {
        s.quit = true;
        Ok(())
    })
}

fn editing(r: &mut Registry) -> Result<(), CommandError> {
    let has_selection = |s: &AppState| !s.tree.selection().is_empty();
    for row in [
        ("edit.cut", "Cut", "Cut the selection", "cut"),
        ("edit.copy", "Copy", "Copy the selection", "copy"),
        ("edit.delete", "Delete", "Delete the selection", "delete"),
    ] {
        r.register_when(meta(row), has_selection, move |s, _| {
            s.clipboard |= row.0 != "edit.delete";
            s.prompt = unavailable(row.0);
            Ok(())
        })?;
    }
    r.register_when(
        meta(("edit.paste", "Paste", "Paste", "paste")),
        |s| s.clipboard,
        |s, _| {
            s.prompt = unavailable("edit.paste");
            Ok(())
        },
    )?;
    r.register_when(
        meta((
            "view.hide_show",
            "Hide/Show",
            "Hide or show the selection",
            "hide_show",
        )),
        has_selection,
        |s, _| {
            for id in s.tree.selection() {
                let visible = s.tree.node(id).is_some_and(|n| n.visible);
                s.tree.set_visible(id, !visible);
            }
            Ok(())
        },
    )?;
    add(
        r,
        ("edit.deselect", "Deselect", "Clear the selection", "close"),
        |s, _| {
            s.tree.clear_selection();
            s.scene.report_pick(None, false);
            Ok(())
        },
    )?;
    add(
        r,
        (
            "edit.select",
            "Select",
            "Select a part of the view; without an id, the next one",
            "feature",
        ),
        select,
    )?;
    add(
        r,
        ("tree.rename", "Rename", "Rename a tree node", "feature"),
        |s, args| {
            let id = args
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| bad_argument("id"))?;
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| bad_argument("name"))?;
            if s.tree.rename(id, name) {
                Ok(())
            } else {
                Err(bad_argument("name"))
            }
        },
    )
}

/// `id` 0 is empty space; `toggle` adds to or removes from the selection.
fn select(s: &mut AppState, args: &Args) -> Result<(), CommandError> {
    let toggle = args.get("toggle").and_then(Value::as_bool).unwrap_or(false);
    let id = match args.get("id") {
        Some(value) => value
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| bad_argument("id"))?,
        None => {
            let parts = s.scene.instances();
            let after = parts.iter().rposition(|i| i.selected).map_or(0, |n| n + 1);
            parts
                .iter()
                .cycle()
                .skip(after)
                .take(parts.len())
                .find(|i| i.visible)
                .map_or(0, |i| i.pick_id)
        }
    };
    s.scene.report_pick((id != 0).then_some(id), toggle);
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
        .map_err(|e| CommandError::Failed(e.to_string()))
}

/// The demo command with a parameter panel: without arguments it asks for
/// them, with arguments it applies them.
fn pad(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        ("part.pad", "Pad", "Extrude a profile", "pad"),
        |s, args| {
            let Some(length) = args.get("length") else {
                let unit = s.config.settings.get_str("units.length").unwrap_or("mm");
                s.panel = Some(CommandPanel::new(
                    "part.pad",
                    &tr("panel.pad.title"),
                    vec![
                        Field::number("length", &tr("panel.pad.length"), 20.0, unit),
                        Field::choice(
                            "type",
                            &tr("panel.pad.type"),
                            &["Dimension", "Up to next", "Up to plane"],
                        ),
                        Field::toggle("mirrored", &tr("panel.pad.mirrored"), false),
                    ],
                ));
                s.prompt = tr("ui.prompt.pad");
                return Ok(());
            };
            let length = length
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .ok_or_else(|| CommandError::BadArgument {
                    name: "length".to_owned(),
                    reason: "must be a positive number".to_owned(),
                })?;
            s.prompt = tr_args("ui.prompt.pad_done", &[("length", &length.to_string())]);
            Ok(())
        },
    )
}
