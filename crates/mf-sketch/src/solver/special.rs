//! Equations of the fix and tangent constraints.

use mf_math::DVec2;

use super::build::{Builder, Params, side};
use super::forms::Form;
use super::tangent::Contacts;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;

impl Builder<'_> {
    pub(super) fn fix(&mut self, id: EntityId, values: &[f64]) -> Result<(), SketchError> {
        let s = self.s;
        let g = &s.entity(id)?.geometry;
        let mut params = Vec::new();
        match g {
            Geometry::Point { .. } => {
                let at = self.p.at(id)?;
                params.extend([at, at + 1]);
            }
            Geometry::Arc { .. } => {}
            Geometry::EllipseArc {
                center, start, end, ..
            } => {
                // The ends only need their bearings held.
                let c = self.p.at(*center)?;
                let own = self.p.at(id)?;
                if let [cx, cy, sx, sy, ex, ey, rx, ry, phi] = *values {
                    self.length_eq(Form::Value(c, cx));
                    self.length_eq(Form::Value(c + 1, cy));
                    self.length_eq(Form::Value(own, rx));
                    self.length_eq(Form::Value(own + 1, ry));
                    let w = v_len(&self.p, own + 2);
                    self.push(Form::Value(own + 2, phi), w, true);
                    for (p, x, y) in [(start, sx, sy), (end, ex, ey)] {
                        let u = DVec2::new(x - cx, y - cy).normalize_or(DVec2::X);
                        let (c, p) = (self.p.pref(*center)?, self.p.pref(*p)?);
                        self.length_eq(Form::Bearing(c, p, u.x, u.y));
                    }
                }
                return Ok(());
            }
            _ => {
                for q in g.points() {
                    let at = self.p.at(q)?;
                    params.extend([at, at + 1]);
                }
            }
        }
        match *g {
            Geometry::Circle { .. } => params.push(self.p.at(id)?),
            Geometry::Ellipse { .. } => {
                let at = self.p.at(id)?;
                params.extend([at, at + 1, at + 2]);
            }
            Geometry::Arc {
                center, start, end, ..
            } => {
                // Five equations: the end only needs its bearing held, its
                // distance from the centre already follows.
                for (q, v) in [center, start].iter().zip(values.chunks(2)) {
                    let at = self.p.at(*q)?;
                    self.length_eq(Form::Value(at, v[0]));
                    self.length_eq(Form::Value(at + 1, v[1]));
                }
                if let [cx, cy, _, _, ex, ey] = *values {
                    let u = DVec2::new(ex - cx, ey - cy).normalize_or(DVec2::X);
                    let (c, e) = (self.p.pref(center)?, self.p.pref(end)?);
                    self.length_eq(Form::Bearing(c, e, u.x, u.y));
                }
            }
            _ => {}
        }
        for (k, (&at, &v)) in params.iter().zip(values).enumerate() {
            // The last ellipse value is an angle.
            if matches!(g, Geometry::Ellipse { .. }) && k == 4 {
                let w = v_len(&self.p, at);
                self.push(Form::Value(at, v), w, true);
            } else {
                self.length_eq(Form::Value(at, v));
            }
        }
        Ok(())
    }

    pub(super) fn tangent(
        &mut self,
        a: EntityId,
        b: EntityId,
        contacts: &Contacts,
    ) -> Result<(), SketchError> {
        let s = self.s;
        let is_line = |id| -> Result<bool, SketchError> {
            Ok(matches!(s.entity(id)?.geometry, Geometry::Line { .. }))
        };
        if is_line(a)? || is_line(b)? {
            let (line, round) = if is_line(a)? { (a, b) } else { (b, a) };
            let l = self.p.line(s, line)?;
            let circ = self.p.circle(s, round)?;
            if let Some(at) = contacts.line_and_round(s, line, round)? {
                let form = Form::TangentAt(l, circ.center, self.p.pref(at)?);
                self.length_eq(form);
            } else {
                let sign = side(self.p.value(Form::LineDistance(circ.center, l, 1.0, 0.0)));
                self.length_eq(Form::TangentLine(l, circ, sign));
            }
            return Ok(());
        }
        let (c1, c2) = (self.p.circle(s, a)?, self.p.circle(s, b)?);
        if let Some(at) = contacts.rounds(s, a, b)? {
            let form = Form::CentresAt(c1.center, c2.center, self.p.pref(at)?);
            self.length_eq(form);
            return Ok(());
        }
        // Outside each other, or one inside the other: whichever is closer.
        let mut best = Form::TangentCircles(c1, c2, 1.0, 1.0);
        for (k1, k2) in [(1.0, -1.0), (-1.0, 1.0)] {
            let other = Form::TangentCircles(c1, c2, k1, k2);
            if self.p.value(other).abs() < self.p.value(best).abs() {
                best = other;
            }
        }
        self.length_eq(best);
        Ok(())
    }
}

/// Lever arm of an ellipse angle: its first radius.
fn v_len(p: &Params, angle_at: usize) -> f64 {
    let r = p.x[angle_at - 2].abs();
    if r > 0.0 { r } else { 1.0 }
}
