//! Open and save. With a `path` argument they act on it; without one they ask
//! for a file, and the app calls them again with the answer.

use std::path::PathBuf;

use mf_cmd::{Args, CommandError};
use serde_json::Value;

use super::{Registry, add};
use crate::files::DialogKind;
use crate::state::AppState;
use crate::strings::tr_args;

fn path_of(args: &Args) -> Option<PathBuf> {
    args.get("path").and_then(Value::as_str).map(PathBuf::from)
}

/// Documents cannot be read or written yet; say so and remember the path.
fn use_path(s: &mut AppState, path: PathBuf, message: &str) {
    s.prompt = tr_args(message, &[("path", &path.display().to_string())]);
    s.open_file = Some(path);
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        ("file.open", "Open", "Open a document", "open"),
        |s, args| {
            match path_of(args) {
                Some(path) => use_path(s, path, "ui.prompt.open"),
                None => s.dialog = Some(DialogKind::Open),
            }
            Ok(())
        },
    )?;
    add(
        r,
        ("file.save", "Save", "Save the document", "save"),
        |s, args| {
            match path_of(args).or_else(|| s.open_file.clone()) {
                Some(path) => use_path(s, path, "ui.prompt.save"),
                None => s.dialog = Some(DialogKind::Save),
            }
            Ok(())
        },
    )?;
    add(
        r,
        (
            "file.save_as",
            "Save As",
            "Save under another name",
            "save_as",
        ),
        |s, args| {
            match path_of(args) {
                Some(path) => use_path(s, path, "ui.prompt.save"),
                None => s.dialog = Some(DialogKind::Save),
            }
            Ok(())
        },
    )
}
