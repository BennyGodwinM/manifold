//! Corner fillet and chamfer.

use mf_geom::{Circle2, Curve2, Line2, ParamCurve};
use mf_math::{DVec2, Interval, Tol};

use super::curve::{meet, shape_of};
use super::{EditOptions, EditReport};
use crate::constraint::ConstraintKind as K;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::shape::Shape;
use crate::sketch::{Sketch, positive};

/// Which curves a fillet shortens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CornerTrim {
    /// Both, to where the arc touches.
    #[default]
    All,
    /// The first only.
    First,
    /// Neither.
    Neither,
}

/// One side of a corner.
struct Leg {
    id: EntityId,
    shape: Shape,
    /// Which end is at the corner: 0 start, 1 end.
    which: usize,
    point: EntityId,
    far: EntityId,
}

impl Leg {
    fn corner(&self) -> f64 {
        if self.which == 0 {
            self.shape.range.lo
        } else {
            self.shape.range.hi
        }
    }

    fn far_param(&self) -> f64 {
        if self.which == 0 {
            self.shape.range.hi
        } else {
            self.shape.range.lo
        }
    }

    /// Unit direction at `t` of travel toward the corner.
    fn toward(&self, t: f64) -> DVec2 {
        let d = self.shape.curve.tangent(t);
        if self.which == 0 { -d } else { d }
    }

    /// Point of the leg's line or circle nearest `from`, if it lies strictly
    /// between the corner and the far end.
    fn foot(&self, from: DVec2, radius: f64, tol: &Tol) -> Option<(f64, DVec2)> {
        let (p, t) = match &self.shape.curve {
            Curve2::Line(l) => {
                let t = (from - l.origin()).dot(l.direction());
                (l.eval(t), t)
            }
            Curve2::Circle(c) => {
                let u = (from - c.center()).try_normalize()?;
                let p = [1.0, -1.0]
                    .map(|k| c.center() + u * (k * c.radius()))
                    .into_iter()
                    .min_by(|a, b| {
                        let off = |p: &DVec2| (p.distance(from) - radius).abs();
                        off(a).total_cmp(&off(b))
                    })?;
                let t = c.closest_point(p, tol).t.rem_euclid(std::f64::consts::TAU);
                (p, t)
            }
            _ => return None,
        };
        let inside = |q: f64| p.distance(self.shape.curve.eval(q)) > tol.linear;
        let range = self.shape.range;
        (t > range.lo && t < range.hi && inside(range.lo) && inside(range.hi)).then_some((t, p))
    }

    /// Curves at distance `r` on both sides.
    fn parallels(&self, r: f64, tol: &Tol) -> Vec<Shape> {
        let mut out = Vec::new();
        match &self.shape.curve {
            Curve2::Line(l) => {
                for k in [r, -r] {
                    let origin = l.origin() + l.direction().perp() * k;
                    if let Ok(line) = Line2::new(origin, l.direction()) {
                        let range = self.shape.range;
                        out.push(Shape {
                            curve: Curve2::Line(line),
                            range: Interval {
                                lo: range.lo - r,
                                hi: range.hi + r,
                            },
                            ends: None,
                        });
                    }
                }
            }
            Curve2::Circle(c) => {
                for radius in [c.radius() + r, (c.radius() - r).abs()] {
                    if radius > tol.linear
                        && let Ok(k) = Circle2::new(c.center(), DVec2::X, radius, false)
                    {
                        out.push(Shape {
                            curve: Curve2::Circle(k),
                            range: Interval {
                                lo: 0.0,
                                hi: std::f64::consts::TAU,
                            },
                            ends: None,
                        });
                    }
                }
            }
            _ => {}
        }
        out
    }
}

impl Sketch {
    /// Rounds the corner where two lines or arcs meet with an arc of `radius`,
    /// tangent to both and dimensioned. The corner point stays as a
    /// construction point on both curves.
    pub fn fillet_corner(
        &mut self,
        a: EntityId,
        b: EntityId,
        radius: f64,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        self.fillet_corner_trimming(a, b, radius, CornerTrim::All, tol, o)
    }

    /// [`Sketch::fillet_corner`] that shortens both curves, only the first, or
    /// neither.
    pub fn fillet_corner_trimming(
        &mut self,
        a: EntityId,
        b: EntityId,
        radius: f64,
        trim: CornerTrim,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        positive(radius)?;
        self.transact(tol, o, |s, _| s.fillet(a, b, radius, trim, tol, o))
    }

