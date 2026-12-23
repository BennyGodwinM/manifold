//! Break and extend.

use std::f64::consts::{PI, TAU};

use mf_geom::ParamCurve;
use mf_math::{DVec2, Interval, Tol};

use super::curve::{cutters, param_near, periodic, piece, shape_of, tie};
use super::{EditOptions, EditReport, End};
use crate::constraint::ConstraintKind;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, finite_point};

impl Sketch {
    /// Splits `entity` at the point of it nearest to `at` into two entities
    /// sharing that point. A circle or ellipse is split there and opposite.
    pub fn break_at(
        &mut self,
        entity: EntityId,
        at: DVec2,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(at)?;
        self.transact(tol, o, |s, _| s.divide(entity, at, tol))
    }

    pub(super) fn divide(&mut self, id: EntityId, at: DVec2, tol: &Tol) -> Result<(), SketchError> {
        let g = self.editable(id)?;
        let shape = shape_of(self, id, tol)?;
        let (lo, hi) = (shape.range.lo, shape.range.hi);
        let t = param_near(&shape, at, tol);
        let here = shape.curve.eval(t);
        let inside = |p: DVec2| p.distance(here) > tol.linear;
        if periodic(&g) {
            let m = self.new_point(here)?;
            let n = self.new_point(shape.curve.eval(t + PI))?;
            let first = piece(self, &g, &shape, t, t + PI, [m, n])?;
            let second = piece(self, &g, &shape, t + PI, t + TAU, [n, m])?;
            if let Some(e) = self.entities.get_mut(&id) {
                e.geometry = first;
            }
            self.add_like(second, id)?;
            return Ok(());
        }
        let Some([start, end]) = g.end_points() else {
            return Err(SketchError::Operation("the curve has no ends"));
        };
        if !(inside(shape.curve.eval(lo)) && inside(shape.curve.eval(hi))) {
            return Err(SketchError::Operation("cannot break at an end"));
        }
        let m = self.new_point(here)?;
        let first = piece(self, &g, &shape, lo, t, [start, m])?;
        let second = piece(self, &g, &shape, t, hi, [m, end])?;
        let tangent = match (&first, &second) {
            (
                Geometry::ControlSpline {
                    control: a, degree, ..
                },
                Geometry::ControlSpline { control: b, .. },
            ) if *degree >= 2 => a.iter().rev().nth(1).copied().zip(b.get(1).copied()),
            _ => None,
        };
        let defining = g.points();
        if let Some(e) = self.entities.get_mut(&id) {
            e.geometry = first;
        }
        let other = self.add_like(second, id)?;
        if matches!(g, Geometry::Line { .. }) {
            self.add_constraint(ConstraintKind::Collinear { a: id, b: other })?;
        }
        if let Some((before, after)) = tangent {
            // The neighbours of the joint stay in line with it.
            let handle = self.add_line(before, after)?;
            self.set_construction(handle, true)?;
            self.coincide(m, handle)?;
        }
        self.drop_orphans(&defining)
    }

    /// Lengthens a line or arc at one end to the nearest non-construction curve
    /// ahead and ties the new end to it.
    pub fn extend(
        &mut self,
        entity: EntityId,
        end: End,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        self.transact(tol, o, |s, _| s.lengthen(entity, end, tol, o))
    }

    fn lengthen(
        &mut self,
        id: EntityId,
        end: End,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<(), SketchError> {
        let g = self.editable(id)?;
        if !matches!(g, Geometry::Line { .. } | Geometry::Arc { .. }) {
            return Err(SketchError::WrongKind {
                id,
                expected: "a line or arc",
            });
        }
        let shape = shape_of(self, id, tol)?;
        let (lo, hi) = (shape.range.lo, shape.range.hi);
        let forward = end == End::End;
        // Beyond the end, as parameters of the same line or circle.
        let beyond = if matches!(g, Geometry::Line { .. }) {
            let p = shape.curve.eval(if forward { hi } else { lo });
            let reach = self.reach(p, tol)?;
            if forward {
                Interval {
                    lo: hi,
                    hi: hi + reach,
                }
            } else {
                Interval {
                    lo: lo - reach,
                    hi: lo,
                }
            }
        } else {
            Interval {
                lo: hi,
                hi: lo + TAU,
            }
        };
        let here = shape.curve.eval(if forward { hi } else { lo });
        let other = shape.curve.eval(if forward { lo } else { hi });
        let ahead = cutters(self, id, &shape, beyond, tol, o)?
            .into_iter()
            .filter(|&(t, _)| {
                let p = shape.curve.eval(t);
                p.distance(here) > tol.linear && p.distance(other) > tol.linear
            });
        // Sorted by parameter: nearest first going forward, last going back.
        let found = if forward {
            ahead.into_iter().next()
        } else {
            ahead.into_iter().next_back()
        };
        let Some((t, target)) = found else {
            return Err(SketchError::Operation("nothing to extend to"));
        };
        let to = shape.curve.eval(t);
        let which = usize::from(forward);
        let Some(old) = g.end_points().map(|e| e[which]) else {
            return Err(SketchError::Operation("the curve has no ends"));
        };
        let movable = self.users(old) == [id] && !self.entity(old)?.reference;
        let point = if movable {
            self.set_point(old, to)?;
            old
        } else {
            let p = self.new_point(to)?;
            if let Some(e) = self.entities.get_mut(&id) {
                e.geometry.set_end_point(which, p);
            }
            p
        };
        tie(self, point, target, tol)
    }

    /// A length from `p` past every curve of the sketch.
    fn reach(&self, p: DVec2, tol: &Tol) -> Result<f64, SketchError> {
        let mut far = 0.0_f64;
        for (id, e) in self.entities() {
            if matches!(e.geometry, Geometry::Point { .. }) {
                continue;
            }
            if let Ok(c) = shape_of(self, id, tol)
                && let Ok(b) = c.curve.bounding_box(c.range)
            {
                let d = (b.min - p).abs().max((b.max - p).abs());
                far = far.max(d.length());
            }
        }
        Ok(far + 1.0)
    }
}
