use glam::dcamera::rh::proj::directx;
use glam::{DMat3, DMat4, DQuat, DVec2, DVec3};

use crate::mesh::Bounds;

/// Near plane as a share of the viewing distance, and the closest the camera
/// comes: the reach of a 24-bit depth buffer.
const NEAR_RATIO: f64 = 1e-3;
const MIN_DISTANCE: f64 = 1e-3;
/// Farthest the camera goes: well past the largest modelling range.
const MAX_DISTANCE: f64 = 1e9;
/// Keeps the fit finite for a viewport with no width.
const MIN_ASPECT: f64 = 1e-6;

/// How the scene is projected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Projection {
    /// Central projection.
    #[default]
    Perspective,
    /// Orthographic projection.
    Parallel,
}

/// Named view directions in the Z-up world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardView {
    /// Looking along +Y.
    Front,
    /// Looking along -Y.
    Back,
    /// Looking along +X.
    Left,
    /// Looking along -X.
    Right,
    /// Looking down -Z.
    Top,
    /// Looking up +Z.
    Bottom,
    /// Looking from the front-right-top octant.
    Isometric,
}

impl StandardView {
    /// All standard views.
    pub const ALL: [Self; 7] = [
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
        Self::Isometric,
    ];

    /// Viewing direction and up vector.
    fn axes(self) -> (DVec3, DVec3) {
        match self {
            Self::Front => (DVec3::Y, DVec3::Z),
            Self::Back => (DVec3::NEG_Y, DVec3::Z),
            Self::Left => (DVec3::X, DVec3::Z),
            Self::Right => (DVec3::NEG_X, DVec3::Z),
            Self::Top => (DVec3::NEG_Z, DVec3::Y),
            Self::Bottom => (DVec3::Z, DVec3::NEG_Y),
            Self::Isometric => (DVec3::new(-1.0, 1.0, -1.0), DVec3::Z),
        }
    }
}

/// A half line in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    /// Start point.
    pub origin: DVec3,
    /// Unit direction.
    pub direction: DVec3,
}

/// Viewer of the scene. Pixel coordinates have their origin at the top left
/// corner; the centre of a `w` by `h` viewport is `(w / 2, h / 2)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Eye position.
    pub eye: DVec3,
    /// Camera-to-world rotation: camera X is right, Y is up, -Z is forward.
    pub orientation: DQuat,
    /// Distance from the eye to the focal plane; sets the parallel view size too.
    pub distance: f64,
    /// Centre of orbiting.
    pub pivot: DVec3,
    /// Vertical field of view in radians.
    pub fov_y: f64,
    /// Perspective or parallel.
    pub projection: Projection,
    /// Perspective near plane as a fraction of `distance`.
    pub near_ratio: f64,
    /// Half depth of the parallel view volume, in multiples of `distance`, used
    /// by [`Camera::projection_matrix`] (the renderer fits it to the scene).
    pub parallel_depth_ratio: f64,
    /// Closest zoom.
    pub min_distance: f64,
    /// Farthest zoom.
    pub max_distance: f64,
    /// Padding factor of [`Camera::fit`]; 1 touches the viewport edges.
    pub fit_margin: f64,
}

impl Default for Camera {
    fn default() -> Self {
        let mut camera = Self {
            eye: DVec3::ZERO,
            orientation: DQuat::IDENTITY,
            distance: 500.0,
            pivot: DVec3::ZERO,
            fov_y: 30f64.to_radians(),
            projection: Projection::Perspective,
            near_ratio: NEAR_RATIO,
            parallel_depth_ratio: 100.0,
            min_distance: MIN_DISTANCE,
            max_distance: MAX_DISTANCE,
            fit_margin: 1.1,
        };
        camera.set_view(StandardView::Isometric);
        camera
    }
}

impl Camera {
    /// Unit vector to the right of the screen.
    pub fn right(&self) -> DVec3 {
        self.orientation * DVec3::X
    }

    /// Unit vector to the top of the screen.
    pub fn up(&self) -> DVec3 {
        self.orientation * DVec3::Y
    }

    /// Unit viewing direction.
    pub fn forward(&self) -> DVec3 {
        self.orientation * DVec3::NEG_Z
    }

    /// Point in the middle of the screen on the focal plane.
    pub fn target(&self) -> DVec3 {
        self.eye + self.forward() * self.distance
    }

    /// Height of the view on the focal plane, in world units.
    pub fn view_height(&self) -> f64 {
        2.0 * self.distance * (self.fov_y * 0.5).tan()
    }

