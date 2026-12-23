//! Where the next point of a tool goes: snapping, typed values and the sweep
//! of an arc.

use std::f64::consts::{PI, TAU};

use mf_math::DVec2;

use super::{Active, Tool};
use crate::sketcher::snap::{Snap, Snapper, quarter};
use crate::sketcher::typed::{Field, Locks};

impl Active {
    /// Where the next point goes for a pointer position: snapped, then held to
    /// whatever has been typed.
    pub fn snap(&mut self, snapper: &Snapper<'_>, cursor: DVec2, locks: &Locks) -> Snap {
        let from = self.from();
        let mut snap = match (self.tool, self.stage(), from) {
            (Tool::Line, 1, Some(f)) => snapper.line(cursor, f),
            (Tool::Profile, 1.., Some(f)) if !self.arcing() => snapper.line(cursor, f),
            (Tool::Circle, 1, Some(f)) => snapper.radius(cursor, f),
            (Tool::Arc, 1, Some(f)) => snapper.radius(cursor, f),
            _ => snapper.point(cursor),
        };
        if self.tool == Tool::Arc && self.anchors.len() == 2 {
            // The end lies on the circle of the start.
            let (c, a) = (self.anchors[0].pos, self.anchors[1].pos);
            let out = (snap.pos - c).try_normalize().unwrap_or(DVec2::X);
            let on = c + out * c.distance(a);
            if on.distance(snap.pos) > snapper.reach {
                snap = Snap::free(on);
            }
            snap.pos = on;
            self.track(c, a, snap.pos);
        }
        if !locks.any() {
            return snap;
        }
        let pos = self.held(snap.pos, locks);
        if pos != snap.pos {
            snap = Snap::free(pos);
            if self.tool == Tool::Arc && self.anchors.len() == 2 {
                let (c, a) = (self.anchors[0].pos, self.anchors[1].pos);
                self.track(c, a, pos);
            }
        }
        snap
    }

    /// Follows the pointer round the arc, so that it may run either way.
    fn track(&mut self, centre: DVec2, start: DVec2, at: DVec2) {
        let angle = (at - centre).to_angle();
        if self.sweep == 0.0 {
            self.last_angle = (start - centre).to_angle();
        }
        let step = (angle - self.last_angle + PI).rem_euclid(TAU) - PI;
        self.sweep = (self.sweep + step).clamp(-TAU, TAU);
        self.last_angle = angle;
    }

    /// `pos` with the typed values put into it.
    fn held(&self, pos: DVec2, locks: &Locks) -> DVec2 {
        use Field::{Angle, Height, Horizontal, Length, Radius, Vertical, Width};
        let from = self.anchors.last().map(|a| a.pos).or(self.from());
        // Polar values are about the tool's centre or start.
        let about = match self.tool {
            Tool::Arc | Tool::Circle | Tool::Ellipse => self.anchors.first().map(|a| a.pos),
            _ => from,
        };
        let mut out = pos;
        if let Some(about) = about {
            if let Some(width) = locks.get(Width) {
                let corner = self.anchors.first().map_or(about, |a| a.pos);
                let half = if self.tool == Tool::CentredRectangle {
                    0.5
                } else {
                    1.0
                };
                out.x = corner.x + (width.abs() * half).copysign(pos.x - corner.x);
            }
            if let Some(height) = locks.get(Height) {
                let corner = self.anchors.first().map_or(about, |a| a.pos);
                let half = if self.tool == Tool::CentredRectangle {
                    0.5
                } else {
                    1.0
                };
                out.y = corner.y + (height.abs() * half).copysign(pos.y - corner.y);
            }
            let length = locks.get(Length).or_else(|| locks.get(Radius));
            if length.is_some() || locks.get(Angle).is_some() {
                let offset = pos - about;
                let angle = locks.get(Angle).unwrap_or_else(|| offset.to_angle());
                let mut length = length.unwrap_or_else(|| {
                    if self.tool == Tool::Arc && self.anchors.len() == 2 {
                        about.distance(self.anchors[1].pos)
                    } else {
                        offset.length()
                    }
                });
                if self.tool == Tool::Arc && self.anchors.len() == 2 {
                    length = about.distance(self.anchors[1].pos);
                }
                let unit = match quarter(angle) {
                    Some(0) => DVec2::X,
                    Some(1) => DVec2::Y,
                    Some(2) => DVec2::NEG_X,
                    Some(3) => DVec2::NEG_Y,
                    _ => DVec2::from_angle(angle),
                };
                out = about + unit * length.abs();
            }
        }
        if let Some(h) = locks.get(Horizontal) {
            out.x = h;
        }
        if let Some(v) = locks.get(Vertical) {
            out.y = v;
        }
        out
    }
}