    /// Cuts the corner where two lines or arcs meet with a line from the point
    /// `d1` from the corner along `a` to the point `d2` from it along `b`
    /// (straight distances), and dimensions both.
    pub fn chamfer_corner(
        &mut self,
        a: EntityId,
        b: EntityId,
        d1: f64,
        d2: f64,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        positive(d1)?;
        positive(d2)?;
        self.transact(tol, o, |s, _| s.chamfer(a, b, [d1, d2], tol))
    }

    fn corner_legs(&self, a: EntityId, b: EntityId, tol: &Tol) -> Result<[Leg; 2], SketchError> {
        if a == b {
            return Err(SketchError::Operation("a corner needs two curves"));
        }
        let ends = |id: EntityId| -> Result<[EntityId; 2], SketchError> {
            match self.editable(id)? {
                Geometry::Line { start, end } | Geometry::Arc { start, end, .. } => {
                    Ok([start, end])
                }
                _ => Err(SketchError::WrongKind {
                    id,
                    expected: "a line or arc",
                }),
            }
        };
        let (ea, eb) = (ends(a)?, ends(b)?);
        let mut found = None;
        for (i, &p) in ea.iter().enumerate() {
            for (j, &q) in eb.iter().enumerate() {
                let shared = p == q;
                let near = self.point(p)?.distance(self.point(q)?) <= tol.linear;
                if near && (found.is_none() || shared) {
                    found = Some((i, j));
                }
            }
        }
        let Some((i, j)) = found else {
            return Err(SketchError::Operation("the curves do not share a corner"));
        };
        let leg = |id, e: [EntityId; 2], which: usize| -> Result<Leg, SketchError> {
            Ok(Leg {
                id,
                shape: shape_of(self, id, tol)?,
                which,
                point: e[which],
                far: e[1 - which],
            })
        };
        Ok([leg(a, ea, i)?, leg(b, eb, j)?])
    }

