//! CPU visibility: frustum test and level-of-detail choice. All positions here
//! are relative to the camera eye.

use glam::DVec3;

use crate::camera::{Camera, Projection};

/// Side planes of the view volume (plus the near plane in perspective).
#[derive(Debug, Clone, Copy)]
pub struct Frustum {
    /// Inward normals and offsets: a point is inside if `n.p + d >= 0`.
    planes: [(DVec3, f64); 5],
    count: usize,
}

impl Frustum {
    /// View volume of the camera for a width/height ratio.
    pub fn new(camera: &Camera, aspect: f64) -> Self {
        let (r, u, f) = (camera.right(), camera.up(), camera.forward());
        let ty = (camera.fov_y * 0.5).tan();
        let tx = ty * aspect;
        match camera.projection {
            Projection::Perspective => Self {
                planes: [
                    ((f * tx + r).normalize(), 0.0),
                    ((f * tx - r).normalize(), 0.0),
                    ((f * ty + u).normalize(), 0.0),
                    ((f * ty - u).normalize(), 0.0),
                    (f, -camera.near()),
                ],
                count: 5,
            },
            Projection::Parallel => {
                let (hx, hy) = (tx * camera.distance, ty * camera.distance);
                Self {
                    planes: [(r, hx), (-r, hx), (u, hy), (-u, hy), (f, 0.0)],
                    count: 4,
                }
            }
        }
    }

    /// Whether a box (centre and half size) may be visible. Conservative.
    pub fn intersects(&self, center: DVec3, half: DVec3) -> bool {
        self.planes[..self.count]
            .iter()
            .all(|&(n, d)| n.dot(center) + d + n.abs().dot(half) >= 0.0)
    }
}

/// Diameter in pixels of a bounding sphere on a viewport of the given height.
pub fn projected_size(camera: &Camera, center: DVec3, radius: f64, viewport_height: f64) -> f64 {
    let view_height = match camera.projection {
        Projection::Perspective => {
            let depth = center.dot(camera.forward()).max(camera.near());
            2.0 * depth * (camera.fov_y * 0.5).tan()
        }
        Projection::Parallel => camera.view_height(),
    };
    2.0 * radius * viewport_height / view_height
}

/// Level of detail for a projected size: one step coarser for each threshold
/// (given in descending order) that the size is below, limited to `levels`.
pub fn select_lod(pixels: f64, thresholds: &[f32], levels: usize) -> usize {
    thresholds
        .iter()
        .filter(|&&t| pixels < f64::from(t))
        .count()
        .min(levels.saturating_sub(1))
}

/// Level of detail to draw, or `None` if the box is outside the view or smaller
/// than `min_pixels`.
#[allow(clippy::too_many_arguments)]
pub fn visible_lod(
    camera: &Camera,
    frustum: &Frustum,
    center: DVec3,
    half: DVec3,
    viewport_height: f64,
    min_pixels: f32,
    thresholds: &[f32],
    levels: usize,
) -> Option<usize> {
    if levels == 0 || !frustum.intersects(center, half) {
        return None;
    }
    let pixels = projected_size(camera, center, half.length(), viewport_height);
    (pixels >= f64::from(min_pixels)).then(|| select_lod(pixels, thresholds, levels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::StandardView;

    fn camera(projection: Projection) -> Camera {
        let mut camera = Camera {
            projection,
            distance: 1000.0,
            ..Camera::default()
        };
        camera.set_view(StandardView::Front);
        camera
    }

    #[test]
    fn frustum_rejects_boxes_outside() {
        for projection in [Projection::Perspective, Projection::Parallel] {
            let c = camera(projection);
            let frustum = Frustum::new(&c, 1.0);
            let ahead = c.forward() * 1000.0;
            let half = DVec3::splat(10.0);
            assert!(frustum.intersects(ahead, half));
            for side in [c.right(), -c.right(), c.up(), -c.up()] {
                assert!(!frustum.intersects(ahead + side * 600.0, half));
                // Straddling a side plane counts as visible.
                assert!(frustum.intersects(ahead + side * c.view_height() * 0.5, half));
            }
        }
        let c = camera(Projection::Perspective);
        let frustum = Frustum::new(&c, 1.0);
        assert!(!frustum.intersects(-c.forward() * 1000.0, DVec3::splat(10.0)));
    }

    #[test]
    fn level_of_detail_follows_screen_size() {
        let thresholds = [64.0, 24.0];
        assert_eq!(select_lod(200.0, &thresholds, 3), 0);
        assert_eq!(select_lod(30.0, &thresholds, 3), 1);
        assert_eq!(select_lod(5.0, &thresholds, 3), 2);
        assert_eq!(select_lod(5.0, &thresholds, 2), 1);
        assert_eq!(select_lod(5.0, &[], 2), 0);

        let c = camera(Projection::Perspective);
        let frustum = Frustum::new(&c, 1.0);
        let pick = |depth: f64| {
            visible_lod(
                &c,
                &frustum,
                c.forward() * depth,
                DVec3::splat(10.0),
                1000.0,
                1.0,
                &thresholds,
                3,
            )
        };
        assert_eq!(pick(500.0), Some(0));
        assert_eq!(pick(2000.0), Some(1));
        assert_eq!(pick(5000.0), Some(2));
        assert_eq!(pick(1e6), None, "below the minimum pixel size");
    }

    #[test]
    fn parallel_size_ignores_depth() {
        let c = camera(Projection::Parallel);
        let near = projected_size(&c, c.forward() * 10.0, 5.0, 800.0);
        let far = projected_size(&c, c.forward() * 1e5, 5.0, 800.0);
        assert_eq!(near, far);
    }
}
