//! Mouse navigation as plain state and arithmetic: button events and pointer
//! movements in, camera motions out. No UI toolkit types.

use glam::DVec2;
use mf_render::Camera;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    /// Middle pans; middle held with left or right rotates; after that button
    /// is released (middle still held) dragging zooms.
    #[default]
    Catia,
    /// Right rotates, middle pans.
    Orbit,
}

/// What rotation turns about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PivotRule {
    /// Centre of the visible model.
    #[default]
    Model,
    /// Middle of the screen.
    Screen,
    /// The part under the cursor when rotation starts.
    Cursor,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavSettings {
    pub preset: Preset,
    pub pivot: PivotRule,
    /// Radians per pixel.
    pub rotate_speed: f64,
    pub pan_speed: f64,
    /// Distance factor per wheel notch, above 1.
    pub wheel_step: f64,
    /// Touchpad points that count as one notch.
    pub wheel_points: f64,
    /// Exponent per pixel of a zoom drag.
    pub drag_zoom_speed: f64,
    pub invert_rotate_x: bool,
    pub invert_rotate_y: bool,
    pub invert_pan: bool,
    pub invert_wheel: bool,
    pub invert_drag_zoom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Idle,
    Pan,
    Rotate,
    Zoom,
}

/// A change to the camera. Positions and movements are in pixels, y down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    Pan(DVec2),
    Rotate {
        yaw: f64,
        pitch: f64,
    },
    /// Multiply the viewing distance, keeping `anchor` still on screen.
    Zoom {
        factor: f64,
        anchor: DVec2,
    },
}

#[derive(Debug, Default)]
pub struct Navigator {
    left: bool,
    middle: bool,
    right: bool,
    mode: Mode,
}

impl Navigator {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// True while a button that navigates is held; a left click then belongs
    /// to the navigation chord and does not select.
    pub fn chording(&self) -> bool {
        self.middle || self.right
    }

    /// A button went down (over the viewport) or up (anywhere). Returns true
    /// if this starts a rotation, so the pivot can be chosen.
    pub fn button(&mut self, button: Button, down: bool, preset: Preset) -> bool {
        match button {
            Button::Left => self.left = down,
            Button::Middle => self.middle = down,
            Button::Right => self.right = down,
        }
        let next = match preset {
            Preset::Catia if !self.middle => Mode::Idle,
            Preset::Catia if self.left || self.right => Mode::Rotate,
            Preset::Catia if matches!(self.mode, Mode::Rotate | Mode::Zoom) => Mode::Zoom,
            Preset::Catia => Mode::Pan,
            Preset::Orbit if self.right => Mode::Rotate,
            Preset::Orbit if self.middle => Mode::Pan,
            Preset::Orbit => Mode::Idle,
        };
        let starts = next == Mode::Rotate && self.mode != Mode::Rotate;
        self.mode = next;
        starts
    }

    /// Forget all buttons, e.g. when the window loses focus.
    pub fn release_all(&mut self) {
        *self = Self::default();
    }

    /// The pointer moved by `delta`; `viewport` is the size of the view.
    pub fn drag(&self, delta: DVec2, viewport: DVec2, s: &NavSettings) -> Option<Motion> {
        if delta == DVec2::ZERO {
            return None;
        }
        let sign = |invert: bool| if invert { -1.0 } else { 1.0 };
        match self.mode {
            Mode::Idle => None,
            Mode::Pan => Some(Motion::Pan(delta * s.pan_speed * sign(s.invert_pan))),
            // The model follows the mouse: the camera moves the other way.
            Mode::Rotate => Some(Motion::Rotate {
                yaw: -delta.x * s.rotate_speed * sign(s.invert_rotate_x),
                pitch: -delta.y * s.rotate_speed * sign(s.invert_rotate_y),
            }),
            // Dragging up zooms in.
            Mode::Zoom => Some(Motion::Zoom {
                factor: (delta.y * s.drag_zoom_speed * sign(s.invert_drag_zoom)).exp(),
                anchor: viewport / 2.0,
            }),
        }
    }
}

/// Zoom at the cursor for `notches` of the wheel; positive (away from the
/// user) zooms in.
pub fn wheel(notches: f64, cursor: DVec2, s: &NavSettings) -> Motion {
    let sign = if s.invert_wheel { -1.0 } else { 1.0 };
    Motion::Zoom {
        factor: s.wheel_step.powf(-notches * sign),
        anchor: cursor,
    }
}

pub fn apply(camera: &mut Camera, motion: Motion, viewport: DVec2) {
    match motion {
        Motion::Pan(d) => camera.pan(d.x, d.y, viewport.y),
        Motion::Rotate { yaw, pitch } => camera.orbit(yaw, pitch),
        Motion::Zoom { factor, anchor } => camera.zoom(factor, anchor, viewport),
    }
}
