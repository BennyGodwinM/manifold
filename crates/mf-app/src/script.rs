//! Scripts and macros: one `{"id": .., "args": ..}` object per line.

use mf_cmd::Args;
use serde::{Deserialize, Serialize};

/// One line of a script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    #[serde(default, skip_serializing_if = "Args::is_empty")]
    pub args: Args,
}

#[derive(Debug, thiserror::Error)]
#[error("{}", crate::strings::tr_args(
    "script.error.line",
    &[("line", &.line.to_string()), ("reason", .reason)],
))]
pub struct ScriptError {
    pub line: usize,
    pub reason: String,
}

/// `(line number, step)` of every line that is not blank.
pub fn parse(text: &str) -> Result<Vec<(usize, Step)>, ScriptError> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            let line = i + 1;
            serde_json::from_str(l)
                .map(|step| (line, step))
                .map_err(|e| ScriptError {
                    line,
                    reason: e.to_string(),
                })
        })
        .collect()
}

/// Commands being recorded.
#[derive(Debug, Default)]
pub struct Macro {
    lines: Vec<String>,
    /// Where it is written when recording stops.
    pub path: Option<std::path::PathBuf>,
}

impl Macro {
    pub fn push(&mut self, id: &str, args: &Args) {
        let step = Step {
            id: id.to_owned(),
            args: args.clone(),
        };
        match serde_json::to_string(&step) {
            Ok(line) => self.lines.push(line),
            Err(e) => log::error!("could not record '{id}': {e}"),
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_round_trip_and_name_bad_lines() {
        let mut recording = Macro::default();
        recording.push("edit.undo", &Args::new());
        let steps = parse(&format!("\n{}", recording.text())).unwrap();
        assert_eq!(steps[0].0, 2);
        assert_eq!(steps[0].1.id, "edit.undo");
        let error = parse("{\"id\":\"a\"}\n{\"command\":\"b\"}").unwrap_err();
        assert_eq!(error.line, 2);
    }
}
