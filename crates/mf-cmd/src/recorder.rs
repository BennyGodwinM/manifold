//! Macro recording as JSON lines.

use mf_diag::msg;
use mf_diag::msg::Msg;
use serde::{Deserialize, Serialize};

use crate::registry::{Args, CommandError};

/// One line of a macro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedCommand {
    pub command: String,
    #[serde(default, skip_serializing_if = "Args::is_empty")]
    pub args: Args,
}

/// Why a macro could not be replayed.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("{}", self.msg())]
    Parse { line: usize, reason: Msg },
    #[error("{}", self.msg())]
    Command {
        line: usize,
        done: usize,
        source: CommandError,
    },
}

impl ReplayError {
    /// The message, with its stable code.
    pub fn msg(&self) -> Msg {
        match self {
            Self::Parse { line, reason } => {
                msg!("cmd.replay.line", line = *line, cause = reason.clone())
            }
            Self::Command { line, done, source } => msg!(
                "cmd.replay.command",
                line = *line,
                done = *done,
                cause = source.msg()
            ),
        }
    }
}

/// Collects executed commands while switched on.
#[derive(Debug, Default)]
pub struct Recorder {
    on: bool,
    lines: Vec<String>,
}

impl Recorder {
    pub fn start(&mut self) {
        self.on = true;
    }

    pub fn stop(&mut self) {
        self.on = false;
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Append a command if recording.
    pub fn record(&mut self, command: &str, args: &Args) {
        if !self.on {
            return;
        }
        let entry = RecordedCommand {
            command: command.to_owned(),
            args: args.clone(),
        };
        match serde_json::to_string(&entry) {
            Ok(line) => self.lines.push(line),
            Err(err) => log::error!("could not record '{command}': {err}"),
        }
    }

    /// The macro text, one JSON object per line.
    pub fn script(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }

    /// Parse a macro into `(line number, command)` pairs; blank lines are skipped.
    pub fn parse(script: &str) -> Result<Vec<(usize, RecordedCommand)>, ReplayError> {
        script
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
            .map(|(i, l)| {
                serde_json::from_str(l)
                    .map(|c| (i + 1, c))
                    .map_err(|e| ReplayError::Parse {
                        line: i + 1,
                        reason: Msg::verbatim(e),
                    })
            })
            .collect()
    }
}
