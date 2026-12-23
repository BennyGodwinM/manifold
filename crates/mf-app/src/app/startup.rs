//! What runs when the window first has its size: `--open`, `--script`,
//! `--run` and the demonstrations.

use mf_cmd::Args;
use serde_json::Value;

use super::{App, demo};
use crate::cli::Options;
use crate::script::{self, Step};
use crate::strings::{tr, tr_args};

/// Frames before the steps run, so that fitting knows the window.
pub const WAIT_FRAMES: u32 = 2;

fn step(id: &str, name: &str, value: impl Into<Value>) -> Step {
    Step {
        id: id.to_owned(),
        args: Args::from([(name.to_owned(), value.into())]),
    }
}

/// The steps the command line asks for. A script that cannot be read is an
/// error.
pub fn steps(options: &Options, stress_shapes: i64) -> Result<Vec<Step>, String> {
    let mut out = Vec::new();
    if let Some(path) = &options.open {
        out.push(step("doc.open", "path", path.display().to_string()));
    }
    if let Some(path) = &options.script {
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{shown}: {e}"))?;
        let parsed = script::parse(&text).map_err(|e| format!("{shown}: {e}"))?;
        out.extend(parsed.into_iter().map(|(_, step)| step));
    }
    if options.demo {
        out.extend(demo::steps(&tr("doc.demo_name")));
    }
    if let Some(count) = options.demo_stress {
        let mut stress = step("debug.stress_product", "instances", count);
        stress
            .args
            .insert("shapes".to_owned(), Value::from(stress_shapes));
        if let Some(detail) = options.stress_detail {
            stress.args.insert("detail".to_owned(), Value::from(detail));
        }
        out.push(stress);
    }
    // Start with a part, as there is always something to work on.
    let builds = options.open.is_some() || options.script.is_some();
    if !builds && !options.demo && options.demo_stress.is_none() {
        out.push(Step {
            id: "doc.new_part".to_owned(),
            args: Args::new(),
        });
    }
    out.extend(options.run.iter().cloned());
    Ok(out)
}

impl App {
    /// Runs the waiting steps once the window has settled. Nothing asks
    /// questions meanwhile; the first failure stops them.
    pub(super) fn run_startup(&mut self, ctx: &egui::Context) {
        if self.startup.is_empty() {
            return;
        }
        ctx.request_repaint();
        if self.frames < WAIT_FRAMES {
            return;
        }
        self.state.interactive = false;
        for step in std::mem::take(&mut self.startup) {
            if let Err(error) = self.execute(&step.id, &step.args) {
                let text = tr_args(
                    "ui.error.startup",
                    &[("command", &step.id), ("error", &error)],
                );
                log::error!("{text}");
                self.state.notify_error(text.clone());
                self.failure.get_or_insert(text);
                break;
            }
        }
        self.state.interactive = true;
    }
}
