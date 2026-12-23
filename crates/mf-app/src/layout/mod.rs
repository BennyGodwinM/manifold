//! The pieces of the 3DEXPERIENCE-style window.

pub mod action_bar;
pub mod crash_dialog;
pub mod log_viewer;
pub mod panels;
pub mod status;
pub mod top_bar;
pub mod tree;

use mf_cmd::Args;

use crate::commands::Registry;
use crate::state::{AppState, Invocation};
use crate::theme::Look;

/// What every part of the layout works with. Actions are queued and executed
/// after the frame has been drawn.
pub struct Ctx<'a> {
    pub look: &'a Look,
    pub registry: &'a Registry,
    pub state: &'a mut AppState,
    pub queue: &'a mut Vec<Invocation>,
}

impl Ctx<'_> {
    pub fn invoke(&mut self, command: &str) {
        self.queue.push((command.to_owned(), Args::new()));
    }

    /// Label with the shortcut, for tooltips.
    pub fn tooltip(&self, command: &str) -> String {
        let Some(meta) = self.registry.meta(command) else {
            return command.to_owned();
        };
        match self.state.config.keys.shortcut(command) {
            Some(shortcut) => format!("{} ({shortcut})\n{}", meta.label, meta.tooltip),
            None => format!("{}\n{}", meta.label, meta.tooltip),
        }
    }
}

/// Transient widget state kept between frames.
#[derive(Default)]
pub struct Widgets {
    pub search: top_bar::Search,
    pub tree: tree::TreeState,
}
