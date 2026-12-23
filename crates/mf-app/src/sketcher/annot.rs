//! Constraints shown beside their geometry: small glyphs for the geometric ones
//! and dimension lines with their value for the dimensional ones. What is drawn
//! is also reported, for picking.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use mf_doc::Units;
use mf_feat::UnitKind;
use mf_math::DVec2;
use mf_sketch::{Constraint, ConstraintId, ConstraintKind, EntityId, Geometry, Sketch};

mod dimensions;
mod symbols;

use super::Sketcher;
use super::extra::Hit;
use super::model::{Curve, Notes};
use super::plane::Projector;
use crate::doc::units::show;
use crate::theme::Look;
use symbols::symbol;

struct Draw<'a> {
    painter: &'a Painter,
    look: &'a Look,
    units: Units,
    k: &'a Sketcher,
    projector: &'a Projector,
    sketch: &'a Sketch,
    curves: &'a [Curve],
    /// The middle of the sketch: glyphs go towards it, dimensions away.
    middle: DVec2,
    /// Places already taken.
    taken: Vec<Rect>,
    /// The dimension lines drawn so far.
    spans: Vec<[DVec2; 2]>,
    notes: &'a Notes,
    /// Draw only this one, as a preview.
    only: Option<ConstraintId>,
    hits: Vec<Hit>,
    /// Lines and label of the constraint being drawn.
    trail: Vec<[Pos2; 2]>,
    labelled: Rect,
}

