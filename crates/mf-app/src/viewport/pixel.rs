//! The picture area in whole pixels.

use egui::{Pos2, Rect, Vec2};
use glam::DVec2;

/// The image area snapped to whole pixels, so the texture is not resampled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelRect {
    pub rect: Rect,
    pub size: [u32; 2],
    scale: f32,
}

impl PixelRect {
    pub fn new(rect: Rect, pixels_per_point: f32) -> Self {
        let scale = pixels_per_point.max(f32::MIN_POSITIVE);
        let snap = |p: Pos2| (p.to_vec2() * scale).round();
        let (min, max) = (snap(rect.min), snap(rect.max));
        let size = (max - min).max(Vec2::splat(1.0));
        Self {
            rect: Rect::from_min_max((min / scale).to_pos2(), ((min + size) / scale).to_pos2()),
            size: [size.x as u32, size.y as u32],
            scale,
        }
    }

    /// Position in pixels from the top left of the picture.
    pub fn local(&self, at: Pos2) -> DVec2 {
        let p = (at - self.rect.min) * self.scale;
        DVec2::new(f64::from(p.x), f64::from(p.y))
    }

    pub(super) fn pixel(&self, at: Pos2) -> [u32; 2] {
        let p = self.local(at).max(DVec2::ZERO);
        [p.x as u32, p.y as u32]
    }

    pub(super) fn extent(&self) -> DVec2 {
        DVec2::new(f64::from(self.size[0]), f64::from(self.size[1]))
    }
}