    /// Turns to a standard view, keeping the target and the zoom.
    pub fn set_view(&mut self, view: StandardView) {
        let target = self.target();
        let (forward, up) = view.axes();
        let forward = forward.normalize();
        let right = forward.cross(up).normalize();
        let up = right.cross(forward);
        self.orientation = DQuat::from_mat3(&DMat3::from_cols(right, up, -forward)).normalize();
        self.eye = target - forward * self.distance;
    }

    /// Orbits about [`Camera::pivot`]: `yaw` about world Z, then `pitch` about
    /// the screen's horizontal axis, both in radians.
    pub fn orbit(&mut self, yaw: f64, pitch: f64) {
        let yawed = DQuat::from_rotation_z(yaw);
        let turn = DQuat::from_axis_angle(yawed * self.right(), pitch) * yawed;
        self.eye = self.pivot + turn * (self.eye - self.pivot);
        self.orientation = (turn * self.orientation).normalize();
    }

    /// Drags the scene by a mouse movement in pixels.
    pub fn pan(&mut self, dx: f64, dy: f64, viewport_height: f64) {
        let scale = self.view_height() / viewport_height.max(1.0);
        self.eye += (self.up() * dy - self.right() * dx) * scale;
    }

    /// Multiplies the viewing distance by `factor` (below 1 zooms in) while the
    /// focal-plane point under the cursor stays where it is on screen.
    pub fn zoom(&mut self, factor: f64, cursor: DVec2, viewport: DVec2) {
        if factor <= 0.0 || !factor.is_finite() {
            return;
        }
        let distance = (self.distance * factor)
            .max(self.min_distance)
            .min(self.max_distance);
        let applied = distance / self.distance;
        let offset = self.screen_offset(cursor, viewport) * self.view_height();
        let anchor = self.target() + self.right() * offset.x + self.up() * offset.y;
        self.eye = anchor + (self.eye - anchor) * applied;
        self.distance = distance;
    }

    /// Frames the box without changing the view direction, and orbits about it.
    pub fn fit(&mut self, bounds: Bounds, aspect: f64) {
        let center = bounds.center();
        let ty = (self.fov_y * 0.5).tan();
        let tx = ty * aspect.max(MIN_ASPECT);
        let to_view = self.orientation.inverse();
        let mut distance: f64 = 0.0;
        for corner in bounds.corners() {
            let v = to_view * (corner - center);
            let lateral = (v.x.abs() / tx).max(v.y.abs() / ty) * self.fit_margin;
            distance = distance.max(match self.projection {
                // v.z points towards the eye.
                Projection::Perspective => lateral + v.z,
                Projection::Parallel => lateral,
            });
        }
        self.distance = distance.max(self.min_distance).min(self.max_distance);
        self.pivot = center;
        self.eye = center - self.forward() * self.distance;
    }

    /// World-to-view matrix.
    pub fn view_matrix(&self) -> DMat4 {
        self.view_rotation() * DMat4::from_translation(-self.eye)
    }

    /// World-to-view rotation, for camera-relative coordinates.
    pub fn view_rotation(&self) -> DMat4 {
        DMat4::from_quat(self.orientation.inverse())
    }

    /// Perspective near plane distance.
    pub fn near(&self) -> f64 {
        self.distance * self.near_ratio
    }

    /// View-to-clip matrix with reversed depth (near is 1, far is 0).
    pub fn projection_matrix(&self, aspect: f64) -> DMat4 {
        let depth = self.distance * self.parallel_depth_ratio;
        self.projection_matrix_clipped(aspect, self.distance - depth, self.distance + depth)
    }

    /// Like [`Camera::projection_matrix`] with an explicit depth range for the
    /// parallel projection; perspective ignores it and has no far plane.
    pub fn projection_matrix_clipped(&self, aspect: f64, near: f64, far: f64) -> DMat4 {
        match self.projection {
            Projection::Perspective => {
                directx::perspective_infinite_reverse(self.fov_y, aspect, self.near())
            }
            Projection::Parallel => {
                let h = self.view_height() * 0.5;
                let w = h * aspect;
                directx::orthographic(-w, w, -h, h, far, near)
            }
        }
    }

    /// Ray from the viewer through a pixel position.
    pub fn ray_through_pixel(&self, pixel: DVec2, viewport: DVec2) -> Ray {
        let o = self.screen_offset(pixel, viewport) * self.view_height();
        let offset = self.right() * o.x + self.up() * o.y;
        match self.projection {
            Projection::Perspective => Ray {
                origin: self.eye,
                direction: (self.forward() * self.distance + offset).normalize(),
            },
            Projection::Parallel => Ray {
                origin: self.eye + offset,
                direction: self.forward(),
            },
        }
    }

