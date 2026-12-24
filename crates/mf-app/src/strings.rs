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
    crate::sketcher::register();
    crate::strings_part::register();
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
    ("ui.prompt.new_document", "New document {name}"),
    ("ui.prompt.workbench", "Workbench: {name}"),
    ("ui.prompt.opened", "Opened {path}"),
    ("ui.prompt.saved", "Saved {path}"),
    (
        "ui.prompt.recovered",
        "Recovered unsaved work; save it to keep it",
    ),
    ("ui.prompt.undone", "Undone: {step}"),
    ("ui.prompt.redone", "Redone: {step}"),
    ("ui.prompt.no_undo", "Nothing to undo"),
    ("ui.prompt.no_redo", "Nothing to redo"),
    ("ui.prompt.feature_done", "{name} is done"),
    ("ui.prompt.macro_started", "Macro recording started"),
    ("ui.prompt.macro_stopped", "Macro recording stopped"),
    (
        "ui.prompt.macro_saved",
        "Macro of {count} commands saved to {path}",
    ),
    ("ui.tooltip.step", "Step: {step}"),
    ("step.insert", "insert"),
    ("step.define in work", "define in work object"),
    ("step.reorder", "reorder"),
    ("step.insert instance", "insert component"),
    ("step.set parameter", "change values"),
    ("step.rename", "rename"),
    ("step.edit sketch", "edit sketch"),
    ("step.delete", "delete"),
    ("step.suppress", "suppress or activate"),
    ("step.visibility", "hide or show"),
    ("step.refresh links", "refresh components"),
    ("step.set units", "change units"),
    ("step.template", "new document"),
    ("step.stress product", "build test product"),
    ("ui.error.no_document", "No document is open"),
    ("ui.error.need_part", "Open or create a part first"),
    (
        "ui.prompt.nothing_to_measure",
        "'{name}' has no solid to measure: add one, then select it or a body",
    ),
    ("ui.error.need_product", "Open or create a product first"),
    (
        "ui.error.save_product_first",
        "Save the product first: components are stored relative to it",
    ),
    (
        "ui.error.outside_folder",
        "A component must be in the product's folder or below it",
    ),
    ("ui.error.select_first", "Select something first"),
    (
        "ui.error.choose_feature",
        "Choose a feature in the Model section",
    ),
    (
        "ui.error.nothing_to_edit",
        "This node has no values to edit",
    ),
    (
        "ui.error.planned",
        "This command is planned and not available yet",
    ),
    ("ui.error.bad_pick", "That is not a pick id"),
    ("ui.error.not_a_journal", "That is not a recovery journal"),
    ("ui.error.recording", "A macro is already being recorded"),
    ("ui.error.open", "Could not open {path}: {error}"),
    ("ui.error.node", "{name} failed: {message}"),
    (
        "ui.error.startup",
        "Start-up command {command} failed: {error}",
    ),
    ("ui.error.autosave", "Autosave failed: {error}"),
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
    ("doc.default_product", "Product{number}"),
    ("doc.demo_name", "Demonstration"),
    // Panels, dialogs and help.
    ("ui.ok", "OK"),
    ("ui.cancel", "Cancel"),
    ("ui.preview", "Preview"),
    ("ui.close", "Close"),
    ("ui.save", "Save"),
    ("ui.discard", "Discard"),
    ("ui.delete", "Delete All"),
    ("ui.dismiss", "Dismiss"),
    ("ui.tab.new", "New document"),
    ("ui.recent_files", "Recent files"),
    ("ui.status.loading", "Loading design geometry"),
    ("panel.title", "{name} Definition"),
    ("panel.origin", "Origin"),
    ("panel.z_direction", "Z direction"),
    ("panel.x_direction", "X direction"),
    (
        "panel.error.number",
        "{name}: '{value}' is not a valid value",
    ),
    (
        "panel.error.direction",
        "{name}: the two directions must not be zero or parallel",
    ),
    ("ui.confirm.close", "Save the changes to {name}?"),
    (
        "ui.confirm.delete",
        "Other items depend on the selection. These will be deleted:",
    ),
    ("ui.confirm.more", "and {count} more"),
    (
        "ui.confirm.delete_dependents",
        "These use what you are deleting. Delete them too, or keep them with missing references?",
    ),
    ("ui.delete_keep", "Keep Dependents"),
    ("ui.recovery.title", "Recover unsaved work"),
    (
        "ui.recovery.intro",
        "Manifold did not close normally. Newer work than the saved files was found.",
    ),
    ("ui.recovery.unsaved", "A document never saved ({journal})"),
    ("ui.recovery.recover", "Recover"),
    ("ui.recovery.open_saved", "Open saved"),
    ("ui.menu.edit", "Edit"),
    ("ui.menu.rename", "Rename"),
    ("ui.menu.hide", "Hide"),
    ("ui.menu.show", "Show"),
    ("ui.menu.suppress", "Suppress"),
    ("ui.menu.activate", "Activate"),
    ("ui.menu.delete", "Delete"),
    ("ui.menu.properties", "Properties"),
    ("ui.menu.define_in_work", "Define In Work Object"),
    ("ui.menu.move_up", "Move Up"),
    ("ui.menu.move_down", "Move Down"),
    (
        "ui.error.choose_move",
        "Use Move Up or Move Down in the specification tree",
    ),
    ("ui.props.title", "Properties of {name}"),
    ("ui.props.cumulative", "Solid of the body up to {name}"),
    ("ui.props.volume", "Volume"),
    ("ui.props.area", "Area"),
    ("ui.props.centroid", "Centre of mass"),
    ("ui.props.ixx", "Ixx"),
    ("ui.props.iyy", "Iyy"),
    ("ui.props.izz", "Izz"),
    ("ui.props.ixy", "Ixy"),
    ("ui.props.ixz", "Ixz"),
    ("ui.props.iyz", "Iyz"),
    (
        "ui.props.note",
        "Inertia is about the centre of mass at unit density.",
    ),
    ("ui.help.title", "Help"),
    (
        "ui.help.intro",
        "Compass (top left): switch workbench. Search: run any command.",
    ),
    (
        "ui.help.tree",
        "Tree: click selects, Ctrl+click adds, double-click edits, F2 renames.",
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
    // Accessible names and descriptions.
    ("ui.a11y.action_bar", "Action bar"),
    ("ui.a11y.tree", "Specification tree"),
    ("ui.a11y.expand", "Expand {name}"),
    ("ui.a11y.collapse", "Collapse {name}"),
    ("ui.a11y.hidden", "Hidden"),
    ("ui.a11y.suppressed", "Suppressed"),
    ("ui.a11y.inactive", "Inactive: after the in-work object"),
    ("ui.a11y.in_work", "In work object"),
    ("ui.a11y.error", "Error: {message}"),
    ("ui.a11y.rename_field", "New name of {name}"),
    ("ui.a11y.reset", "Reset {name}"),
    ("ui.a11y.reset_key", "Reset the key of {name}"),
    ("ui.a11y.clear_key", "Clear the key of {name}"),
    ("ui.a11y.key_for", "Key for {name}: {key}"),
    ("ui.a11y.colour_hex", "{name}, as #RRGGBBAA"),
    ("ui.a11y.colour_picker", "{name}, colour picker"),
    ("ui.a11y.folder", "Folder"),
    ("ui.a11y.scroll_bar", "Scroll bar"),
    ("ui.a11y.move_window", "Move {name}, with the arrow keys"),
    (
        "ui.a11y.viewport_keys",
        "Arrows turn the model, plus and minus zoom, Home fits all",
    ),
    (
        "ui.help.keys",
        "Tab and Shift+Tab move between controls, arrows within tabs and the action bar, \
         F6 between areas. Menu key or Shift+F10 opens a context menu.",
    ),
    // Viewport.
    ("ui.viewport.name", "3-D viewport"),
    (
        "ui.viewport.unavailable",
        "3-D view unavailable: no graphics device",
    ),
    ("ui.viewport.render_error", "3-D view: {error}"),
    ("ui.triad.hint", "View along the {axis} axis"),
    ("ui.stats.full", "Full frame {ms} ms"),
    ("ui.stats.ui", "Layout and view {ms} ms"),
    ("ui.stats.frame", "Renderer {ms} ms (CPU)"),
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
    ("cli.error.unknown", "unknown option '{option}'"),
    ("cli.error.missing", "option '{option}' needs a value"),
    ("cli.error.bad", "bad value '{value}' for {option}"),
    ("app.error.setup", "start-up: {reason}"),
    ("app.error.window", "window: {reason}"),
    ("app.error.shot", "screenshot: {reason}"),
    (
        "app.error.closed_early",
        "the window closed before the picture",
    ),
    ("app.error.no_log", "manifold: no log file: {reason}"),
    ("app.error.no_frame", "manifold: no frame could be captured"),
    (
        "app.error.shot_timeout",
        "timed out waiting for the screenshot",
    ),
    ("app.error.shot_size", "screenshot has an unexpected size"),
    ("script.error.line", "line {line}: {reason}"),
    ("sketch.formula_mark", "f(x)"),
];
