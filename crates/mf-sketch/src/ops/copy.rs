//! Mirrored, translated, rotated and scaled copies.

use std::collections::{BTreeMap, BTreeSet};

use mf_math::{DAffine2, DVec2, Tol};

use super::{EditOptions, EditReport, Notes};
use crate::constraint::{ConstraintId, ConstraintKind as K};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, finite_point, positive};
use crate::solver::satisfied;

/// A similarity transform and what it does to angles and lengths.
struct Xform {
    map: DAffine2,
    scale: f64,
    /// Rotation, or twice the direction of the mirror axis.
    turn: f64,
    mirrored: bool,
}

impl Xform {
    fn angle(&self, a: f64) -> f64 {
        if self.mirrored {
            self.turn - a
        } else {
            self.turn + a
        }
    }

    fn geometry(&self, g: &Geometry, id: &BTreeMap<EntityId, EntityId>) -> Geometry {
        let m = |p: &EntityId| id.get(p).copied().unwrap_or(*p);
        match g {
            Geometry::Point { at } => Geometry::Point {
                at: self.map.transform_point2(*at),
            },
            Geometry::Line { start, end } => Geometry::Line {
                start: m(start),
                end: m(end),
            },
            Geometry::Circle { center, radius } => Geometry::Circle {
                center: m(center),
                radius: radius * self.scale,
            },
            Geometry::Arc {
                center,
                start,
                end,
                ccw,
            } => Geometry::Arc {
                center: m(center),
                start: m(start),
                end: m(end),
                ccw: *ccw != self.mirrored,
            },
            Geometry::Ellipse {
                center,
                radius_x,
                radius_y,
                angle,
            } => Geometry::Ellipse {
                center: m(center),
                radius_x: radius_x * self.scale,
                radius_y: radius_y * self.scale,
                angle: self.angle(*angle),
            },
            Geometry::EllipseArc {
                center,
                radius_x,
                radius_y,
                angle,
                start,
                end,
            } => {
                // A mirrored counter-clockwise arc runs from the image of its end.
                let (start, end) = if self.mirrored {
                    (end, start)
                } else {
                    (start, end)
                };
                Geometry::EllipseArc {
                    center: m(center),
                    radius_x: radius_x * self.scale,
                    radius_y: radius_y * self.scale,
                    angle: self.angle(*angle),
                    start: m(start),
                    end: m(end),
                }
            }
            Geometry::Spline { points } => Geometry::Spline {
                points: points.iter().map(m).collect(),
            },
            Geometry::ControlSpline {
                control,
                knots,
                degree,
            } => Geometry::ControlSpline {
                control: control.iter().map(m).collect(),
                knots: knots.clone(),
                degree: *degree,
            },
        }
    }

    /// The constraint on the copies, before checking that it holds.
    fn constraint(&self, kind: &K) -> K {
        let mut k = kind.clone();
        let quarter = (self.turn / std::f64::consts::FRAC_PI_2).round();
        // Quarter turns (and diagonal mirrors) swap the axes.
        let swap = (quarter as i64).rem_euclid(2) == 1;
        if swap {
            k = match k {
                K::Horizontal { line } => K::Vertical { line },
                K::Vertical { line } => K::Horizontal { line },
                K::HorizontalDistance { a, b, value } => K::VerticalDistance { a, b, value },
                K::VerticalDistance { a, b, value } => K::HorizontalDistance { a, b, value },
                other => other,
            };
        }
        match &mut k {
            K::Angle { value, .. } => {
                if self.mirrored {
                    *value = -*value;
                }
            }
            other => {
                if let Some(value) = other.value_mut() {
                    *value *= self.scale;
                }
            }
        }
        k
    }
}

impl Sketch {
    /// Mirrored copies of the entities about the line `axis`. Points on the
    /// axis are shared. With `keep_symmetry` the copies are held by symmetry
    /// constraints, which replace the copies of the internal constraints.
    pub fn mirror(
        &mut self,
        entities: &[EntityId],
        axis: EntityId,
        keep_symmetry: bool,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        let (a, b) = self.line_ends(axis)?;
        let (p, q) = (self.point(a)?, self.point(b)?);
        let Some(u) = (q - p).try_normalize() else {
            return Err(SketchError::Operation("the axis has no length"));
        };
        let turn = 2.0 * u.y.atan2(u.x);
        let linear = DAffine2::from_cols(
            DVec2::new(u.x * u.x - u.y * u.y, 2.0 * u.x * u.y),
            DVec2::new(2.0 * u.x * u.y, u.y * u.y - u.x * u.x),
            DVec2::ZERO,
        );
        let x = Xform {
            map: DAffine2::from_translation(p) * linear * DAffine2::from_translation(-p),
            scale: 1.0,
            turn,
            mirrored: true,
        };
        let chosen: Vec<EntityId> = entities.iter().copied().filter(|&e| e != axis).collect();
        self.transact(tol, o, |s, notes| {
            let map = s.duplicate(&chosen, &x, !keep_symmetry, notes, tol)?;
            if keep_symmetry {
                for (&from, &to) in &map {
                    if from == to {
                        continue;
                    }
                    match s.entity(from)?.geometry {
                        Geometry::Point { .. } => {
                            s.add_constraint(K::Symmetric {
                                a: from,
                                b: to,
                                line: axis,
                            })?;
                        }
                        Geometry::Circle { .. } => {
                            s.add_constraint(K::EqualRadius { a: from, b: to })?;
                        }
                        _ => {}
                    }
                }
            }
            Ok(())
        })
    }

