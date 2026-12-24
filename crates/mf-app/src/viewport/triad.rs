//! The orientation triad in the bottom-right corner: follows the camera, and
//! clicking an axis looks along it.

use egui::{Align2, Pos2, Rect, Stroke, Ui, Vec2};
use mf_render::{Camera, StandardView};

use crate::theme::Look;

/// The cosine of an angle that round-off cannot tell from zero.
const ALREADY_FACING: f64 = 1.0 - 1e-6;

/// Length of the drawn axis relative to the label position.
const SHAFT: f32 = 0.8;

/// Each world axis as a screen offset (y down, unit length when it lies in the
/// screen plane) and its depth (positive points towards the viewer).
pub fn axes(camera: &Camera) -> [(Vec2, f64); 3] {
    [glam::DVec3::X, glam::DVec3::Y, glam::DVec3::Z].map(|axis| {
        let screen = Vec2::new(
            axis.dot(camera.right()) as f32,
            -axis.dot(camera.up()) as f32,
        );
        (screen, -axis.dot(camera.forward()))
    })
}

/// The axis whose tip is within `radius` of `at`; the nearest to the viewer
/// wins where tips overlap.
pub fn hit(camera: &Camera, origin: Pos2, length: f32, radius: f32, at: Pos2) -> Option<usize> {
    axes(camera)
        .iter()
        .enumerate()
        .filter(|(_, (dir, _))| (origin + *dir * length).distance(at) <= radius)
        .max_by(|a, b| a.1.1.total_cmp(&b.1.1))
        .map(|(index, _)| index)
}

/// The standard view that looks at the model from the positive end of the
/// axis; if already looking from there, from the negative end.
pub fn snap(axis: usize, camera: &Camera) -> StandardView {
    let (direction, positive, negative) = match axis {
        0 => (glam::DVec3::X, StandardView::Right, StandardView::Left),
        1 => (glam::DVec3::Y, StandardView::Back, StandardView::Front),
        _ => (glam::DVec3::Z, StandardView::Top, StandardView::Bottom),
    };
    // Looking from +axis means the forward direction is -axis.
    if camera.forward().dot(-direction) > ALREADY_FACING {
        negative
    } else {
        positive
    }
}

/// The command that shows a standard view.
pub fn command(view: StandardView) -> &'static str {
    match view {
        StandardView::Front => "view.front",
        StandardView::Back => "view.back",
        StandardView::Left => "view.left",
        StandardView::Right => "view.right",
        StandardView::Top => "view.top",
        StandardView::Bottom => "view.bottom",
        StandardView::Isometric => "view.iso",
    }
}

/// Where the triad sits in a viewport.
pub fn origin(look: &Look, viewport: Rect) -> Pos2 {
    viewport.right_bottom() - Vec2::splat(look.s.margin + look.s.triad)
}

pub fn draw(ui: &Ui, look: &Look, viewport: Rect, camera: &Camera) {
    let origin = origin(look, viewport);
    let length = look.s.triad;
    let painter = ui.painter_at(viewport);
    let axes = axes(camera);
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| axes[a].1.total_cmp(&axes[b].1));
    for i in order {
        let (dir, _) = axes[i];
        let color = look.c.axis[i];
        painter.line_segment(
            [origin, origin + dir * length * SHAFT],
            Stroke::new(look.s.icon_stroke * 1.5, color),
        );
        painter.text(
            origin + dir * length,
            Align2::CENTER_CENTER,
            ["x", "y", "z"][i],
            look.font(look.s.text_small),
            color,
        );
    }
    painter.circle_filled(origin, look.s.icon_stroke * 1.5, look.c.text_dim);
}
