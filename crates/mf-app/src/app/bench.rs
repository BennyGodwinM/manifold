//! `--bench <file.json>`: turn the view a little every frame, so that the whole
//! frame is made again each time, then also move the selection down the tree
//! every frame, and write the timings.

use std::path::PathBuf;
use std::time::Instant;

use egui::ViewportCommand;
use mf_cmd::Args;
use serde_json::json;

use super::App;
use crate::doc::tree::Step;
use crate::perf::Summary;

/// The unit of the frame timings.
const MS_PER_S: f64 = 1e3;

/// Frames drawn before measuring starts, after the view is ready.
const WARM_UP: u32 = 30;
/// Turn per frame in radians.
const TURN: f64 = 0.002;

pub struct Bench {
    path: PathBuf,
    frames: usize,
    done: bool,
    warm: u32,
    last: Option<Instant>,
    full: Vec<f64>,
    ui: Vec<f64>,
    renderer: Vec<f64>,
    interval: Vec<f64>,
    /// The second part: full and layout times while the selection moves.
    selecting_full: Vec<f64>,
    selecting_ui: Vec<f64>,
}

impl Bench {
    pub fn new(path: PathBuf, frames: usize) -> Self {
        Self {
            path,
            frames: frames.max(1),
            done: false,
            warm: 0,
            last: None,
            full: Vec::new(),
            ui: Vec::new(),
            renderer: Vec::new(),
            interval: Vec::new(),
            selecting_full: Vec::new(),
            selecting_ui: Vec::new(),
        }
    }
}

impl App {
    /// Call at the start of each frame.
    pub(super) fn bench(&mut self, ctx: &egui::Context) {
        // Kept when finished, so that closing still knows the run is unattended.
        let Some(bench) = self.bench.as_mut().filter(|b| !b.done) else {
            return;
        };
        crate::shot::fit_window(ctx, self.frames, self.size);
        ctx.request_repaint();
        let ready = self.viewport.ready() && self.startup.is_empty();
        if bench.warm < WARM_UP {
            bench.warm += u32::from(ready && self.state.design_wait.is_none());
        }
        let now = Instant::now();
        let last = bench.last.replace(now);
        // Alternate, so that the model stays where it is.
        let turn = if self.frames.is_multiple_of(2) {
            TURN
        } else {
            -TURN
        };
        self.state.view.camera.orbit(turn, 0.0);
        if bench.warm < WARM_UP {
            return;
        }
        let times = self.state.frame_times;
        let stats = self.viewport.stats();
        let selecting = bench.ui.len() >= bench.frames;
        if selecting {
            bench.selecting_ui.push(times.ui_ms);
            bench.selecting_full.extend(times.full_ms);
        } else {
            if let Some(last) = last {
                bench
                    .interval
                    .push(now.duration_since(last).as_secs_f64() * MS_PER_S);
            }
            bench.ui.push(times.ui_ms);
            bench.full.extend(times.full_ms);
            bench.renderer.extend(stats.map(|s| s.cpu_ms));
        }
        if bench.selecting_ui.len() < bench.frames {
            if bench.ui.len() >= bench.frames {
                self.select_next();
            }
            return;
        }
        let Some(bench) = &mut self.bench else { return };
        let stats = stats.unwrap_or_default();
        let screen = ctx.content_rect().size() * ctx.pixels_per_point();
        let report = json!({
            "window": [screen.x.round(), screen.y.round()],
            "frames": bench.ui.len(),
            "full_frame_ms": Summary::of(&bench.full),
            "ui_ms": Summary::of(&bench.ui),
            "renderer_cpu_ms": Summary::of(&bench.renderer),
            "frame_interval_ms": Summary::of(&bench.interval),
            "selecting_full_frame_ms": Summary::of(&bench.selecting_full),
            "selecting_ui_ms": Summary::of(&bench.selecting_ui),
            "draw_calls": stats.draw_calls,
            "triangles": stats.triangles_drawn,
            "instances_drawn": stats.instances_drawn,
            "instances_total": stats.instances_total,
            "tree_rows": self.state.tree.row_count(),
        });
        let text = serde_json::to_string_pretty(&report).unwrap_or_default();
        log::info!("bench: {report}");
        if let Err(e) = std::fs::write(&bench.path, text) {
            self.failure = Some(format!("{}: {e}", bench.path.display()));
        }
        bench.done = true;
        self.closed = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Selects the row below the selected one, as the down arrow does.
    fn select_next(&mut self) {
        let cursor = self.state.selection().last().copied();
        let next = self.state.tree.step(cursor, Step::Down);
        if let Some(node) = next {
            self.state.tree.reveal = Some(node);
            let args = Args::from([("nodes".to_owned(), json!([node.0]))]);
            let _ = self.execute("select.set", &args);
        }
    }
}
