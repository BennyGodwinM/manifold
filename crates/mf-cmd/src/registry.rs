//! Commands: every user action is registered here and run by id.

use mf_diag::msg;
use mf_diag::msg::Msg;
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::recorder::{Recorder, ReplayError};

/// Named arguments of a command invocation.
pub type Args = BTreeMap<String, Value>;

type Handler<C> = Box<dyn Fn(&mut C, &Args) -> Result<(), CommandError>>;
type Enabled<C> = Box<dyn Fn(&C) -> bool>;

/// Why a command could not be registered or run.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CommandError {
    #[error("{}", self.msg())]
    Unknown(String),
    #[error("{}", self.msg())]
    Duplicate(String),
    #[error("{}", self.msg())]
    Disabled(String),
    #[error("{}", self.msg())]
    BadArgument { name: String, reason: Msg },
    /// Words already rendered by the handler.
    #[error("{0}")]
    Failed(String),
}

impl CommandError {
    /// The message, with its stable code.
    pub fn msg(&self) -> Msg {
        match self {
            Self::Unknown(id) => msg!("cmd.error.unknown", id = id),
            Self::Duplicate(id) => msg!("cmd.error.duplicate", id = id),
            Self::Disabled(id) => msg!("cmd.error.disabled", id = id),
            Self::BadArgument { name, reason } => {
                msg!("cmd.error.argument", name = name, cause = reason.clone())
            }
            Self::Failed(text) => Msg::verbatim(text),
        }
    }
}

/// Description of a command.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandMeta {
    pub id: String,
    pub label: String,
    pub tooltip: String,
    /// Icon name, interpreted by the UI.
    pub icon: String,
    pub default_shortcut: Option<String>,
}

impl CommandMeta {
    pub fn new(id: &str, label: &str, tooltip: &str, icon: &str) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            tooltip: tooltip.to_owned(),
            icon: icon.to_owned(),
            default_shortcut: None,
        }
    }

    pub fn shortcut(mut self, shortcut: &str) -> Self {
        self.default_shortcut = Some(shortcut.to_owned());
        self
    }
}

struct Command<C> {
    meta: CommandMeta,
    handler: Handler<C>,
    enabled: Option<Enabled<C>>,
}

/// Registry of the commands acting on an application context `C`.
pub struct CommandRegistry<C> {
    commands: Vec<Command<C>>,
    index: HashMap<String, usize>,
    recorder: RefCell<Recorder>,
}

impl<C> Default for CommandRegistry<C> {
    fn default() -> Self {
        Self {
            commands: Vec::new(),
            index: HashMap::new(),
            recorder: RefCell::new(Recorder::default()),
        }
    }
}

impl<C> CommandRegistry<C> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a command that is always available.
    pub fn register(
        &mut self,
        meta: CommandMeta,
        handler: impl Fn(&mut C, &Args) -> Result<(), CommandError> + 'static,
    ) -> Result<(), CommandError> {
        self.insert(meta, Box::new(handler), None)
    }

    /// Add a command that is only available while `enabled` returns true.
    pub fn register_when(
        &mut self,
        meta: CommandMeta,
        enabled: impl Fn(&C) -> bool + 'static,
        handler: impl Fn(&mut C, &Args) -> Result<(), CommandError> + 'static,
    ) -> Result<(), CommandError> {
        self.insert(meta, Box::new(handler), Some(Box::new(enabled)))
    }

    fn insert(
        &mut self,
        meta: CommandMeta,
        handler: Handler<C>,
        enabled: Option<Enabled<C>>,
    ) -> Result<(), CommandError> {
        if self.index.contains_key(&meta.id) {
            return Err(CommandError::Duplicate(meta.id));
        }
        self.index.insert(meta.id.clone(), self.commands.len());
        self.commands.push(Command {
            meta,
            handler,
            enabled,
        });
        Ok(())
    }

    fn command(&self, id: &str) -> Option<&Command<C>> {
        self.index.get(id).and_then(|&i| self.commands.get(i))
    }

    pub fn meta(&self, id: &str) -> Option<&CommandMeta> {
        self.command(id).map(|c| &c.meta)
    }

    /// Every command, in registration order.
    pub fn list(&self) -> impl Iterator<Item = &CommandMeta> {
        self.commands.iter().map(|c| &c.meta)
    }

    /// False for unknown ids.
    pub fn enabled(&self, id: &str, ctx: &C) -> bool {
        self.command(id)
            .is_some_and(|c| c.enabled.as_ref().is_none_or(|f| f(ctx)))
    }

    /// Commands matching every word of `text`, best matches first.
    pub fn search(&self, text: &str) -> Vec<&CommandMeta> {
        let query = text.trim().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, &CommandMeta)> = self
            .list()
            .filter_map(|meta| {
                let label = meta.label.to_lowercase();
                let all = format!("{label} {} {}", meta.id, meta.tooltip).to_lowercase();
                if !words.iter().all(|w| all.contains(w)) {
                    return None;
                }
                let rank = if label.starts_with(&query) {
                    0
                } else if words.iter().all(|w| label.contains(w)) {
                    1
                } else {
                    2
                };
                Some((rank, meta))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.cmp(&b.1.label)));
        hits.into_iter().map(|(_, meta)| meta).collect()
    }

    /// Run a command, recording it if the recorder is on and it succeeds.
    pub fn execute(&self, id: &str, ctx: &mut C, args: &Args) -> Result<(), CommandError> {
        self.run(id, ctx, args)?;
        self.recorder.borrow_mut().record(id, args);
        Ok(())
    }

    fn run(&self, id: &str, ctx: &mut C, args: &Args) -> Result<(), CommandError> {
        let command = self
            .command(id)
            .ok_or_else(|| CommandError::Unknown(id.to_owned()))?;
        if !self.enabled(id, ctx) {
            return Err(CommandError::Disabled(id.to_owned()));
        }
        (command.handler)(ctx, args)
    }

    /// The macro recorder. Do not hold the guard across `execute`.
    pub fn recorder(&self) -> RefMut<'_, Recorder> {
        self.recorder.borrow_mut()
    }

    /// Run a recorded script (JSON lines). Replayed commands are not recorded
    /// again. Returns the number of commands run.
    pub fn replay(&self, script: &str, ctx: &mut C) -> Result<usize, ReplayError> {
        let commands = Recorder::parse(script)?;
        for (done, (line, command)) in commands.iter().enumerate() {
            self.run(&command.command, ctx, &command.args)
                .map_err(|source| ReplayError::Command {
                    line: *line,
                    done,
                    source,
                })?;
        }
        Ok(commands.len())
    }
}
