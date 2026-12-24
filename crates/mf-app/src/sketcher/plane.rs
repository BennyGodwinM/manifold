//! The sketch plane on screen: sketch coordinates to points and back.

use egui::{Pos2, Rect, Vec2};
use glam::{DMat4, DVec2, DVec3, DVec4};
use mf_math::Frame;
use mf_render::Camera;

/// The cosine below which the view lies in the sketch plane, so that a pointer
/// names no point on it: round-off.
const EDGE_ON: f64 = 1e-9;

#[derive(Debug, Clone, Copy)]
pub struct Projector {
    camera: Camera,
    matrix: DMat4,
    pub frame: Frame,
    pub rect: Rect,
}

impl Projector {
    pub fn new(camera: Camera, frame: Frame, rect: Rect) -> Self {
        let aspect = f64::from(rect.width()) / f64::from(rect.height()).max(1.0);
        let matrix = camera.projection_matrix(aspect) * camera.view_matrix();
        Self {
            camera,
            matrix,
            frame,
            rect,
        }
    }

    pub fn world(&self, p: DVec2) -> DVec3 {
        self.frame.origin + self.frame.x * p.x + self.frame.y * p.y
    }

    /// Where a sketch point is drawn; `None` behind the viewer.
    pub fn screen(&self, p: DVec2) -> Option<Pos2> {
        let clip: DVec4 = self.matrix * self.world(p).extend(1.0);
        (clip.w > 0.0).then(|| {
            let x = (clip.x / clip.w + 1.0) / 2.0;
            let y = (1.0 - clip.y / clip.w) / 2.0;
            self.rect.min
                + Vec2::new(
                    (x * f64::from(self.rect.width())) as f32,
                    (y * f64::from(self.rect.height())) as f32,
                )
        })
    }

    /// The ray of the viewer through a screen position.
    pub fn ray(&self, at: Pos2) -> (DVec3, DVec3) {
        let pixel = at - self.rect.min;
        let ray = self.camera.ray_through_pixel(
            DVec2::new(f64::from(pixel.x), f64::from(pixel.y)),
            DVec2::new(f64::from(self.rect.width()), f64::from(self.rect.height())),
        );
        (ray.origin, ray.direction)
    }

    /// The sketch point under a screen position; `None` when the plane is seen
    /// edge on or lies behind the viewer.
    pub fn sketch(&self, at: Pos2) -> Option<DVec2> {
        let (origin, direction) = self.ray(at);
        let facing = direction.dot(self.frame.z);
        if facing.abs() < EDGE_ON {
            return None;
        }
        let t = (self.frame.origin - origin).dot(self.frame.z) / facing;
        let p = origin + direction * t - self.frame.origin;
        (t > 0.0).then(|| DVec2::new(p.dot(self.frame.x), p.dot(self.frame.y)))
    }

    /// Millimetres under one screen point at the middle of the view.
    pub fn scale(&self) -> f64 {
        let centre = self.rect.center();
        match (
            self.sketch(centre),
            self.sketch(centre + Vec2::new(10.0, 0.0)),
        ) {
            (Some(a), Some(b)) => a.distance(b) / 10.0,
            _ => 1.0,
        }
    }
}
