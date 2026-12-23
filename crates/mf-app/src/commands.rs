//! The commands of the shell. Buttons, search, shortcuts, `--run` and macro
//! replay all go through these.

use mf_cmd::{ActionBarLayout, Args, CommandError, CommandMeta, CommandRegistry, SettingValue};
use serde_json::Value;

use crate::defaults::THEMES;
use crate::layout::panels::{CommandPanel, Field};
use crate::state::AppState;

pub type Registry = CommandRegistry<AppState>;

/// `(id, label, tooltip, icon)`
type Row = (&'static str, &'static str, &'static str, &'static str);

/// Commands that only announce themselves until their feature exists.
const STUBS: &[Row] = &[
    ("file.open", "Open", "Open a document", "open"),
    ("file.save", "Save", "Save the document", "save"),
    (
        "file.save_as",
        "Save As",
        "Save under another name",
        "save_as",
    ),
    ("edit.undo", "Undo", "Undo the last change", "undo"),
    ("edit.redo", "Redo", "Redo the undone change", "redo"),
    (
        "view.fit_all",
        "Fit All",
        "Fit the model in the view",
        "fit_all",
    ),
    ("view.front", "Front", "Front view", "view_front"),
    ("view.back", "Back", "Back view", "view_back"),
    ("view.left", "Left", "Left view", "view_left"),
    ("view.right", "Right", "Right view", "view_right"),
    ("view.top", "Top", "Top view", "view_top"),
    ("view.bottom", "Bottom", "Bottom view", "view_bottom"),
    ("view.iso", "Isometric", "Isometric view", "view_iso"),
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
    let mut r = Registry::new();
    for &(id, label, tooltip, icon) in STUBS {
        add(&mut r, (id, label, tooltip, icon), move |s, _| {
            s.prompt = format!("{label}: not available yet");
            Ok(())
        })?;
    }
    documents(&mut r)?;
    editing(&mut r)?;
    interface(&mut r)?;
    for bench in &layout.workbenches {
        let (id, label) = (bench.id.clone(), bench.label.clone());
        let meta = CommandMeta::new(
            &format!("workbench.{id}"),
            &label,
            &format!("Switch to the {label} workbench"),
            &id,
        );
        r.register(meta, move |s, _| {
            s.workbench = id.clone();
            s.prompt = format!("Workbench: {label}");
            Ok(())
        })?;
    }
    pad(&mut r)?;
    Ok(r)
}

fn add(
    r: &mut Registry,
    (id, label, tooltip, icon): Row,
    handler: impl Fn(&mut AppState, &Args) -> Result<(), CommandError> + 'static,
) -> Result<(), CommandError> {
    r.register(CommandMeta::new(id, label, tooltip, icon), handler)
}

fn documents(r: &mut Registry) -> Result<(), CommandError> {
    add(r, ("file.new", "New", "New part", "new"), |s, _| {
        s.new_document();
        s.prompt = format!("New document {}", s.document_name());
        Ok(())
    })?;
    add(r, ("app.quit", "Quit", "Close Manifold", "quit"), |s, _| {
        s.quit = true;
        Ok(())
    })
}

fn editing(r: &mut Registry) -> Result<(), CommandError> {
    let has_selection = |s: &AppState| !s.tree.selection().is_empty();
    for (id, label, tooltip, icon) in [
        ("edit.cut", "Cut", "Cut the selection", "cut"),
        ("edit.copy", "Copy", "Copy the selection", "copy"),
        ("edit.delete", "Delete", "Delete the selection", "delete"),
    ] {
        r.register_when(
            CommandMeta::new(id, label, tooltip, icon),
            has_selection,
            move |s, _| {
                s.clipboard |= id != "edit.delete";
                s.prompt = format!("{label}: not available yet");
                Ok(())
            },
        )?;
    }
    r.register_when(
        CommandMeta::new("edit.paste", "Paste", "Paste", "paste"),
        |s| s.clipboard,
        |s, _| {
            s.prompt = "Paste: not available yet".to_owned();
            Ok(())
        },
    )?;
    r.register_when(
        CommandMeta::new(
            "view.hide_show",
            "Hide/Show",
            "Hide or show the selection",
            "hide_show",
        ),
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
            Ok(())
        },
    )?;
    add(
        r,
        ("tree.rename", "Rename", "Rename a tree node", "feature"),
        |s, args| {
            let bad = |name: &str| CommandError::BadArgument {
                name: name.to_owned(),
                reason: "missing or invalid".to_owned(),
            };
            let id = args
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| bad("id"))?;
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("name"))?;
            if s.tree.rename(id, name) {
                Ok(())
            } else {
                Err(bad("name"))
            }
        },
    )
}

