//! Trim.

use mf_geom::ParamCurve;
use mf_math::{DVec2, Interval, Tol};

use super::curve::{after, cutters, param_near, periodic, piece, shape_of, tie};
use super::{EditOptions, EditReport};
use crate::constraint::ConstraintKind;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, finite_point};

/// Where a curve is cut.
#[derive(Debug, Clone, Copy)]
struct Cut {
    t: f64,
    by: EntityId,
}

/// A bound of a kept piece.
#[derive(Debug, Clone, Copy)]
enum Bound {
    /// An end point the curve already has.
    Old(EntityId),
    /// A new point where another curve cuts.
    New(Cut),
}

impl Sketch {
    /// Removes the portion of `entity` containing `pick`, between the nearest
    /// intersections with other non-construction curves; the whole entity if
    /// there are none. New ends are tied to the cutting curves. A closed conic
    /// becomes an arc, a spline a [`Geometry::ControlSpline`].
    pub fn trim(
        &mut self,
        entity: EntityId,
        pick: DVec2,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(pick)?;
        self.transact(tol, o, |s, _| s.cut_out(entity, pick, tol, o))
    }

    fn cut_out(
        &mut self,
        id: EntityId,
        pick: DVec2,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<(), SketchError> {
        let g = self.editable(id)?;
        let shape = shape_of(self, id, tol)?;
        let (lo, hi) = (shape.range.lo, shape.range.hi);
        let picked = param_near(&shape, pick, tol);
        let round = periodic(&g);
        // One cut per place; cuts at the ends of an open curve do not divide it.
        let mut cuts: Vec<(Cut, DVec2)> = Vec::new();
        for (t, by) in cutters(self, id, &shape, shape.range, tol, o)? {
            let p = shape.curve.eval(t);
            let near = |q: DVec2| p.distance(q) <= tol.linear;
            let at_end = !round && (near(shape.curve.eval(lo)) || near(shape.curve.eval(hi)));
            if !at_end && !cuts.iter().any(|c| near(c.1)) {
                cuts.push((Cut { t, by }, p));
            }
        }
        let cuts: Vec<Cut> = cuts.into_iter().map(|c| c.0).collect();
        let old = |which: usize| g.end_points().map(|e| Bound::Old(e[which]));
        let below = cuts.iter().rev().find(|c| c.t < picked).copied();
        let above = cuts.iter().find(|c| c.t >= picked).copied();
        let mut kept: Vec<(Bound, Bound, f64, f64)> = Vec::new();
        // A closed spline whose kept part runs through its seam.
        let seam = !round && shape.ends.is_none();
        if round {
            if cuts.len() >= 2 {
                // Cyclically nearest cuts.
                let a = below.or_else(|| cuts.last().copied());
                let b = above.or_else(|| cuts.first().copied());
                if let (Some(a), Some(b)) = (a, b) {
                    kept.push((Bound::New(b), Bound::New(a), b.t, after(b.t, a.t)));
                }
            }
        } else if seam {
            if cuts.len() >= 2 {
                if let (Some(a), Some(b)) = (below, above) {
                    if let (Some(start), Some(end)) = (old(0), old(1)) {
                        kept.push((Bound::New(b), end, b.t, hi));
                        kept.push((start, Bound::New(a), lo, a.t));
                    }
                } else if let (Some(&a), Some(&b)) = (cuts.first(), cuts.last()) {
                    kept.push((Bound::New(a), Bound::New(b), a.t, b.t));
                }
            }
        } else {
            if let (Some(a), Some(start)) = (below, old(0)) {
                kept.push((start, Bound::New(a), lo, a.t));
            }
            if let (Some(b), Some(end)) = (above, old(1)) {
                kept.push((Bound::New(b), end, b.t, hi));
            }
        }
        let defining = g.points();
        if kept.is_empty() {
            self.remove_entity(id)?;
            return self.drop_orphans(&defining);
        }
        let mut made = Vec::new();
        let mut ties = Vec::new();
        for (from, to, a, b) in kept {
            let mut ends = [EntityId(0); 2];
            for (slot, bound) in ends.iter_mut().zip([from, to]) {
                *slot = match bound {
                    Bound::Old(p) => p,
                    Bound::New(c) => {
                        let p = self.new_point(shape.curve.eval(c.t))?;
                        ties.push((p, c.by));
                        p
                    }
                };
            }
            let range = Interval { lo: a, hi: b };
            made.push(piece(self, &g, &shape, range.lo, range.hi, ends)?);
        }
        let mut made = made.into_iter();
        if let Some(first) = made.next()
            && let Some(e) = self.entities.get_mut(&id)
        {
            e.geometry = first;
        }
        for second in made {
            let other = self.add_like(second, id)?;
            match g {
                Geometry::Line { .. } => {
                    self.add_constraint(ConstraintKind::Collinear { a: id, b: other })?;
                }
                Geometry::Arc { .. } | Geometry::Circle { .. } => {
                    self.add_constraint(ConstraintKind::EqualRadius { a: id, b: other })?;
                }
                _ => {}
            }
        }
        for (p, by) in ties {
            tie(self, p, by, tol)?;
        }
        self.drop_orphans(&defining)
    }
}
