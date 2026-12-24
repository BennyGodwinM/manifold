//! The pieces of the 3DEXPERIENCE-style window.

pub mod action_bar;
pub mod caption;
pub mod crash_dialog;
pub mod dialogs;
pub mod log_viewer;
pub mod notify;
pub mod panels;
pub mod properties;
pub mod status;
pub mod top_bar;
pub mod tree;
mod tree_access;
mod tree_keys;
mod tree_knowledge;
mod tree_menu;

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

    /// Label with the shortcut, for tooltips. Undo and redo name their step.
    pub fn tooltip(&self, command: &str) -> String {
        let Some(meta) = self.registry.meta(command) else {
            return command.to_owned();
        };
        let mut text = match self.state.config.keys.shortcut(command) {
            Some(shortcut) => format!("{} ({shortcut})\n{}", meta.label, meta.tooltip),
            None => format!("{}\n{}", meta.label, meta.tooltip),
        };
        if let Some(step) = next_step(self.state, command) {
            let step = crate::commands::flows::step_name(&step);
            text.push('\n');
            text.push_str(&crate::strings::tr_args(
                "ui.tooltip.step",
                &[("step", &step)],
            ));
        }
        text
    }
}

/// Transient widget state kept between frames.
#[derive(Default)]
pub struct Widgets {
    pub search: top_bar::Search,
}

/// The step undo or redo would act on.
fn next_step(state: &AppState, command: &str) -> Option<String> {
    let doc = state.session.active()?.document();
    let steps = match command {
        "edit.undo" => doc.undo_stack_names(),
        "edit.redo" => doc.redo_stack_names(),
        _ => return None,
    };
    steps.first().map(|s| step_name(s))
}

/// The words for a step of the history, which keeps English names.
fn step_name(step: &str) -> String {
    let key = format!("undo.{}", step.replace(' ', "_"));
    let words = mf_diag::i18n::tr(&key);
    if words == key { step.to_owned() } else { words }
}

/// Whether a command has something to act on now; buttons without are dim.
pub fn available(state: &AppState, command: &str) -> bool {
    let document = state.session.active();
    match command {
        "edit.undo" | "edit.redo" => next_step(state, command).is_some(),
        "doc.new_part" | "doc.new_product" | "doc.open" => true,
        "product.insert_instance" | "product.refresh" => {
            document.is_some_and(|d| d.document().kind() == mf_doc::DocKind::Product)
        }
        // Bodies also occur among a product's definitions.
        "part.define_in_work" => document.is_some(),
        c if c.starts_with("part.") => {
            document.is_some_and(|d| d.document().kind() == mf_doc::DocKind::Part)
        }
        c if c.starts_with("doc.")
            || c.starts_with("feature.")
            || c.starts_with("node.")
            || c.starts_with("measure.") =>
        {
            document.is_some()
        }
        _ => true,
    }
}