impl Draw<'_> {
    fn point(&self, id: EntityId) -> Option<DVec2> {
        self.sketch.point(id).ok()
    }

    fn line(&self, id: EntityId) -> Option<(DVec2, DVec2)> {
        match self.sketch.entity(id).ok()?.geometry {
            Geometry::Line { start, end } => Some((self.point(start)?, self.point(end)?)),
            _ => None,
        }
    }

    fn curve(&self, id: EntityId) -> Option<&Curve> {
        self.curves.iter().find(|c| c.id == id)
    }

    fn round(&self, id: EntityId) -> Option<(DVec2, f64)> {
        match self.sketch.entity(id).ok()?.geometry {
            Geometry::Circle { center, radius } => Some((self.point(center)?, radius)),
            Geometry::Arc { center, start, .. } => {
                let c = self.point(center)?;
                Some((c, c.distance(self.point(start)?)))
            }
            _ => None,
        }
    }

    /// A free square near `at`, moving along `slide` until nothing is there.
    fn place(&mut self, at: Pos2, slide: Vec2, size: Vec2) -> Rect {
        let step = slide * (size.x.max(size.y) + 2.0);
        let found = (0..9)
            .map(|i| {
                let n = (i + 1) / 2;
                let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
                Rect::from_center_size(at + step * (sign * n as f32), size)
            })
            .find(|r| !self.taken.iter().any(|t| t.intersects(*r)))
            .unwrap_or_else(|| Rect::from_center_size(at, size));
        self.taken.push(found);
        found
    }

    fn towards_middle(&self, from: DVec2, normal: DVec2) -> DVec2 {
        if normal.dot(self.middle - from) < 0.0 {
            -normal
        } else {
            normal
        }
    }

    /// Screen direction of a sketch direction at `at`.
    fn screen_direction(&self, at: DVec2, direction: DVec2) -> Vec2 {
        match (
            self.projector.screen(at),
            self.projector.screen(at + direction * self.k.scale * 20.0),
        ) {
            (Some(a), Some(b)) => (b - a).normalized(),
            _ => Vec2::X,
        }
    }

    /// A glyph beside `at` (sketch), offset towards `side`.
    fn glyph(&mut self, id: ConstraintId, c: &Constraint, at: DVec2, side: DVec2, along: DVec2) {
        let Some(screen) = self.projector.screen(at) else {
            return;
        };
        let size = self.look.s.sketch.glyph;
        let offset = self.screen_direction(at, side) * (size * 0.95);
        let slide = self.screen_direction(at, along);
        let rect = self.place(screen + offset, slide, Vec2::splat(size));
        let ink = self.ink(id, c);
        let back = self.look.c.viewport_background.gamma_multiply(0.85);
        self.painter.rect_filled(rect, 3.0, back);
        symbol(self.painter, rect, &c.kind, ink, self.look.s.sketch.line);
        if self.emphasised(id) {
            let edge = Stroke::new(self.look.s.line, ink);
            self.painter
                .rect_stroke(rect.expand(1.0), 3.0, edge, StrokeKind::Outside);
        }
        self.hits.push(Hit {
            id,
            rect,
            lines: Vec::new(),
            dimension: false,
        });
    }

    fn emphasised(&self, id: ConstraintId) -> bool {
        self.k.extra.chosen.contains(&id) || self.k.extra.hover_constraint == Some(id)
    }

    /// Selection first, then clashing constraints, then the kind's colour.
    fn ink(&self, id: ConstraintId, c: &Constraint) -> Color32 {
        let colors = &self.look.c.sketch;
        if self.only.is_some() {
            colors.preview
        } else if self.k.extra.chosen.contains(&id) {
            colors.selected
        } else if self.k.extra.hover_constraint == Some(id) {
            colors.hover
        } else if self.k.model.inconsistent.contains(&id) {
            colors.conflict
        } else if self.k.model.responsible.contains(&id) {
            colors.over
        } else if c.kind.value().is_some() {
            colors.dimension
        } else {
            colors.glyph
        }
    }

    /// A glyph on the middle of a line, or a share of the way along it.
    fn on_line(&mut self, of: ConstraintId, c: &Constraint, id: EntityId, share: f64) {
        let Some((a, b)) = self.line(id) else { return };
        let Some(unit) = (b - a).try_normalize() else {
            return;
        };
        let at = a.lerp(b, share);
        let side = self.towards_middle(at, unit.perp());
        self.glyph(of, c, at, side, unit);
    }

    fn geometric(&mut self, id: ConstraintId, c: &Constraint) {
        use ConstraintKind as K;
        let diagonal = DVec2::new(1.0, 1.0).normalize();
        match c.kind {
            K::Horizontal { line } | K::Vertical { line } => self.on_line(id, c, line, 0.5),
            K::Parallel { a, b }
            | K::Perpendicular { a, b }
            | K::EqualLength { a, b }
            | K::Collinear { a, b } => {
                self.on_line(id, c, a, 0.3);
                self.on_line(id, c, b, 0.3);
            }
            K::Tangent { a, b } => {
                let contact = match (self.line(a), self.line(b), self.round(a), self.round(b)) {
                    (Some((p, q)), _, _, Some((centre, _)))
                    | (_, Some((p, q)), Some((centre, _)), _) => {
                        (q - p).try_normalize().map(|u| p + u * (centre - p).dot(u))
                    }
                    (_, _, Some((c1, r1)), Some((c2, _))) => {
                        (c2 - c1).try_normalize().map(|u| c1 + u * r1)
                    }
                    _ => None,
                };
                if let Some(at) = contact {
                    self.glyph(id, c, at, diagonal, DVec2::X);
                }
            }
            K::Coincident { a, b } => {
                if let Some(at) = self.point(a).or_else(|| self.point(b)) {
                    self.glyph(id, c, at, diagonal, DVec2::X);
                }
            }
            K::Midpoint { point, .. } => {
                if let Some(at) = self.point(point) {
                    self.glyph(id, c, at, diagonal, DVec2::X);
                }
            }
            K::Symmetric { a, b, .. } => {
                for at in [a, b]
                    .into_iter()
                    .filter_map(|p| self.point(p))
                    .collect::<Vec<_>>()
                {
                    self.glyph(id, c, at, diagonal, DVec2::X);
                }
            }
            K::Concentric { a, .. } | K::EqualRadius { a, .. } => {
                if let Some((centre, _)) = self.round(a) {
                    self.glyph(id, c, centre, diagonal, DVec2::X);
                }
            }
            K::Fix { entity, .. } => {
                let at = self
                    .point(entity)
                    .or_else(|| self.curve(entity).map(|c| c.eval(c.range.lo)));
                if let Some(at) = at {
                    self.glyph(id, c, at, DVec2::new(-1.0, -1.0).normalize(), DVec2::X);
                }
            }
            _ => {}
        }
    }

    fn segment(&mut self, a: DVec2, b: DVec2, stroke: Stroke) -> Option<(Pos2, Pos2)> {
        let (a, b) = (self.projector.screen(a)?, self.projector.screen(b)?);
        self.painter.line_segment([a, b], stroke);
        self.trail.push([a, b]);
        Some((a, b))
    }

    fn arrow(&self, tip: Pos2, from: Pos2, color: Color32) {
        let back = (from - tip).normalized() * (self.look.s.sketch.glyph * 0.6);
        let side = back.rot90() * 0.32;
        self.painter.add(Shape::convex_polygon(
            vec![tip, tip + back + side, tip + back - side],
            color,
            Stroke::NONE,
        ));
    }

    fn label(&mut self, at: DVec2, along: DVec2, text: String, color: Color32) {
        let Some(screen) = self.projector.screen(at) else {
            return;
        };
        let font = self.look.font(self.look.s.text_small);
        let galley = self.painter.layout_no_wrap(text, font, color);
        let slide = self.screen_direction(at, along);
        let rect = self.place(screen, slide, galley.size() + Vec2::splat(4.0));
        self.painter
            .rect_filled(rect, 3.0, self.look.c.viewport_background);
        self.painter
            .galley(rect.center() - galley.size() / 2.0, galley, color);
        self.labelled = rect;
    }

    fn text(
        &self,
        id: ConstraintId,
        c: &Constraint,
        prefix: &str,
        value: f64,
        kind: UnitKind,
    ) -> String {
        let unit = if kind == UnitKind::Angle && self.units.angle.symbol() == "deg" {
            "\u{b0}"
        } else {
            ""
        };
        let text = format!("{prefix}{}{unit}", show(self.units, kind, value));
        let text = if c.driving { text } else { format!("({text})") };
        if self.notes.formulas.contains_key(&id) {
            format!("{text}  f(x)")
        } else {
            text
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    painter: &Painter,
    look: &Look,
    units: Units,
    k: &Sketcher,
    projector: &Projector,
    sketch: &Sketch,
    curves: &[Curve],
    preview: Option<(ConstraintId, &Notes)>,
) -> Vec<Hit> {
    let (mut sum, mut count) = (DVec2::ZERO, 0.0);
    for c in curves.iter().filter(|c| !c.construction) {
        for &p in &c.line {
            sum += p;
            count += 1.0;
        }
    }
    let mut draw = Draw {
        painter,
        look,
        units,
        k,
        projector,
        sketch,
        curves,
        middle: sum / f64::max(count, 1.0),
        taken: Vec::new(),
        spans: Vec::new(),
        notes: preview.map_or(&k.model.notes, |p| p.1),
        only: preview.map(|p| p.0),
        hits: Vec::new(),
        trail: Vec::new(),
        labelled: Rect::NOTHING,
    };
    // Keep marks off the points themselves.
    let size = Vec2::splat(look.s.sketch.point * 2.0);
    draw.taken = sketch
        .entities()
        .filter_map(|(id, _)| projector.screen(sketch.point(id).ok()?))
        .map(|at| Rect::from_center_size(at, size))
        .collect();
    // Dimensions first: their place matters more than a glyph's.
    let shown = |id: ConstraintId| draw.only.is_none_or(|o| o == id);
    let (dimensions, others): (Vec<_>, Vec<_>) = sketch
        .constraints()
        .filter(|(id, _)| shown(*id))
        .partition(|(_, c)| c.kind.value().is_some());
    // Those with a chosen place go first: the others keep out of their way.
    let (placed, free): (Vec<_>, Vec<_>) = dimensions
        .into_iter()
        .partition(|(id, _)| draw.notes.places.contains_key(id));
    // Short dimensions lie inside long ones.
    let mut free: Vec<_> = free;
    free.sort_by(|a, b| {
        let size = |c: &Constraint| c.kind.value().unwrap_or_default().abs();
        size(a.1).total_cmp(&size(b.1))
    });
    for (id, c) in placed.into_iter().chain(free) {
        draw.trail.clear();
        draw.labelled = Rect::NOTHING;
        draw.dimension(id, c);
        let lines = std::mem::take(&mut draw.trail);
        draw.hits.push(Hit {
            id,
            rect: draw.labelled,
            lines,
            dimension: true,
        });
    }
    for (id, c) in others {
        draw.geometric(id, c);
    }
    draw.hits
}
