//! Dimension lines with their values, where they were put or else clear of the
//! geometry.

use egui::{Pos2, Shape, Stroke};
use mf_feat::UnitKind;
use mf_math::DVec2;
use mf_sketch::{Constraint, ConstraintId, ConstraintKind, EntityId, Geometry};

use super::Draw;
use crate::sketcher::measure::{anchor, sector, shown, vertex};

/// Two dimension ends this close to one screen line, relative to their
/// distance, are drawn as aligned: below a pixel on any screen.
const DRAWN_ALIGNED: f64 = 1e-3;

/// One dimension being drawn.
#[derive(Clone, Copy)]
struct Item<'c> {
    id: ConstraintId,
    c: &'c Constraint,
    /// Where its value was put.
    at: Option<DVec2>,
}

impl Draw<'_> {
    /// A dimension line from `p` to `q`, each joined to what it measures, the
    /// value `along` it from `p` or in the middle.
    fn span(
        &mut self,
        item: Item,
        ends: [DVec2; 2],
        line: [DVec2; 2],
        value: f64,
        text_at: Option<f64>,
    ) {
        let color = self.ink(item.id, item.c);
        let thin = Stroke::new(self.look.s.line.max(1.0), color);
        let [mut p, mut q] = line;
        // A second dimension in the same place goes further out.
        let gap = f64::from(self.look.s.sketch.dim_offset) * self.k.scale * 0.7;
        // Values are written level, so upright lines stand further apart.
        let away = (p - ends[0]).normalize_or_zero();
        let out = away * gap * (1.0 + 1.6 * away.x.abs());
        // Two lines clash when they run side by side over a shared stretch.
        let clash = |s: &[DVec2; 2], p: DVec2, q: DVec2| {
            let Some(u) = (q - p).try_normalize() else {
                return false;
            };
            let along = [(s[0] - p).dot(u), (s[1] - p).dot(u)];
            let shared =
                along[0].max(along[1]).min(p.distance(q)) - along[0].min(along[1]).max(0.0);
            (s[1] - s[0]).perp_dot(u).abs() <= DRAWN_ALIGNED * s[0].distance(s[1])
                && (s[0] - p).perp_dot(u).abs() < gap * 0.9
                && shared > gap * 0.1
        };
        while item.at.is_none() && out != DVec2::ZERO && self.spans.iter().any(|s| clash(s, p, q)) {
            p += out;
            q += out;
        }
        self.spans.push([p, q]);
        for (end, on) in ends.into_iter().zip([p, q]) {
            let past = (on - end).normalize_or_zero() * self.k.scale * 4.0;
            self.segment(
                end,
                on + past,
                Stroke::new(thin.width, color.gamma_multiply(0.6)),
            );
        }
        if let Some((a, b)) = self.segment(p, q, thin) {
            self.arrow(a, b, color);
            self.arrow(b, a, color);
        }
        let text = self.text(item.id, item.c, "", value, UnitKind::Length);
        let along = (q - p).try_normalize().unwrap_or(DVec2::X);
        let at = match text_at {
            None => (p + q) / 2.0,
            Some(t) => {
                // Beyond an end, the dimension line reaches out to the value.
                let length = p.distance(q);
                if t < 0.0 {
                    self.segment(p + along * t, p, thin);
                } else if t > length {
                    self.segment(q, p + along * t, thin);
                }
                p + along * t
            }
        };
        self.label(at, along, text, color);
    }

    pub(super) fn dimension(&mut self, id: ConstraintId, c: &Constraint) {
        use ConstraintKind as K;
        let offset = f64::from(self.look.s.sketch.dim_offset) * self.k.scale;
        let at = self
            .notes
            .places
            .get(&id)
            .and_then(|&p| Some(anchor(self.sketch, &c.kind)? + p));
        let item = Item { id, c, at };
        match c.kind {
            K::Length { line, value } => {
                if let Some((a, b)) = self.line(line) {
                    self.aligned(item, a, b, value);
                }
            }
            K::Distance { a, b, value } => {
                if let (Some(a), Some(b)) = (self.point(a), self.point(b)) {
                    self.aligned(item, a, b, value);
                }
            }
            K::HorizontalDistance { a, b, value } => {
                if let (Some(a), Some(b)) = (self.point(a), self.point(b)) {
                    let below = (a.y + b.y) / 2.0 <= self.middle.y;
                    let y = at.map_or_else(
                        || {
                            if below {
                                a.y.min(b.y) - offset
                            } else {
                                a.y.max(b.y) + offset
                            }
                        },
                        |p| p.y,
                    );
                    let text_at = at.map(|p| (p.x - a.x) * (b.x - a.x).signum());
                    let line = [DVec2::new(a.x, y), DVec2::new(b.x, y)];
                    self.span(item, [a, b], line, value, text_at);
                }
            }
            K::VerticalDistance { a, b, value } => {
                if let (Some(a), Some(b)) = (self.point(a), self.point(b)) {
                    let left = (a.x + b.x) / 2.0 <= self.middle.x;
                    let x = at.map_or_else(
                        || {
                            if left {
                                a.x.min(b.x) - offset
                            } else {
                                a.x.max(b.x) + offset
                            }
                        },
                        |p| p.x,
                    );
                    let text_at = at.map(|p| (p.y - a.y) * (b.y - a.y).signum());
                    let line = [DVec2::new(x, a.y), DVec2::new(x, b.y)];
                    self.span(item, [a, b], line, value, text_at);
                }
            }
            K::PointLineDistance { point, line, value } => {
                if let (Some(p), Some((a, b))) = (self.point(point), self.line(line))
                    && let Some(u) = (b - a).try_normalize()
                {
                    let foot = a + u * (p - a).dot(u);
                    let shift = at.map_or(DVec2::ZERO, |x| u * (x - p).dot(u));
                    let line = [p + shift, foot + shift];
                    let text_at = at.and_then(|x| {
                        Some((x - line[0]).dot((line[1] - line[0]).try_normalize()?))
                    });
                    self.span(item, [p, foot], line, value, text_at);
                }
            }
            K::Angle { a, b, .. } => self.angle(item, a, b, offset),
            K::Radius { curve, value } => self.radial(item, curve, value, "R ", offset),
            K::Diameter { curve, value } => self.radial(item, curve, value, "\u{d8} ", offset),
            K::SemiAxis { curve, y, value } => self.semi_axis(item, curve, y, value),
            _ => {}
        }
    }

    fn aligned(&mut self, item: Item, a: DVec2, b: DVec2, value: f64) {
        let offset = f64::from(self.look.s.sketch.dim_offset) * self.k.scale;
        let Some(unit) = (b - a).try_normalize() else {
            return;
        };
        let out = match item.at {
            Some(p) => unit.perp() * (p - a).dot(unit.perp()),
            None => -self.towards_middle((a + b) / 2.0, unit.perp()) * offset,
        };
        let text_at = item.at.map(|p| (p - a).dot(unit));
        self.span(item, [a, b], [a + out, b + out], value, text_at);
    }

    fn angle(&mut self, item: Item, a: EntityId, b: EntityId, offset: f64) {
        let (Some((p, q)), Some((r, s))) = (self.line(a), self.line(b)) else {
            return;
        };
        let (u, v) = (q - p, s - r);
        let Some(corner) = vertex(p, u, r, v) else {
            return;
        };
        let value = item.c.kind.value().unwrap_or_default();
        // The sector the value was put in, or the one the angle was made in.
        let (start, sweep, radius) = match item.at {
            Some(at) if at.distance(corner) > 0.0 => {
                let (x, y) = sector(u, v, at - corner);
                let (from, to) = (u * x, v * y);
                (
                    from.to_angle(),
                    from.angle_to(to),
                    at.distance(corner) * 0.85,
                )
            }
            _ => (u.to_angle(), value, offset * 1.4),
        };
        let color = self.ink(item.id, item.c);
        let arc: Vec<DVec2> = (0..=32)
            .map(|i| corner + DVec2::from_angle(start + sweep * f64::from(i) / 32.0) * radius)
            .collect();
        let line: Vec<Pos2> = arc
            .iter()
            .filter_map(|&p| self.projector.screen(p))
            .collect();
        if line.len() > 2 {
            self.arrow(line[0], line[1], color);
            self.arrow(line[line.len() - 1], line[line.len() - 2], color);
        }
        self.trail.extend(line.windows(2).map(|w| [w[0], w[1]]));
        self.painter.add(Shape::line(
            line,
            Stroke::new(self.look.s.line.max(1.0), color),
        ));
        let number = shown(
            self.sketch,
            &item.c.kind,
            self.notes.places.get(&item.id).copied(),
        );
        let text = self.text(item.id, item.c, "", number, UnitKind::Angle);
        let middle = DVec2::from_angle(start + sweep / 2.0);
        let at = item.at.unwrap_or_else(|| corner + middle * radius * 1.25);
        self.label(at, middle.perp(), text, color);
    }

    fn radial(&mut self, item: Item, curve: EntityId, value: f64, prefix: &str, offset: f64) {
        let Some((centre, r)) = self.round(curve) else {
            return;
        };
        let middle = self
            .curve(curve)
            .map(|k| k.eval((k.range.lo + k.range.hi) / 2.0));
        let is_arc = matches!(
            self.sketch.entity(curve).map(|e| &e.geometry),
            Ok(Geometry::Arc { .. })
        );
        let unit = item
            .at
            .and_then(|p| (p - centre).try_normalize())
            .or_else(|| {
                middle
                    .filter(|_| is_arc)
                    .and_then(|m| (m - centre).try_normalize())
            })
            .unwrap_or_else(|| DVec2::new(1.0, 1.0).normalize());
        let color = self.ink(item.id, item.c);
        let thin = Stroke::new(self.look.s.line.max(1.0), color);
        let tip = centre + unit * r;
        let tail = if prefix.starts_with('R') {
            centre
        } else {
            centre - unit * r
        };
        let out = item.at.unwrap_or(tip + unit * offset);
        let far = if out.distance(centre) > r { out } else { tip };
        self.segment(tail, far, thin);
        if let (Some(t), Some(f)) = (self.projector.screen(tip), self.projector.screen(centre)) {
            self.arrow(t, f, color);
        }
        let text = self.text(item.id, item.c, prefix, value, UnitKind::Length);
        self.label(out, unit.perp(), text, color);
    }

    fn semi_axis(&mut self, item: Item, curve: EntityId, y: bool, value: f64) {
        let (centre, angle) = match self.sketch.entity(curve).map(|e| &e.geometry) {
            Ok(
                Geometry::Ellipse { center, angle, .. }
                | Geometry::EllipseArc { center, angle, .. },
            ) => (self.point(*center), *angle),
            _ => return,
        };
        let Some(centre) = centre else { return };
        let x = DVec2::from_angle(angle);
        let mut unit = if y { x.perp() } else { x };
        if item.at.is_some_and(|p| (p - centre).dot(unit) < 0.0) {
            unit = -unit;
        }
        let color = self.ink(item.id, item.c);
        let thin = Stroke::new(self.look.s.line.max(1.0), color);
        let tip = centre + unit * value;
        self.segment(centre, tip, thin);
        if let (Some(t), Some(f)) = (self.projector.screen(tip), self.projector.screen(centre)) {
            self.arrow(t, f, color);
        }
        let prefix = if y { "b " } else { "a " };
        let text = self.text(item.id, item.c, prefix, value, UnitKind::Length);
        let at = item.at.unwrap_or_else(|| centre.lerp(tip, 0.5));
        self.label(at, unit.perp(), text, color);
    }
}
