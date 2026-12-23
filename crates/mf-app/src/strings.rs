//! The app's side of the string table. All user-visible text is looked up here;
//! English is registered in code (commands and settings register theirs where
//! they are defined).

use mf_diag::i18n;

/// Keys asked for that had no text; checked by the tests.
#[cfg(test)]
static MISSING: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// The text of `key`.
pub fn tr(key: &str) -> String {
    tr_args(key, &[])
}

/// The text of `key` with `{name}` placeholders filled from `args`.
pub fn tr_args(key: &str, args: &[(&str, &str)]) -> String {
    let text = i18n::tr_args(key, args);
    #[cfg(test)]
    if text == key {
        MISSING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned());
    }
    text
}

/// Register one string built at run time.
pub fn register(key: &str, english: &str) {
    i18n::register(&[(key, english)]);
}

#[cfg(test)]
pub fn missing() -> Vec<String> {
    let set = MISSING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set.iter().cloned().collect()
}

/// Register the English text of the shell. Safe to call more than once.
pub fn register_all() {
    i18n::register(ENGLISH);
}

const ENGLISH: &[(&str, &str)] = &[
    // Top bar, tabs, action bar, status.
    ("cmd.workbench.tooltip", "Switch to the {name} workbench"),
    ("ui.workbenches", "Workbenches"),
    ("ui.compass", "Compass: switch workbench"),
    ("ui.search.hint", "Search commands"),
    ("ui.tab.close", "Close"),
    ("ui.action_bar.expand", "Expand the action bar"),
    ("ui.action_bar.collapse", "Collapse the action bar"),
    ("ui.status.selected", "{count} selected"),
    ("ui.status.recording", "REC"),
    // Prompts.
    ("ui.prompt.idle", "Select an object or a command"),
    ("ui.prompt.unavailable", "{label}: not available yet"),
    ("ui.prompt.new_document", "New document {name}"),
    ("ui.prompt.workbench", "Workbench: {name}"),
    ("ui.prompt.macro_started", "Macro recording started"),
    ("ui.prompt.macro_stopped", "Macro recording stopped"),
    ("ui.prompt.pad", "Pad: select a profile and set the length"),
    (
        "ui.prompt.pad_done",
        "Pad of length {length}: geometry is not connected yet",
    ),
    (
        "ui.prompt.open",
        "Loading documents is not connected yet: {path}",
    ),
    (
        "ui.prompt.save",
        "Saving documents is not connected yet: {path}",
    ),
    ("ui.error.command", "Command failed: {error}"),
    ("ui.error.settings_save", "Settings not saved: {error}"),
    (
        "ui.error.settings_copied",
        "Settings unreadable, copied to {path}",
    ),
    (
        "ui.error.settings_unreadable",
        "Settings unreadable: {error}",
    ),
    ("ui.error.binding", "Key not bound: {error}"),
    ("doc.default_name", "Part{number}"),
    // Parameter panels and help.
    ("ui.ok", "OK"),
    ("ui.cancel", "Cancel"),
    ("ui.preview", "Preview"),
    ("ui.close", "Close"),
    ("panel.pad.title", "Pad Definition"),
    ("panel.pad.length", "Length"),
    ("panel.pad.type", "Type"),
    ("panel.pad.mirrored", "Mirrored extent"),
    ("choice.Dimension", "Dimension"),
    ("choice.Up to next", "Up to next"),
    ("choice.Up to plane", "Up to plane"),
    ("ui.help.title", "Help"),
    (
        "ui.help.intro",
        "Compass (top left): switch workbench. Search: run any command.",
    ),
    (
        "ui.help.tree",
        "Tree: click selects, Ctrl+click adds, double-click renames.",
    ),
    // Preferences.
    ("ui.prefs.title", "Preferences"),
    ("ui.prefs.search", "Search settings and commands"),
    ("ui.prefs.reset", "Reset"),
    ("ui.prefs.reset_all", "Reset all"),
    ("ui.prefs.keys", "Key bindings"),
    ("ui.prefs.no_key", "none"),
    ("ui.prefs.clear", "Clear"),
    ("ui.prefs.press", "Press keys…"),
    ("ui.prefs.clash", "Also used by {commands}"),
    // Viewport.
    ("ui.viewport.name", "3-D viewport"),
    (
        "ui.viewport.unavailable",
        "3-D view unavailable: no graphics device",
    ),
    ("ui.viewport.render_error", "3-D view: {error}"),
    ("ui.triad.hint", "View along the {axis} axis"),
    ("ui.stats.frame", "Frame {ms} ms (CPU)"),
    ("ui.stats.draws", "Draw calls {count}"),
    ("ui.stats.instances", "Instances {drawn} / {total}"),
    ("ui.stats.triangles", "Triangles {count}"),
    ("ui.stats.renders", "Renders {count}"),
    // Log viewer and crash notice.
    ("ui.log.title", "Log"),
    ("ui.log.level", "Level"),
    ("ui.log.empty", "No lines at this level."),
    ("ui.log.file", "File: {path}"),
    ("ui.crash.title", "Manifold closed unexpectedly"),
    ("ui.crash.intro", "A crash report was written on {time}."),
    ("ui.crash.unreadable", "The crash report could not be read."),
    ("ui.crash.path", "Report: {path}"),
    // File dialogs.
    ("ui.files.open", "Open"),
    ("ui.files.save", "Save As"),
    ("ui.files.filter", "Manifold documents"),
    ("ui.files.path", "Folder or file path"),
    ("ui.files.name", "File name"),
    ("ui.files.up", "Up one folder"),
    ("ui.files.go", "Go"),
    ("ui.files.recent", "Recent folders"),
    ("ui.files.empty", "No folders or documents here."),
    ("ui.files.overwrite", "{name} already exists. Replace it?"),
    ("ui.files.replace", "Replace"),
    ("ui.files.keep", "Keep"),
    ("ui.files.missing", "{path} does not exist"),
    ("ui.files.no_name", "Enter a file name"),
    ("ui.files.unreadable", "Cannot read the folder: {error}"),
    ("cli.help", crate::cli::HELP),
];
