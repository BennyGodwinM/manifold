//! The camera of the viewport: requests from commands, and the short animated
//! transition between positions.

use glam::DVec2;
use mf_render::{Bounds, Camera, Projection, StandardView};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    Standard(StandardView),
    FitAll,
    /// Turn about the pivot; radians.
    Orbit {
        yaw: f64,
        pitch: f64,
    },
    /// Multiply the viewing distance.
    Zoom(f64),
}

/// Camera defaults taken from the settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewParams {
    pub projection: Projection,
    /// Radians.
    pub fov_y: f64,
    pub fit_margin: f64,
    /// Transition length; 0 jumps.
    pub duration: f64,
    pub fit_on_standard: bool,
}

#[derive(Debug, Clone, Copy)]
struct Transition {
    from: Camera,
    to: Camera,
    start: f64,
    duration: f64,
}

#[derive(Debug, Default)]
pub struct ViewState {
    pub camera: Camera,
    requests: Vec<Request>,
    transition: Option<Transition>,
    /// Viewport size in pixels, known once it has been shown.
    pub size: DVec2,
    /// Height at the bottom that other widgets cover, in points.
    pub covered: f32,
    pub pixels_per_point: f32,
    fitted: bool,
    /// The framing is still the one a fit chose, so it follows the size of
    /// the clear area until the user moves the camera.
    framed: Option<(DVec2, f64)>,
    /// A camera to move to, and how long to take.
    goto: Option<(Camera, f64)>,
}

/// Fit `bounds` into the view, keeping clear of `covered` pixels at the bottom.
fn frame(camera: &mut Camera, bounds: Bounds, size: DVec2, covered: f64) {
    let clear = (size.y - covered).max(size.y * MIN_CLEAR);
    camera.fit(bounds, size.x / clear);
    let zoom_out = size.y / clear;
    camera.eye = camera.pivot + (camera.eye - camera.pivot) * zoom_out;
    camera.distance *= zoom_out;
    camera.pan(0.0, -(size.y - clear) / 2.0, size.y);
}

/// Least share of the height that a fit uses.
const MIN_CLEAR: f64 = 0.5;

/// The camera `t` of the way (0 to 1) from `a` to `b`.
pub fn blend(a: &Camera, b: &Camera, t: f64) -> Camera {
    if t >= 1.0 {
        return *b;
    }
    let s = t * t * (3.0 - 2.0 * t);
    let mut c = *b;
    c.orientation = a.orientation.slerp(b.orientation, s).normalize();
    c.distance = a.distance * (b.distance / a.distance).powf(s);
    c.pivot = a.pivot.lerp(b.pivot, s);
    let target = a.target().lerp(b.target(), s);
    c.eye = target - c.forward() * c.distance;
    c
}

impl ViewState {
    pub fn request(&mut self, request: Request) {
        self.requests.push(request);
    }

    /// Move to this camera, over `duration` seconds.
    pub fn goto(&mut self, camera: Camera, duration: f64) {
        self.requests.clear();
        self.goto = Some((camera, duration));
    }

    /// Stop a running transition where it is (the user took over).
    pub fn cancel_transition(&mut self) {
        self.transition = None;
        self.framed = None;
    }

    pub fn animating(&self) -> bool {
        self.transition.is_some()
    }

    /// Nothing is waiting or moving.
    pub fn settled(&self) -> bool {
        self.requests.is_empty() && self.goto.is_none() && self.transition.is_none() && self.fitted
    }

    /// Carry out requests and advance the transition. `bounds` is the visible
    /// model, `covered` the hidden height in pixels and `now` in seconds.
    pub fn update(&mut self, bounds: Option<Bounds>, covered: f64, p: &ViewParams, now: f64) {
        if self.size.x < 1.0 || self.size.y < 1.0 {
            return;
        }
        self.camera.projection = p.projection;
        self.camera.fov_y = p.fov_y;
        self.camera.fit_margin = p.fit_margin;
        if let Some((mut goal, duration)) = self.goto.take() {
            goal.projection = p.projection;
            goal.fov_y = p.fov_y;
            goal.fit_margin = p.fit_margin;
            self.framed = None;
            self.fitted = true;
            // A duration of zero in the view parameters stops all movement.
            if duration <= 0.0 || p.duration <= 0.0 {
                self.camera = goal;
                self.transition = None;
            } else {
                self.transition = Some(Transition {
                    from: self.camera,
                    to: goal,
                    start: now,
                    duration,
                });
            }
        }
        let first = !self.fitted;
        if !self.requests.is_empty() || first {
            // Compose with a transition under way, so no request is lost.
            let mut goal = self.transition.map_or(self.camera, |t| t.to);
            goal.projection = p.projection;
            goal.fov_y = p.fov_y;
            goal.fit_margin = p.fit_margin;
            let mut fit = first;
            for request in self.requests.drain(..) {
                match request {
                    Request::Standard(view) => {
                        goal.set_view(view);
                        fit |= p.fit_on_standard;
                    }
                    Request::FitAll => fit = true,
                    Request::Orbit { yaw, pitch } => goal.orbit(yaw, pitch),
                    Request::Zoom(factor) => goal.zoom(factor, self.size / 2.0, self.size),
                }
            }
            if let Some(bounds) = bounds.filter(|_| fit) {
                frame(&mut goal, bounds, self.size, covered);
                self.framed = Some((self.size, covered));
            } else {
                self.framed = None;
            }
            self.fitted = true;
            if first || p.duration <= 0.0 {
                self.camera = goal;
                self.transition = None;
            } else {
                self.transition = Some(Transition {
                    from: self.camera,
                    to: goal,
                    start: now,
                    duration: p.duration,
                });
            }
        }
        let area = (self.size, covered);
        if let (Some(framed), Some(bounds)) = (self.framed, bounds)
            && framed != area
            && self.transition.is_none()
        {
            frame(&mut self.camera, bounds, self.size, covered);
            self.framed = Some(area);
        }
        if let Some(t) = self.transition {
            let progress = ((now - t.start) / t.duration).clamp(0.0, 1.0);
            self.camera = blend(&t.from, &t.to, progress);
            if progress >= 1.0 {
                self.transition = None;
            }
        }
    }
}
