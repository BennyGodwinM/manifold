//! The one path every document command takes: run it in the session, record
//! it for macros, bring the views up to date and report nodes that now fail.

use std::path::PathBuf;

use mf_cmd::Args;
use mf_session::Report;

use crate::state::AppState;
use crate::strings::tr_args;

/// Commands that change no document content, so trees need not be rebuilt.
fn selection_only(id: &str) -> bool {
    id.starts_with("select.") || id.starts_with("measure.")
}

/// Runs a session command and records it.
pub fn run(s: &mut AppState, id: &str, args: &Args) -> Result<Report, String> {
    if !selection_only(id) {
        crate::panel::cancel(s);
    }
    let thumbnail = s.thumbnail.take();
    // Saving goes around the command so that the picture can be stored.
    let result = match (id, args.get("path").and_then(|v| v.as_str())) {
        ("doc.save", _) if args.is_empty() => s.session.save(thumbnail.as_deref()),
        ("doc.save_as", Some(path)) if args.len() == 1 => s
            .session
            .save_as(&PathBuf::from(path), thumbnail.as_deref()),
        _ => s.session.execute(id, args),
    };
    let report = result.map_err(|e| {
        let text = e.msg().render(&s.session.number_format());
        s.refresh_all();
        text
    })?;
    record(s, id, args);
    after(s, id, &report);
    Ok(report)
}

/// Appends a line to the macro being recorded.
pub fn record(s: &mut AppState, id: &str, args: &Args) {
    if let Some(recording) = &mut s.recording {
        recording.push(id, args);
    }
}

/// Brings the views up to date and announces new failures.
pub fn after(s: &mut AppState, id: &str, report: &Report) {
    if !selection_only(id) {
        s.epoch += 1;
    }
    s.refresh();
    let Some(document) = report.document else {
        return;
    };
    // A panel shows its preview's errors itself; a message would cover it.
    if id == "panel.preview" {
        return;
    }
    let mut failing = std::collections::BTreeSet::new();
    for error in &report.errors {
        let key = (document, error.node, error.message.clone());
        if !s.announced.contains(&key) {
            // The kernel often starts with the name itself.
            let message = error.message.strip_prefix(&format!("{}: ", error.name));
            let message = message.unwrap_or(&error.message);
            let text = tr_args(
                "ui.error.node",
                &[("name", &error.name), ("message", message)],
            );
            log::warn!("{id}: {text}");
            s.notify_error(text);
        }
        failing.insert(key);
    }
    s.announced.retain(|k| k.0 != document);
    s.announced.extend(failing);
}
