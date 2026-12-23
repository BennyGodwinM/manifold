use std::collections::HashSet;
use std::sync::Arc;

use egui::{Modifiers, Pos2, Rect};
use glam::{DVec2, DVec3};
use mf_render::{Camera, Projection, StandardView};

use super::PixelRect;
use super::nav::{Button, Mode, Motion, NavSettings, Navigator, Preset, apply, wheel};
use super::options;
use super::select::{Picker, click, toggling};
use super::source::{SceneInstance, SceneShape, SceneSource};
use super::sync::SceneSync;
use super::triad;
use super::view::{Request, ViewParams, ViewState};
use crate::defaults;

const VIEW: DVec2 = DVec2::new(800.0, 600.0);

fn nav_settings(preset: &str) -> NavSettings {
    let mut s = defaults::settings().unwrap();
    s.set("nav.preset", mf_cmd::SettingValue::Choice(preset.into()))
        .unwrap();
    options::navigation(&s)
}

#[test]
fn catia_buttons_pan_rotate_then_zoom() {
    let s = nav_settings("catia");
    assert_eq!(s.preset, Preset::Catia);
    let mut n = Navigator::default();
    // A side button on its own does not navigate.
    n.button(Button::Left, true, s.preset);
    assert_eq!(n.mode(), Mode::Idle);
    n.button(Button::Left, false, s.preset);

    n.button(Button::Middle, true, s.preset);
    assert_eq!(n.mode(), Mode::Pan);
    let step = DVec2::new(10.0, -4.0);
    assert_eq!(n.drag(step, VIEW, &s), Some(Motion::Pan(step)));
    for side in [Button::Left, Button::Right] {
        n.button(Button::Middle, false, s.preset);
        n.button(Button::Middle, true, s.preset);
        assert!(n.button(side, true, s.preset), "starts a rotation");
        assert_eq!(n.mode(), Mode::Rotate);
        let Some(Motion::Rotate { yaw, pitch }) = n.drag(step, VIEW, &s) else {
            panic!("not rotating");
        };
        assert!((yaw + 10.0 * 0.4f64.to_radians()).abs() < 1e-12);
        assert!((pitch - 4.0 * 0.4f64.to_radians()).abs() < 1e-12);
        // Released with the middle still held: dragging zooms.
        n.button(side, false, s.preset);
        assert_eq!(n.mode(), Mode::Zoom);
        let up = n.drag(DVec2::new(0.0, -50.0), VIEW, &s);
        let Some(Motion::Zoom { factor, anchor }) = up else {
            panic!("not zooming");
        };
        assert!((factor - (-50.0 * 0.008f64).exp()).abs() < 1e-12);
        assert_eq!(anchor, VIEW / 2.0);
    }
    n.button(Button::Middle, false, s.preset);
    assert_eq!(n.mode(), Mode::Idle);
    assert_eq!(n.drag(step, VIEW, &s), None);
}

#[test]
fn orbit_preset_rotates_with_right_and_pans_with_middle() {
    let s = nav_settings("orbit");
    assert_eq!(s.preset, Preset::Orbit);
    let mut n = Navigator::default();
    assert!(n.button(Button::Right, true, s.preset));
    assert_eq!(n.mode(), Mode::Rotate);
    n.button(Button::Right, false, s.preset);
    n.button(Button::Middle, true, s.preset);
    assert_eq!(n.mode(), Mode::Pan);
    n.button(Button::Left, true, s.preset);
    assert_eq!(n.mode(), Mode::Pan, "no chord in this preset");
}

#[test]
fn inversion_and_wheel_zoom_at_the_cursor() {
    let mut s = nav_settings("catia");
    let cursor = DVec2::new(600.0, 100.0);
    let Motion::Zoom { factor, anchor } = wheel(1.0, cursor, &s) else {
        panic!();
    };
    assert!((factor - 1.0 / 1.15).abs() < 1e-12 && anchor == cursor);
    s.invert_wheel = true;
    let Motion::Zoom { factor, .. } = wheel(1.0, cursor, &s) else {
        panic!();
    };
    assert!((factor - 1.15).abs() < 1e-12);
    s.invert_pan = true;
    let mut n = Navigator::default();
    n.button(Button::Middle, true, s.preset);
    let d = DVec2::new(3.0, 2.0);
    assert_eq!(n.drag(d, VIEW, &s), Some(Motion::Pan(-d)));
}

