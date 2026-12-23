//! Commands for the program itself: windows, panels, theme and macros.

use std::path::PathBuf;
use std::time::SystemTime;

use mf_cmd::{Args, CommandError, SettingValue};
use mf_doc::DocKind;
use serde_json::Value;

use super::{Registry, add, failed, set, set_flag, text_arg};
use crate::defaults::THEMES;
use crate::script::Macro;
use crate::state::AppState;
use crate::strings::{tr, tr_args};

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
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
        ("app.show_log", "Log", "Show recent log lines", "log"),
        |s, _| {
            s.log_open = true;
            Ok(())
        },
    )?;
    add(
        r,
        (
            "app.focus_search",
            "Find Command",
            "Put the cursor in the command search",
            "search",
        ),
        |s, _| {
            s.focus_search = true;
            Ok(())
        },
    )?;
    for (id, label, tooltip, by) in [
        (
            "app.next_region",
            "Next Area",
            "Move the keyboard to the next part of the window",
            1,
        ),
        (
            "app.previous_region",
            "Previous Area",
            "Move the keyboard to the previous part of the window",
            -1,
        ),
    ] {
        add(r, (id, label, tooltip, "search"), move |s, _| {
            s.focus.cycle += by;
            Ok(())
        })?;
    }
    add(
        r,
        (
            "view.toggle_contrast",
            "High Contrast",
            "Turn high contrast on or off",
            "theme",
        ),
        |s, _| {
            let on = s.config.settings.get_bool("ui.high_contrast");
            let value = SettingValue::Bool(!on.unwrap_or_default());
            set(s, "ui.high_contrast", value)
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
            set(s, "ui.theme", SettingValue::Choice(next.to_owned()))
        },
    )?;
    macros(r)
}

fn macros(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "tools.record_macro",
            "Record",
            "Start or stop macro recording",
            "record",
        ),
        |s, args| match s.recording {
            Some(_) => stop(s),
            None => start(s, args),
        },
    )?;
    add(
        r,
        (
            "tools.record_start",
            "Start Recording",
            "Record document commands as a script",
            "record",
        ),
        start,
    )?;
    add(
        r,
        (
            "tools.record_stop",
            "Stop Recording",
            "Write the recorded script",
            "record",
        ),
        |s, _| stop(s),
    )
}

/// A new document that nothing has happened to yet would be missing from a
/// replay, so its creation starts the script.
fn prologue(s: &AppState, recording: &mut Macro) {
    let Some(open) = s.session.active() else {
        return;
    };
    let doc = open.document();
    if open.path().is_some() || open.is_dirty() || !doc.undo_stack_names().is_empty() {
        return;
    }
    let id = match doc.kind() {
        DocKind::Product => "doc.new_product",
        _ => "doc.new_part",
    };
    let args = Args::from([("name".to_owned(), Value::from(doc.name()))]);
    recording.push(id, &args);
}

fn start(s: &mut AppState, args: &Args) -> Result<(), CommandError> {
    if s.recording.is_some() {
        return Err(failed(tr("ui.error.recording")));
    }
    let mut recording = Macro::default();
    recording.path = text_arg(args, "path").map(PathBuf::from);
    prologue(s, &mut recording);
    s.recording = Some(recording);
    s.prompt = tr("ui.prompt.macro_started");
    Ok(())
}

/// Where a script goes when no path was given.
fn default_path(s: &AppState) -> Option<PathBuf> {
    let seconds = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let folder = s.config_dir.as_ref()?.join("macros");
    Some(folder.join(format!("macro-{seconds}.jsonl")))
}

fn stop(s: &mut AppState) -> Result<(), CommandError> {
    let Some(recording) = s.recording.take() else {
        return Ok(());
    };
    let text = recording.text();
    let count = recording.len().to_string();
    let path = recording.path.clone().or_else(|| default_path(s));
    s.last_macro = Some(text.clone());
    let Some(path) = path else {
        s.prompt = tr("ui.prompt.macro_stopped");
        return Ok(());
    };
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text));
    written.map_err(|e| failed(format!("{}: {e}", path.display())))?;
    let shown = path.display().to_string();
    s.prompt = tr_args(
        "ui.prompt.macro_saved",
        &[("path", &shown), ("count", &count)],
    );
    s.notify(s.prompt.clone());
    Ok(())
}
