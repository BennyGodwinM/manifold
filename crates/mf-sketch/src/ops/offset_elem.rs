//! Directed lines and arcs, the working elements of an offset.

use std::f64::consts::TAU;

use mf_geom::{Circle2, Curve2, Line2};
use mf_math::angle::{normalize_positive, normalize_signed};
use mf_math::{DVec2, Interval};

use crate::entity::EntityId;
use crate::shape::Shape;
#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    Line {
        a: DVec2,
        b: DVec2,
    },
    /// `sweep` is positive counter-clockwise.
    Arc {
        c: DVec2,
        r: f64,
        from: f64,
        sweep: f64,
    },
}

/// A directed line or arc.
#[derive(Debug, Clone, Copy)]
pub(super) struct Elem {
    pub kind: Kind,
    pub source: Option<EntityId>,
    /// Existing point at the centre of an arc.
    pub center_point: Option<EntityId>,
    /// Distinguishes elements, for shared new centres.
    pub key: usize,
}

fn polar(c: DVec2, r: f64, a: f64) -> DVec2 {
    c + DVec2::from_angle(a) * r
}

pub(super) fn angle_of(v: DVec2) -> f64 {
    v.y.atan2(v.x)
}

impl Elem {
    pub fn ends(&self) -> [DVec2; 2] {
        match self.kind {
            Kind::Line { a, b } => [a, b],
            Kind::Arc { c, r, from, sweep } => [polar(c, r, from), polar(c, r, from + sweep)],
        }
    }

    pub fn arc_data(&self) -> Option<(DVec2, bool)> {
        match self.kind {
            Kind::Line { .. } => None,
            Kind::Arc { c, sweep, .. } => Some((c, sweep > 0.0)),
        }
    }

    pub fn length(&self) -> f64 {
        match self.kind {
            Kind::Line { a, b } => a.distance(b),
            Kind::Arc { r, sweep, .. } => r * sweep.abs(),
        }
    }

    /// Point at the fraction `f` of the length.
    pub fn at(&self, f: f64) -> DVec2 {
        match self.kind {
            Kind::Line { a, b } => a.lerp(b, f),
            Kind::Arc { c, r, from, sweep } => polar(c, r, from + sweep * f),
        }
    }

    /// Unit direction of travel at the fraction `f`.
    pub fn tangent(&self, f: f64) -> DVec2 {
        match self.kind {
            Kind::Line { a, b } => (b - a).normalize_or_zero(),
            Kind::Arc { from, sweep, .. } => {
                DVec2::from_angle(from + sweep * f).perp() * sweep.signum()
            }
        }
    }

    pub fn part(&self, f0: f64, f1: f64) -> Elem {
        let kind = match self.kind {
            Kind::Line { .. } => Kind::Line {
                a: self.at(f0),
                b: self.at(f1),
            },
            Kind::Arc { c, r, from, sweep } => Kind::Arc {
                c,
                r,
                from: from + sweep * f0,
                sweep: sweep * (f1 - f0),
            },
        };
        Elem { kind, ..*self }
    }

    pub fn distance(&self, p: DVec2) -> f64 {
        match self.kind {
            Kind::Line { a, b } => {
                let d = b - a;
                let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                p.distance(a + d * t)
            }
            Kind::Arc { c, r, from, sweep } => {
                let turn = (angle_of(p - c) - from) * sweep.signum();
                if normalize_positive(turn) <= sweep.abs() {
                    (p.distance(c) - r).abs()
                } else {
                    let [a, b] = self.ends();
                    p.distance(a).min(p.distance(b))
                }
            }
        }
    }

    /// Moves one end to `x`, on the same line or circle.
    pub fn set_end(&mut self, which: usize, x: DVec2) {
        match &mut self.kind {
            Kind::Line { a, b } => *(if which == 0 { a } else { b }) = x,
            Kind::Arc { c, from, sweep, .. } => {
                let at = angle_of(x - *c);
                if which == 0 {
                    let d = normalize_signed(at - *from);
                    *from += d;
                    *sweep -= d;
                } else {
                    *sweep += normalize_signed(at - *from - *sweep);
                }
            }
        }
    }

    /// The element as a kernel curve, with its range.
    pub fn shape(&self) -> Option<Shape> {
        let (curve, hi) = match self.kind {
            Kind::Line { a, b } => (Curve2::Line(Line2::through(a, b).ok()?), a.distance(b)),
            Kind::Arc { c, r, from, sweep } => {
                let x = DVec2::from_angle(from);
                let circle = Circle2::new(c, x, r, sweep < 0.0).ok()?;
                (Curve2::Circle(circle), sweep.abs())
            }
        };
        Some(Shape {
            curve,
            range: Interval { lo: 0.0, hi },
            ends: None,
        })
    }

    /// The whole line (out to `reach`) or circle.
    pub fn support(&self, reach: f64) -> Option<Shape> {
        let mut s = self.shape()?;
        s.range = match self.kind {
            Kind::Line { a, b } => Interval {
                lo: -reach,
                hi: a.distance(b) + reach,
            },
            Kind::Arc { .. } => Interval { lo: 0.0, hi: TAU },
        };
        Some(s)
    }
}

/// Area enclosed by a closed chain, positive counter-clockwise.
pub(super) fn signed_area(list: &[Elem]) -> f64 {
    let origin = list.first().map_or(DVec2::ZERO, |e| e.ends()[0]);
    list.iter()
        .map(|e| {
            let [a, b] = e.ends();
            let chord = 0.5 * (a - origin).perp_dot(b - origin);
            match e.kind {
                Kind::Line { .. } => chord,
                Kind::Arc { r, sweep, .. } => chord + 0.5 * r * r * (sweep - sweep.sin()),
            }
        })
        .sum()
}