#[test]
fn dragging_right_turns_the_model_right() {
    let mut camera = Camera::default();
    camera.set_view(StandardView::Front);
    camera.pivot = camera.target();
    let s = nav_settings("orbit");
    let mut n = Navigator::default();
    n.button(Button::Right, true, s.preset);
    // The point nearest the viewer must follow the mouse.
    let near = camera.pivot - camera.forward() * 10.0;
    let motion = n.drag(DVec2::new(20.0, 0.0), VIEW, &s).unwrap();
    apply(&mut camera, motion, VIEW);
    assert!((near - camera.pivot).dot(camera.right()) > 0.0);
    let motion = n.drag(DVec2::new(0.0, 20.0), VIEW, &s).unwrap();
    apply(&mut camera, motion, VIEW);
    assert!(camera.forward().z < 0.0, "drag down looks from above");
}

fn params(duration: f64) -> ViewParams {
    ViewParams {
        projection: Projection::Perspective,
        fov_y: 30f64.to_radians(),
        fit_margin: 1.1,
        duration,
        fit_on_standard: false,
    }
}

#[test]
fn view_requests_animate_and_can_be_instant() {
    let bounds = mf_render::Bounds::new(DVec3::splat(-50.0), DVec3::splat(50.0));
    let mut view = ViewState::default();
    view.size = VIEW;
    view.update(Some(bounds), 0.0, &params(0.2), 0.0);
    assert!(view.settled());
    let start = view.camera.forward();
    view.request(Request::Standard(StandardView::Top));
    assert!(!view.settled());
    view.update(Some(bounds), 0.0, &params(0.2), 1.0);
    view.update(Some(bounds), 0.0, &params(0.2), 1.1);
    let half = view.camera.forward();
    assert!(view.animating() && half.distance(start) > 0.1);
    assert!(half.distance(DVec3::NEG_Z) > 0.1);
    view.update(Some(bounds), 0.0, &params(0.2), 1.3);
    assert!(view.settled());
    assert!(view.camera.forward().distance(DVec3::NEG_Z) < 1e-9);
    view.request(Request::Standard(StandardView::Front));
    view.update(Some(bounds), 0.0, &params(0.0), 2.0);
    assert!(view.settled() && view.camera.forward().distance(DVec3::Y) < 1e-9);
}

#[test]
fn triad_axes_snap_to_the_standard_views() {
    let mut camera = Camera::default();
    let origin = Pos2::new(500.0, 500.0);
    let length = 46.0;
    for (index, (dir, _)) in triad::axes(&camera).iter().enumerate() {
        let tip = origin + *dir * length;
        assert_eq!(triad::hit(&camera, origin, length, 12.0, tip), Some(index));
    }
    assert_eq!(
        triad::hit(&camera, origin, length, 12.0, Pos2::new(0.0, 0.0)),
        None
    );
    for (axis, first, second) in [
        (0, StandardView::Right, StandardView::Left),
        (1, StandardView::Back, StandardView::Front),
        (2, StandardView::Top, StandardView::Bottom),
    ] {
        camera.set_view(StandardView::Isometric);
        assert_eq!(triad::snap(axis, &camera), first);
        camera.set_view(first);
        assert_eq!(triad::snap(axis, &camera), second);
    }
    // Looking from the front, x points right and z up.
    camera.set_view(StandardView::Front);
    let axes = triad::axes(&camera);
    assert!(axes[0].0.x > 0.99 && axes[2].0.y < -0.99);
    assert!(axes[1].1 < -0.99, "y points away");
}

struct Fake(Option<u32>);

impl Picker for Fake {
    fn pick(&self, _pixel: [u32; 2]) -> Option<u32> {
        self.0
    }
}

#[test]
fn a_click_becomes_a_select_command() {
    let (command, args) = click(&Fake(Some(4)), [1, 2], true);
    assert_eq!(command, "edit.select");
    assert_eq!((&args["id"], &args["toggle"]), (&4.into(), &true.into()));
    let (_, args) = click(&Fake(None), [1, 2], false);
    assert_eq!(args["id"], 0);
    assert!(toggling(Some("ctrl"), Modifiers::CTRL));
    assert!(toggling(Some("shift"), Modifiers::SHIFT));
    assert!(!toggling(Some("alt"), Modifiers::CTRL));
}

