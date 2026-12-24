//! `--shot`: wait for the window to settle, capture it, save a PNG and close.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use egui::{ColorImage, ViewportCommand};

/// Frames and time given to fonts and layout before the capture.
const SETTLE_FRAMES: u32 = 12;
const SETTLE_TIME: Duration = Duration::from_millis(600);
/// Give up if no picture arrives.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Outcome of the capture, read by `main` after the window closes.
pub type Outcome = Arc<Mutex<Option<Result<(), String>>>>;

pub struct Shot {
    path: PathBuf,
    frames: u32,
    started: Instant,
    requested: bool,
    image: Arc<Mutex<Option<Arc<ColorImage>>>>,
    outcome: Outcome,
}

impl Shot {
    pub fn new(path: PathBuf, outcome: Outcome) -> Self {
        // If the window never draws (hidden, no GPU), do not hang forever.
        std::thread::spawn(|| {
            std::thread::sleep(TIMEOUT * 2);
            eprintln!("{}", crate::strings::tr("app.error.no_frame"));
            std::process::exit(3);
        });
        Self {
            path,
            frames: 0,
            started: Instant::now(),
            requested: false,
            image: Arc::default(),
            outcome,
        }
    }

    /// Call once per frame. `size` is the wanted picture size in pixels; `ready`
    /// says the viewport shows the current scene.
    pub fn frame(&mut self, ctx: &egui::Context, size: Option<egui::Vec2>, ready: bool) {
        self.frames += 1;
        // The interface scale sets the pixels per point; see `apply_appearance`.
        if self.frames == 3
            && let Some(size) = size
        {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size / ctx.pixels_per_point()));
        }
        ctx.request_repaint();
        let image = lock(&self.image).take();
        if let Some(image) = image {
            self.finish(ctx, save(&self.path, &image));
        } else if self.started.elapsed() > TIMEOUT {
            self.finish(ctx, Err(crate::strings::tr("app.error.shot_timeout")));
        } else if !self.requested
            && ready
            && self.frames >= SETTLE_FRAMES
            && self.started.elapsed() >= SETTLE_TIME
        {
            self.requested = true;
            let slot = Arc::clone(&self.image);
            let again = ctx.clone();
            ctx.request_screenshot(move |image| {
                *lock(&slot) = Some(image);
                again.request_repaint();
            });
        }
    }

    fn finish(&self, ctx: &egui::Context, result: Result<(), String>) {
        lock(&self.outcome).get_or_insert(result);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

/// One point per pixel and the wanted size, for pictures and measurements.
pub fn fit_window(ctx: &egui::Context, frame: u32, size: Option<egui::Vec2>) {
    if frame == 1
        && let Some(native) = ctx.native_pixels_per_point().filter(|n| *n > 0.0)
    {
        ctx.set_zoom_factor(ctx.zoom_factor() / native);
    }
    if frame == 3
        && let Some(size) = size
    {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn save(path: &Path, image: &ColorImage) -> Result<(), String> {
    let [width, height] = image.resolution();
    let pixels: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|p| [p.r(), p.g(), p.b(), u8::MAX])
        .collect();
    let buffer = image::RgbaImage::from_raw(width as u32, height as u32, pixels)
        .ok_or_else(|| crate::strings::tr("app.error.shot_size"))?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    buffer
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| format!("{}: {e}", path.display()))
}
