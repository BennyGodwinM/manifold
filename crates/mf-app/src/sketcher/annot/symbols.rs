//! The marks of the geometric constraints.

use egui::{Color32, Painter, Rect, Stroke, StrokeKind, Vec2};
use mf_sketch::ConstraintKind;

/// The mark of a geometric constraint inside `rect`.
pub(super) fn symbol(
    painter: &Painter,
    rect: Rect,
    kind: &ConstraintKind,
    color: Color32,
    width: f32,
) {
    use ConstraintKind as K;
    let stroke = Stroke::new(width, color);
    let at = |x: f32, y: f32| rect.min + Vec2::new(x * rect.width(), y * rect.height());
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([at(a.0, a.1), at(b.0, b.1)], stroke);
    };
    let ring = |x: f32, y: f32, r: f32| {
        painter.circle_stroke(at(x, y), r * rect.width(), stroke);
    };
    match kind {
        K::Horizontal { .. } => {
            line((0.2, 0.2), (0.2, 0.8));
            line((0.8, 0.2), (0.8, 0.8));
            line((0.2, 0.5), (0.8, 0.5));
        }
        K::Vertical { .. } => {
            line((0.2, 0.2), (0.5, 0.8));
            line((0.8, 0.2), (0.5, 0.8));
        }
        K::Parallel { .. } => {
            line((0.2, 0.8), (0.55, 0.2));
            line((0.45, 0.8), (0.8, 0.2));
        }
        K::Perpendicular { .. } => {
            line((0.5, 0.2), (0.5, 0.8));
            line((0.2, 0.8), (0.8, 0.8));
        }
        K::Collinear { .. } => {
            line((0.15, 0.85), (0.4, 0.6));
            line((0.6, 0.4), (0.85, 0.15));
        }
        K::Tangent { .. } => {
            ring(0.5, 0.58, 0.24);
            line((0.15, 0.22), (0.85, 0.22));
        }
        K::Concentric { .. } => {
            ring(0.5, 0.5, 0.34);
            ring(0.5, 0.5, 0.14);
        }
        K::EqualLength { .. } | K::EqualRadius { .. } => {
            line((0.2, 0.38), (0.8, 0.38));
            line((0.2, 0.62), (0.8, 0.62));
        }
        K::Symmetric { .. } => {
            line((0.5, 0.15), (0.5, 0.85));
            line((0.2, 0.35), (0.2, 0.65));
            line((0.8, 0.35), (0.8, 0.65));
        }
        K::Midpoint { .. } => {
            line((0.15, 0.5), (0.85, 0.5));
            painter.circle_filled(at(0.5, 0.5), 0.17 * rect.width(), color);
        }
        K::Fix { .. } => {
            painter.rect_stroke(
                Rect::from_min_max(at(0.25, 0.45), at(0.75, 0.82)),
                1.0,
                stroke,
                StrokeKind::Middle,
            );
            line((0.35, 0.45), (0.35, 0.22));
            line((0.35, 0.22), (0.65, 0.22));
            line((0.65, 0.22), (0.65, 0.45));
        }
        _ => {
            ring(0.5, 0.5, 0.28);
            painter.circle_filled(at(0.5, 0.5), 0.1 * rect.width(), color);
        }
    }
}
