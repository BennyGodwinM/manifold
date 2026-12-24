//! English text of `mf-cmd`: commands, settings, shortcuts and macros.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    ("cmd.error.unknown", "unknown command '{id}'"),
    (
        "cmd.error.duplicate",
        "command '{id}' is already registered",
    ),
    ("cmd.error.disabled", "command '{id}' is not available now"),
    ("cmd.error.argument", "bad argument '{name}': {cause}"),
    ("cmd.setting.unknown", "unknown setting '{id}'"),
    ("cmd.setting.duplicate", "setting '{id}' is already defined"),
    ("cmd.setting.invalid", "setting '{id}': {cause}"),
    (
        "cmd.setting.default_used",
        "setting '{id}': {cause}; using the default",
    ),
    ("cmd.setting.range", "{value} is outside the allowed range"),
    ("cmd.setting.finite", "value must be a finite number"),
    ("cmd.setting.choice", "'{value}' is not one of {choices}"),
    ("cmd.setting.type", "expected a {kind} value"),
    ("cmd.shortcut.empty", "empty shortcut"),
    ("cmd.shortcut.no_key", "shortcut '{shortcut}' has no key"),
    (
        "cmd.shortcut.two_keys",
        "shortcut '{shortcut}' has more than one key",
    ),
    (
        "cmd.shortcut.ignored",
        "key binding for '{id}' is not a shortcut",
    ),
    ("cmd.replay.line", "line {line}: {cause}"),
    (
        "cmd.replay.command",
        "line {line} (after {done} commands): {cause}",
    ),
    ("cmd.config.io", "{path}: {reason}"),
    (
        "cmd.config.format",
        "configuration is not a valid JSON object: {cause}",
    ),
    ("cmd.config.not_object", "top level is not an object"),
    (
        "cmd.config.layout_ignored",
        "action bar layout ignored: {reason}",
    ),
];
