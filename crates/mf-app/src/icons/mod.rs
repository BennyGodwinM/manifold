//! The vector icon set, drawn with `egui::Painter` on a 24 x 24 design grid.

mod glyphs;
mod model;
mod sketch;

use egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

use crate::theme::Look;

/// Side length of the design grid the glyphs are drawn on.
const GRID: f32 = 24.0;

/// One drawing primitive, in grid coordinates.
#[derive(Debug, Clone, Copy)]
pub enum Prim {
    /// Open polyline.
    Line(&'static [(f32, f32)]),
    /// Closed polygon outline.
    Loop(&'static [(f32, f32)]),
    /// Highlighted (accent) polyline.
    Mark(&'static [(f32, f32)]),
    /// Accent-filled convex polygon.
    Fill(&'static [(f32, f32)]),
    Circle(f32, f32, f32),
    /// Accent dot.
    Dot(f32, f32, f32),
    /// Arc: centre, radius, start and end angle in degrees (y down).
    Arc(f32, f32, f32, f32, f32),
}

/// Draw the icon called `name` centred in `rect`. Unknown names draw a box.
pub fn draw(painter: &Painter, rect: Rect, name: &str, line: Color32, accent: Color32, width: f32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - Vec2::splat(side / 2.0);
    let scale = side / GRID;
    let at = |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale);
    let path = |points: &[(f32, f32)]| points.iter().map(|&(x, y)| at(x, y)).collect::<Vec<_>>();
    let stroke = Stroke::new(width, line);
    let mark = Stroke::new(width, accent);
    for prim in glyphs::glyph(name) {
        match *prim {
            Prim::Line(p) => drop(painter.add(Shape::line(path(p), stroke))),
            Prim::Loop(p) => drop(painter.add(Shape::closed_line(path(p), stroke))),
            Prim::Mark(p) => drop(painter.add(Shape::line(path(p), mark))),
            Prim::Fill(p) => drop(painter.add(Shape::convex_polygon(
                path(p),
                accent.gamma_multiply(0.45),
                mark,
            ))),
            Prim::Circle(x, y, r) => drop(painter.circle_stroke(at(x, y), r * scale, stroke)),
            Prim::Dot(x, y, r) => drop(painter.circle_filled(at(x, y), r * scale, accent)),
            Prim::Arc(x, y, r, from, to) => {
                let steps = 24;
                let points = (0..=steps)
                    .map(|i| {
                        let a = (from + (to - from) * i as f32 / steps as f32).to_radians();
                        at(x + r * a.cos(), y + r * a.sin())
                    })
                    .collect::<Vec<_>>();
                painter.add(Shape::line(points, stroke));
            }
        }
    }
}

/// True if the set has an icon of this name.
#[cfg(test)]
pub fn exists(name: &str) -> bool {
    glyphs::NAMES.contains(&name)
}

/// A square frameless button showing an icon, with a tooltip. `label` is its
/// accessible name.
pub fn button(ui: &mut Ui, look: &Look, name: &str, label: &str, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(look.s.button), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, look.radius(), look.c.hover);
    }
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(look.s.icon));
    draw(
        ui.painter(),
        inner,
        name,
        look.c.icon,
        look.c.accent,
        look.s.icon_stroke,
    );
    crate::a11y::node::button(&response, label);
    if label != tooltip {
        crate::a11y::node::edit(&response, |node| node.set_description(tooltip));
    }
    response.on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    #[test]
    fn set_has_at_least_thirty_icons() {
        assert!(super::glyphs::NAMES.len() >= 30);
        for name in super::glyphs::NAMES {
            assert!(!super::glyphs::glyph(name).is_empty(), "{name}");
        }
    }
}