#[test]
fn image_rect_is_on_whole_pixels() {
    let rect = Rect::from_min_max(Pos2::new(0.3, 76.2), Pos2::new(1000.1, 700.7));
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let at = PixelRect::new(rect, scale);
        for v in [at.rect.min, at.rect.max] {
            let px = v.to_vec2() * scale;
            assert!((px - px.round()).length() < 1e-3, "{scale}: {px:?}");
        }
        assert!((at.rect.width() * scale - at.size[0] as f32).abs() < 1e-3);
        assert_eq!(at.local(at.rect.min), DVec2::ZERO);
    }
}

/// Instances of one triangle.
struct Fixed {
    revision: u64,
    shapes: Vec<SceneShape>,
    instances: Vec<SceneInstance>,
}

impl Fixed {
    fn new(revision: u64, count: u32) -> Self {
        let mesh = mf_render::MeshData {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            edge_lines: Vec::new(),
        };
        let shape = SceneShape {
            key: 1,
            lods: Arc::new(vec![mesh]),
            bounds: mf_render::Bounds::new(DVec3::ZERO, DVec3::ONE),
        };
        let instances = (1..=count)
            .map(|pick_id| SceneInstance {
                shape: 1,
                transform: glam::DMat4::IDENTITY,
                color: [0.5; 4],
                pick_id,
                visible: true,
                selected: false,
            })
            .collect();
        Self {
            revision,
            shapes: vec![shape],
            instances,
        }
    }
}

impl SceneSource for Fixed {
    fn revision(&self) -> u64 {
        self.revision
    }
    fn shapes(&self) -> &[SceneShape] {
        &self.shapes
    }
    fn instances(&self) -> &[SceneInstance] {
        &self.instances
    }
    fn quads(&self) -> &[mf_render::Quad] {
        &[]
    }
}

#[test]
fn scene_sync_follows_the_source() {
    let mut source = Fixed::new(1, 20);
    let mut sync = SceneSync::default();
    assert!(sync.update(&source));
    assert!(!sync.update(&source));
    assert_eq!(sync.scene.instance_count(), 20);
    source.instances[6].selected = true;
    source.instances.remove(0);
    source.revision = 2;
    assert!(sync.update(&source));
    assert_eq!(sync.scene.instance_count(), 19);
    assert!(sync.set_highlight(HashSet::from([3, 4])));
    assert!(!sync.set_highlight(HashSet::from([4, 3])));
    assert!(sync.set_highlight(HashSet::new()));
    // New geometry under the same key replaces the shape and its placements.
    source = Fixed::new(3, 6);
    assert!(sync.update(&source));
    assert_eq!(sync.scene.instance_count(), 6);
}

#[test]
fn a_fit_keeps_clear_of_covered_height_and_follows_resizes() {
    let bounds = mf_render::Bounds::new(DVec3::splat(-50.0), DVec3::splat(50.0));
    let mut view = ViewState::default();
    let inside = |view: &ViewState, covered: f64| {
        let camera = &view.camera;
        let matrix = camera.projection_matrix(view.size.x / view.size.y) * camera.view_matrix();
        for corner in bounds.corners() {
            let clip = matrix * corner.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            let pixel_y = (1.0 - ndc.y) / 2.0 * view.size.y;
            assert!(ndc.x.abs() <= 1.0 && pixel_y >= 0.0, "{ndc:?}");
            assert!(pixel_y <= view.size.y - covered + 1.0, "{pixel_y}");
        }
    };
    view.size = VIEW;
    view.update(Some(bounds), 0.0, &params(0.0), 0.0);
    inside(&view, 0.0);
    view.update(Some(bounds), 150.0, &params(0.0), 0.1);
    inside(&view, 150.0);
    view.size = DVec2::new(400.0, 900.0);
    view.update(Some(bounds), 150.0, &params(0.0), 0.2);
    inside(&view, 150.0);
    // Once the user has moved the camera, a resize leaves it alone.
    view.cancel_transition();
    let held = view.camera;
    view.size = VIEW;
    view.update(Some(bounds), 0.0, &params(0.0), 0.3);
    assert_eq!(view.camera, held);
}