    fn fillet(
        &mut self,
        a: EntityId,
        b: EntityId,
        r: f64,
        trim: CornerTrim,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<(), SketchError> {
        let [la, lb] = self.corner_legs(a, b, tol)?;
        let corner = self.point(la.point)?;
        // (distance from the corner, centre, tangent points, turns left)
        let mut best: Option<(f64, DVec2, DVec2, DVec2, bool)> = None;
        for pa in la.parallels(r, tol) {
            for pb in lb.parallels(r, tol) {
                let hits = meet((a, &pa), pa.range, (b, &pb), tol, o)?;
                for h in hits.points {
                    let x = h.point;
                    let (Some((ta, qa)), Some((tb, qb))) = (la.foot(x, r, tol), lb.foot(x, r, tol))
                    else {
                        continue;
                    };
                    let off = |q: DVec2| (q.distance(x) - r).abs() > 4.0 * tol.linear;
                    if off(qa) || off(qb) {
                        continue;
                    }
                    let da = la.toward(ta);
                    let ccw = da.perp_dot(x - qa) > 0.0;
                    let spoke = (qb - x) / r;
                    let leaving = if ccw { spoke.perp() } else { -spoke.perp() };
                    // Leaving the arc must head away from the corner along b.
                    if leaving.dot(-lb.toward(tb)) < 0.99 {
                        continue;
                    }
                    let score = qa.distance(corner) + qb.distance(corner);
                    if best.is_none_or(|k| score < k.0) {
                        best = Some((score, x, qa, qb, ccw));
                    }
                }
            }
        }
        let Some((_, x, qa, qb, ccw)) = best else {
            return Err(SketchError::Operation("no fillet of this radius fits"));
        };
        let [pa, pb] = match trim {
            CornerTrim::All => self.cut_corner([&la, &lb], [qa, qb])?,
            CornerTrim::First | CornerTrim::Neither => {
                let pa = self.new_point(qa)?;
                let pb = self.new_point(qb)?;
                if trim == CornerTrim::First {
                    self.shorten_first(&la, &lb, pa)?;
                } else {
                    self.coincide(pa, a)?;
                }
                self.coincide(pb, b)?;
                [pa, pb]
            }
        };
        let center = self.new_point(x)?;
        let arc = self.add_like(
            Geometry::Arc {
                center,
                start: pa,
                end: pb,
                ccw,
            },
            a,
        )?;
        self.add_constraint(K::Tangent { a, b: arc })?;
        self.add_constraint(K::Tangent { a: b, b: arc })?;
        self.add_constraint(K::Radius {
            curve: arc,
            value: r,
        })?;
        Ok(())
    }

    fn chamfer(
        &mut self,
        a: EntityId,
        b: EntityId,
        d: [f64; 2],
        tol: &Tol,
    ) -> Result<(), SketchError> {
        let legs = self.corner_legs(a, b, tol)?;
        let too_far = SketchError::Operation("the chamfer is longer than the curve");
        let mut q = [DVec2::ZERO; 2];
        for ((leg, &d), out) in legs.iter().zip(&d).zip(&mut q) {
            let (from, to) = (leg.corner(), leg.far_param());
            let sign = (to - from).signum();
            let step = match &leg.shape.curve {
                Curve2::Circle(c) if d < 2.0 * c.radius() => 2.0 * (d / (2.0 * c.radius())).asin(),
                Curve2::Line(_) => d,
                _ => return Err(too_far),
            };
            *out = leg.shape.curve.eval(from + sign * step);
            let left = out.distance(leg.shape.curve.eval(to));
            if step >= (to - from).abs() || left <= tol.linear || d <= tol.linear {
                return Err(too_far);
            }
        }
        if q[0].distance(q[1]) <= tol.linear {
            return Err(SketchError::Operation("the chamfer has no length"));
        }
        let corner = legs[0].point;
        let [pa, pb] = self.cut_corner([&legs[0], &legs[1]], q)?;
        self.add_like(Geometry::Line { start: pa, end: pb }, a)?;
        for (p, value) in [(pa, d[0]), (pb, d[1])] {
            self.add_constraint(K::Distance {
                a: corner,
                b: p,
                value,
            })?;
        }
        Ok(())
    }

    /// Ends the first leg at `to`; the second keeps the corner.
    fn shorten_first(&mut self, a: &Leg, b: &Leg, to: EntityId) -> Result<(), SketchError> {
        let corner = a.point;
        if let Some(e) = self.entities.get_mut(&a.id) {
            e.geometry.set_end_point(a.which, to);
        }
        for c in self.constraints.values_mut() {
            if let K::Length { line, value } = c.kind
                && line == a.id
            {
                c.kind = K::Distance {
                    a: a.far,
                    b: corner,
                    value,
                };
            }
        }
        if b.point == corner {
            self.coincide(corner, a.id)?;
        }
        Ok(())
    }

    /// Ends both legs at the new positions, keeping the corner point of the
    /// first as a construction point that carries what referred to the corner.
    fn cut_corner(
        &mut self,
        legs: [&Leg; 2],
        to: [DVec2; 2],
    ) -> Result<[EntityId; 2], SketchError> {
        let corner = legs[0].point;
        let mut ends = [corner; 2];
        for ((leg, p), end) in legs.iter().zip(to).zip(&mut ends) {
            *end = self.new_point(p)?;
            if let Some(e) = self.entities.get_mut(&leg.id) {
                e.geometry.set_end_point(leg.which, *end);
            }
        }
        // A length of a shortened line becomes the distance to the corner.
        for c in self.constraints.values_mut() {
            if let K::Length { line, value } = c.kind
                && let Some(leg) = legs.iter().find(|l| l.id == line)
            {
                c.kind = K::Distance {
                    a: leg.far,
                    b: corner,
                    value,
                };
            }
        }
        let other = legs[1].point;
        if other != corner && self.users(other).is_empty() {
            for c in self.constraints.values_mut() {
                c.kind.retarget(other, corner);
            }
            self.constraints
                .retain(|_, c| !matches!(c.kind, K::Coincident { a, b } if a == b));
            self.remove_entity(other)?;
        }
        self.set_construction(corner, true)?;
        for leg in legs {
            let tied = self.constraints.values().any(|c| {
                matches!(c.kind, K::Coincident { a, b }
                    if (a, b) == (corner, leg.id) || (a, b) == (leg.id, corner))
            });
            if !tied {
                self.coincide(corner, leg.id)?;
            }
        }
        Ok(ends)
    }
}