    /// Offset of a pixel from the screen centre, in units of viewport height,
    /// Y pointing up.
    fn screen_offset(&self, pixel: DVec2, viewport: DVec2) -> DVec2 {
        let h = viewport.y.max(1.0);
        DVec2::new(pixel.x - viewport.x * 0.5, viewport.y * 0.5 - pixel.y) / h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT: DVec2 = DVec2::new(800.0, 600.0);

    fn ndc(camera: &Camera, p: DVec3) -> DVec3 {
        let clip = camera.projection_matrix(VIEWPORT.x / VIEWPORT.y)
            * camera.view_matrix()
            * p.extend(1.0);
        clip.truncate() / clip.w
    }

    fn both() -> [Camera; 2] {
        [Projection::Perspective, Projection::Parallel].map(|projection| Camera {
            projection,
            ..Camera::default()
        })
    }

    #[test]
    fn fit_puts_bounds_in_view() {
        let bounds = Bounds::new(
            DVec3::new(900.0, -40.0, 10.0),
            DVec3::new(1400.0, 60.0, 90.0),
        );
        for mut camera in both() {
            for view in StandardView::ALL {
                camera.set_view(view);
                camera.fit(bounds, VIEWPORT.x / VIEWPORT.y);
                let mut largest: f64 = 0.0;
                for corner in bounds.corners() {
                    let p = ndc(&camera, corner);
                    assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0, "{view:?} {p}");
                    assert!((0.0..=1.0).contains(&p.z), "{view:?} depth {p}");
                    largest = largest.max(p.x.abs().max(p.y.abs()));
                }
                assert!(largest > 0.8, "{view:?} fit is loose: {largest}");
            }
        }
    }

    #[test]
    fn standard_views_are_orthonormal() {
        let mut camera = Camera::default();
        for view in StandardView::ALL {
            camera.set_view(view);
            let (r, u, f) = (camera.right(), camera.up(), camera.forward());
            for v in [r, u, f] {
                assert!((v.length() - 1.0).abs() < 1e-12);
            }
            assert!(r.dot(u).abs() < 1e-12 && r.dot(f).abs() < 1e-12 && u.dot(f).abs() < 1e-12);
            assert!((r.cross(u) + f).length() < 1e-12, "right handed");
            assert!((f - view.axes().0.normalize()).length() < 1e-12, "{view:?}");
        }
    }

    #[test]
    fn centre_ray_hits_pivot() {
        let bounds = Bounds::new(DVec3::splat(3.0), DVec3::splat(9.0));
        for mut camera in both() {
            camera.fit(bounds, 1.5);
            camera.orbit(0.7, -0.3);
            let ray = camera.ray_through_pixel(VIEWPORT * 0.5, VIEWPORT);
            let to_pivot = camera.pivot - ray.origin;
            assert!(to_pivot.cross(ray.direction).length() < 1e-9 * camera.distance);
        }
    }

    #[test]
    fn parallel_and_perspective_differ_as_expected() {
        let [persp, par] = both();
        let corner = DVec2::ZERO;
        let a = persp.ray_through_pixel(corner, VIEWPORT);
        let b = par.ray_through_pixel(corner, VIEWPORT);
        assert_eq!(a.origin, persp.eye);
        assert!((a.direction - persp.forward()).length() > 0.1);
        assert_eq!(b.direction, par.forward());
        assert!((b.origin - par.eye).length() > 1.0);
        // Same size on the focal plane, different size behind it.
        let side = persp.right() * 50.0;
        let focal = persp.target() + side;
        assert!((ndc(&persp, focal).x - ndc(&par, focal).x).abs() < 1e-12);
        let behind = focal + persp.forward() * persp.distance;
        assert!(ndc(&persp, behind).x < 0.6 * ndc(&par, behind).x);
    }

    #[test]
    fn zoom_and_pan_keep_the_cursor_point() {
        for mut camera in both() {
            let cursor = DVec2::new(650.0, 120.0);
            let ray = camera.ray_through_pixel(cursor, VIEWPORT);
            let t = camera.distance / ray.direction.dot(camera.forward());
            let point = ray.origin + ray.direction * t;
            camera.zoom(0.4, cursor, VIEWPORT);
            let p = ndc(&camera, point);
            assert!(
                (p.x - 0.625).abs() < 1e-9 && (p.y - 0.6).abs() < 1e-9,
                "{p}"
            );
            camera.pan(-250.0, 180.0, VIEWPORT.y);
            let p = ndc(&camera, point);
            assert!(p.x.abs() < 1e-9 && p.y.abs() < 1e-9, "{p}");
        }
    }
}