fn set_flag(s: &mut AppState, id: &str) -> Result<(), CommandError> {
    let value = SettingValue::Bool(!s.flag(id));
    s.config
        .settings
        .set(id, value)
        .map_err(|e| CommandError::Failed(e.to_string()))
}

fn interface(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "app.preferences",
            "Preferences",
            "Edit every setting and key binding",
            "settings",
        ),
        |s, _| {
            s.prefs_open = true;
            Ok(())
        },
    )?;
    add(
        r,
        ("app.help", "Help", "Shortcuts and basics", "help"),
        |s, _| {
            s.help_open = true;
            Ok(())
        },
    )?;
    add(
        r,
        (
            "view.toggle_tree",
            "Tree",
            "Show or hide the specification tree",
            "tree_toggle",
        ),
        |s, _| set_flag(s, "tree.visible"),
    )?;
    add(
        r,
        (
            "view.toggle_action_bar",
            "Action Bar",
            "Show or hide the action bar",
            "action_bar",
        ),
        |s, _| set_flag(s, "action_bar.visible"),
    )?;
    add(
        r,
        (
            "view.switch_theme",
            "Theme",
            "Switch between OLED and light",
            "theme",
        ),
        |s, _| {
            let next = if s.theme() == THEMES[0] {
                THEMES[1]
            } else {
                THEMES[0]
            };
            s.theme_override = None;
            s.config
                .settings
                .set("ui.theme", SettingValue::Choice(next.to_owned()))
                .map_err(|e| CommandError::Failed(e.to_string()))
        },
    )?;
    add(
        r,
        (
            "tools.record_macro",
            "Record",
            "Start or stop macro recording",
            "record",
        ),
        |s, _| {
            s.recording = !s.recording;
            s.prompt = if s.recording {
                "Macro recording started"
            } else {
                "Macro recording stopped"
            }
            .to_owned();
            Ok(())
        },
    )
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
                    "Pad Definition",
                    vec![
                        Field::number("length", "Length", 20.0, unit),
                        Field::choice("type", "Type", &["Dimension", "Up to next", "Up to plane"]),
                        Field::toggle("mirrored", "Mirrored extent", false),
                    ],
                ));
                s.prompt = "Pad: select a profile and set the length".to_owned();
                return Ok(());
            };
            let length = length
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .ok_or_else(|| CommandError::BadArgument {
                    name: "length".to_owned(),
                    reason: "must be a positive number".to_owned(),
                })?;
            s.prompt = format!("Pad of length {length}: geometry is not connected yet");
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults;
    use crate::icons;

    fn parts() -> (Registry, AppState) {
        let config = mf_cmd::UserConfig::new(
            defaults::settings().unwrap(),
            Default::default(),
            defaults::action_bar(),
        );
        (
            registry(&defaults::action_bar()).unwrap(),
            AppState::new(config),
        )
    }

    #[test]
    fn layout_and_shortcuts_name_registered_commands() {
        let (r, _) = parts();
        let known = |id: &str| r.meta(id).is_some();
        assert!(defaults::action_bar().unknown_commands(known).is_empty());
        for (id, shortcut) in defaults::SHORTCUTS {
            assert!(known(id), "{id}");
            assert!(shortcut.parse::<mf_cmd::Shortcut>().is_ok(), "{shortcut}");
        }
        for meta in r.list() {
            assert!(icons::exists(&meta.icon), "{}", meta.icon);
        }
    }

    #[test]
    fn theme_switch_and_tree_toggle_change_settings() {
        let (r, mut s) = parts();
        r.execute("view.switch_theme", &mut s, &Args::new())
            .unwrap();
        assert_eq!(s.theme(), "light");
        r.execute("view.toggle_tree", &mut s, &Args::new()).unwrap();
        assert!(!s.flag("tree.visible"));
    }
}