    /// Copies of the entities moved by `by`.
    pub fn translate_copy(
        &mut self,
        entities: &[EntityId],
        by: DVec2,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(by)?;
        if by.length() <= tol.linear {
            return Err(SketchError::Operation("the copy would lie on the original"));
        }
        let x = Xform {
            map: DAffine2::from_translation(by),
            scale: 1.0,
            turn: 0.0,
            mirrored: false,
        };
        self.transact(tol, o, |s, notes| {
            s.duplicate(entities, &x, true, notes, tol).map(|_| ())
        })
    }

    /// `n` copies of the entities, turned about `center` by `angle`, twice
    /// `angle` and so on. Points at the centre are shared.
    pub fn rotate_copy(
        &mut self,
        entities: &[EntityId],
        center: DVec2,
        n: usize,
        angle: f64,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(center)?;
        if n == 0 || n > o.max_copies {
            return Err(SketchError::Operation("number of copies out of range"));
        }
        if !(angle.is_finite() && (angle * n as f64).is_finite()) {
            return Err(SketchError::Invalid("angle is not finite"));
        }
        self.transact(tol, o, |s, notes| {
            for k in 1..=n {
                let turn = angle * k as f64;
                let x = Xform {
                    map: DAffine2::from_translation(center)
                        * DAffine2::from_angle(turn)
                        * DAffine2::from_translation(-center),
                    scale: 1.0,
                    turn,
                    mirrored: false,
                };
                s.duplicate(entities, &x, true, notes, tol)?;
            }
            Ok(())
        })
    }

    /// Copies of the entities scaled by `factor` about `center`; dimensions
    /// are scaled with them.
    pub fn scale_copy(
        &mut self,
        entities: &[EntityId],
        center: DVec2,
        factor: f64,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        finite_point(center)?;
        positive(factor)?;
        let x = Xform {
            map: DAffine2::from_translation(center)
                * DAffine2::from_scale(DVec2::splat(factor))
                * DAffine2::from_translation(-center),
            scale: factor,
            turn: 0.0,
            mirrored: false,
        };
        self.transact(tol, o, |s, notes| {
            s.duplicate(entities, &x, true, notes, tol).map(|_| ())
        })
    }

    /// Copies the selection and the points that define it. Returns the copy of
    /// every selected entity (itself where the transform leaves it in place).
    fn duplicate(
        &mut self,
        entities: &[EntityId],
        x: &Xform,
        with_constraints: bool,
        notes: &mut Notes,
        tol: &Tol,
    ) -> Result<BTreeMap<EntityId, EntityId>, SketchError> {
        let mut chosen = BTreeSet::new();
        for &id in entities {
            chosen.extend(self.entity(id)?.geometry.points());
            chosen.insert(id);
        }
        if chosen.is_empty() {
            return Err(SketchError::Operation("nothing is selected"));
        }
        let held = satisfied(self, tol)?;
        let mut map = BTreeMap::new();
        let points_first = [true, false];
        for points in points_first {
            for &id in &chosen {
                let e = self.entity(id)?.clone();
                if matches!(e.geometry, Geometry::Point { .. }) != points {
                    continue;
                }
                let g = x.geometry(&e.geometry, &map);
                let still = match (&g, &e.geometry) {
                    (Geometry::Point { at }, Geometry::Point { at: was }) => {
                        at.distance(*was) <= tol.linear
                    }
                    _ => g == e.geometry,
                };
                let copy = if still { id } else { self.add_like(g, id)? };
                map.insert(id, copy);
            }
        }
        let originals: Vec<(ConstraintId, K, bool)> = (self.constraints())
            .filter(|(_, c)| c.kind.entities().iter().all(|e| map.contains_key(e)))
            .map(|(i, c)| (i, c.kind.clone(), c.driving))
            .collect();
        let mut added = Vec::new();
        for (id, kind, driving) in originals {
            if kind.entities().iter().all(|e| map.get(e) == Some(e)) {
                continue;
            }
            if !with_constraints {
                notes.skipped.push(id);
                continue;
            }
            let mut copy = x.constraint(&kind);
            for e in copy.entities_mut() {
                *e = map.get(e).copied().unwrap_or(*e);
            }
            if let K::Fix { values, .. } = &mut copy {
                values.clear();
            }
            match self.add_constraint(copy) {
                Ok(new) => {
                    self.set_driving(new, driving)?;
                    added.push((id, new));
                }
                Err(_) => notes.skipped.push(id),
            }
        }
        // A constraint tied to the sketch axes may not survive a rotation.
        let now = satisfied(self, tol)?;
        for (from, new) in added {
            if held.contains(&from) && !now.contains(&new) {
                self.remove_constraint(new)?;
                notes.skipped.push(from);
            }
        }
        Ok(map)
    }
}
