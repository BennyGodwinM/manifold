//! Commands for the program itself: windows, panels, theme and macros.

use mf_cmd::{CommandError, SettingValue};

use super::{Registry, add, set, set_flag};
use crate::defaults::THEMES;
use crate::strings::tr;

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
            s.prompt = tr(if s.recording {
                "ui.prompt.macro_started"
            } else {
                "ui.prompt.macro_stopped"
            });
            Ok(())
        },
    )
}
