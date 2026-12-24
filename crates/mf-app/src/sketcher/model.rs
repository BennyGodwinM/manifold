//! The sketch as the interface reads it: the document's sketch decoded, its
//! curves as polylines, and the state of every entity. Rebuilt whenever the
//! document changes; it holds nothing of its own.

use std::collections::{BTreeMap, BTreeSet};

use mf_geom::{Curve2, ParamCurve};
use mf_math::{DVec2, Interval, Tol};
use mf_sketch::{ConstraintId, EntityId, EntityStatus, Geometry, Sketch, SolverOptions};

/// Parameter step of a numerical tangent, as a share of the curve's range: the
/// square root of the round-off of an f64, about.
const TANGENT_STEP: f64 = 1e-7;

/// Turn of one drawn segment of a circle or arc, in radians.
const TURN: f64 = 0.07;
/// Segments of a drawn spline or ellipse.
const FREE_SEGMENTS: usize = 128;
/// Rounds of the closest-point and intersection refinements.
const ROUNDS: usize = 48;

/// How constrained an entity is, as CATIA colours it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Under,
    Fixed,
    Over,
    Conflict,
}

#[derive(Debug, Clone)]
pub struct Curve {
    pub id: EntityId,
    pub curve: Curve2,
    pub range: Interval,
    pub construction: bool,
    /// The curve as a polyline and the parameter of each of its points.
    pub line: Vec<DVec2>,
    params: Vec<f64>,
}

impl Curve {
    fn new(
        id: EntityId,
        curve: Curve2,
        range: Interval,
        construction: bool,
        segments: usize,
    ) -> Self {
        let params: Vec<f64> = (0..=segments)
            .map(|i| range.lo + (range.hi - range.lo) * i as f64 / segments as f64)
            .collect();
        let line = params.iter().map(|&t| curve.eval(t)).collect();
        Self {
            id,
            curve,
            range,
            construction,
            line,
            params,
        }
    }

    pub fn eval(&self, t: f64) -> DVec2 {
        self.curve.eval(t)
    }

    /// The parameter and point of the curve nearest `p`.
    pub fn closest(&self, p: DVec2) -> (f64, DVec2) {
        if let Curve2::Line(_) = self.curve {
            let (a, b) = (self.line[0], self.line[self.line.len() - 1]);
            let along = b - a;
            let s = ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
            let t = self.range.lo + (self.range.hi - self.range.lo) * s;
            return (t, a + along * s);
        }
        let nearest = (0..self.line.len())
            .min_by(|&a, &b| {
                let d = |i: usize| self.line[i].distance_squared(p);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(0);
        let mut lo = self.params[nearest.saturating_sub(1)];
        let mut hi = self.params[(nearest + 1).min(self.params.len() - 1)];
        let distance = |t: f64| self.eval(t).distance_squared(p);
        for _ in 0..ROUNDS {
            let third = (hi - lo) / 3.0;
            if distance(lo + third) < distance(hi - third) {
                hi -= third;
            } else {
                lo += third;
            }
        }
        let t = (lo + hi) / 2.0;
        (t, self.eval(t))
    }

    /// Where this curve crosses `other`, at the crossing nearest `near`.
    pub fn crossing(&self, other: &Curve, near: DVec2) -> Option<DVec2> {
        let mut best: Option<(f64, f64, f64)> = None;
        for (i, a) in self.line.windows(2).enumerate() {
            for (j, b) in other.line.windows(2).enumerate() {
                let (r, s) = (a[1] - a[0], b[1] - b[0]);
                let denominator = r.perp_dot(s);
                if denominator == 0.0 {
                    continue;
                }
                let u = (b[0] - a[0]).perp_dot(s) / denominator;
                let v = (b[0] - a[0]).perp_dot(r) / denominator;
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    continue;
                }
                let d = (a[0] + r * u).distance(near);
                if best.is_none_or(|(found, ..)| d < found) {
                    let t = self.params[i] + (self.params[i + 1] - self.params[i]) * u;
                    let w = other.params[j] + (other.params[j + 1] - other.params[j]) * v;
                    best = Some((d, t, w));
                }
            }
        }
        let (_, mut t, mut w) = best?;
        // Newton on the difference, with numerical tangents.
        let tangent = |c: &Curve, t: f64| {
            let h = (c.range.hi - c.range.lo).abs() * TANGENT_STEP;
            (c.eval(t + h) - c.eval(t - h)) / (2.0 * h)
        };
        for _ in 0..ROUNDS {
            let gap = other.eval(w) - self.eval(t);
            let (r, s) = (tangent(self, t), tangent(other, w));
            let denominator = r.perp_dot(s);
            if denominator == 0.0 || gap == DVec2::ZERO {
                break;
            }
            t += gap.perp_dot(s) / denominator;
            w += gap.perp_dot(r) / denominator;
        }
        Some(self.eval(t))
    }
}

/// Everything drawing, snapping and picking read.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub sketch: Sketch,
    pub curves: Vec<Curve>,
    pub points: Vec<(EntityId, DVec2)>,
    /// Points that are the centre of a circle, arc or ellipse.
    pub centres: BTreeSet<EntityId>,
    pub states: BTreeMap<EntityId, State>,
    pub dof: usize,
    /// Constraints that over-constrain or contradict, with those they clash
    /// with.
    pub responsible: BTreeSet<ConstraintId>,
    /// Constraints that are in no way satisfiable together.
    pub inconsistent: BTreeSet<ConstraintId>,
    pub notes: Notes,
    /// The point fixed at the origin, if there is one.
    pub origin: Option<EntityId>,
}

/// What the document notes about the dimensions of a sketch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notes {
    /// Where each value is written, from the middle of what it measures.
    pub places: BTreeMap<ConstraintId, DVec2>,
    /// The formula of each driven dimension.
    pub formulas: BTreeMap<ConstraintId, String>,
}

/// The pick that stands for the origin while no point is there.
pub const ORIGIN: EntityId = EntityId(u64::MAX);

/// Most constraints searched for those responsible for a clash.
const SEARCHED: usize = 250;

fn segments(curve: &Curve2, range: Interval) -> usize {
    match curve {
        Curve2::Line(_) => 1,
        Curve2::Circle(_) => (((range.hi - range.lo).abs() / TURN).ceil() as usize).max(8),
        _ => FREE_SEGMENTS,
    }
}

/// The curves and points of a sketch, without its states.
pub fn shapes(sketch: &Sketch, tol: &Tol) -> (Vec<Curve>, Vec<(EntityId, DVec2)>) {
    let curves = sketch.curves(tol).unwrap_or_else(|e| {
        log::warn!("sketch curves: {e}");
        Vec::new()
    });
    let curves = curves
        .into_iter()
        .map(|c| {
            let n = segments(&c.curve, c.range);
            Curve::new(c.entity, c.curve, c.range, c.construction, n)
        })
        .collect();
    let points = sketch
        .entities()
        .filter_map(|(id, e)| match e.geometry {
            Geometry::Point { at } => Some((id, at)),
            _ => None,
        })
        .collect();
    (curves, points)
}

impl Model {
    pub fn new(sketch: Sketch, notes: Notes, tol: &Tol) -> Self {
        let (curves, points) = shapes(&sketch, tol);
        let origin = points
            .iter()
            .find(|(_, p)| p.length() <= tol.linear)
            .map(|p| p.0);
        let centres = sketch
            .entities()
            .filter_map(|(_, e)| match e.geometry {
                Geometry::Circle { center, .. }
                | Geometry::Arc { center, .. }
                | Geometry::Ellipse { center, .. }
                | Geometry::EllipseArc { center, .. } => Some(center),
                _ => None,
            })
            .collect();
        let mut model = Self {
            centres,
            curves,
            points,
            states: BTreeMap::new(),
            dof: 0,
            responsible: BTreeSet::new(),
            inconsistent: BTreeSet::new(),
            notes,
            origin,
            sketch,
        };
        model.diagnose(tol);
        model
    }

    fn diagnose(&mut self, tol: &Tol) {
        let report = match self.sketch.diagnose(tol, &SolverOptions::default()) {
            Ok(report) => report,
            Err(e) => {
                log::warn!("sketch diagnosis: {e}");
                return;
            }
        };
        self.dof = report.degrees_of_freedom;
        for (&id, status) in &report.entities {
            let state = match status {
                EntityStatus::Under { .. } => State::Under,
                EntityStatus::Fixed | EntityStatus::Reference => State::Fixed,
            };
            self.states.insert(id, state);
        }
        // Over-constrained first, so that inconsistency wins.
        let redundant = self.clashing(&report.redundant, tol);
        self.inconsistent = report.conflicting.iter().copied().collect();
        self.responsible = redundant
            .iter()
            .chain(&report.conflicting)
            .copied()
            .collect();
        for (ids, state) in [
            (&redundant, State::Over),
            (&report.conflicting, State::Conflict),
        ] {
            for &c in ids {
                let Ok(constraint) = self.sketch.constraint(c) else {
                    continue;
                };
                for id in constraint.kind.entities() {
                    self.states.insert(id, state);
                    if let Ok(entity) = self.sketch.entity(id) {
                        for p in entity.geometry.points() {
                            self.states.insert(p, state);
                        }
                    }
                }
            }
        }
        // A curve built only on such points is in the same state.
        for (id, entity) in self.sketch.entities() {
            let points = entity.geometry.points();
            let worst = [State::Conflict, State::Over].into_iter().find(|&w| {
                !points.is_empty() && points.iter().all(|p| self.states.get(p) == Some(&w))
            });
            if let Some(worst) = worst {
                self.states.insert(id, worst);
            }
        }
    }

    /// The redundant constraints and every one without which there would be
    /// less redundancy.
    fn clashing(&self, redundant: &[ConstraintId], tol: &Tol) -> Vec<ConstraintId> {
        let mut out = redundant.to_vec();
        if redundant.is_empty() || self.sketch.constraints().count() > SEARCHED {
            return out;
        }
        for (id, c) in self.sketch.constraints() {
            if !c.driving || redundant.contains(&id) {
                continue;
            }
            let mut without = self.sketch.clone();
            if without.remove_constraint(id).is_err() {
                continue;
            }
            let less = without
                .diagnose(tol, &SolverOptions::default())
                .is_ok_and(|r| {
                    r.redundant.len() < redundant.len() && r.degrees_of_freedom == self.dof
                });
            if less {
                out.push(id);
            }
        }
        out
    }

    pub fn state(&self, id: EntityId) -> State {
        self.states.get(&id).copied().unwrap_or_default()
    }

    pub fn point(&self, id: EntityId) -> Option<DVec2> {
        self.sketch.point(id).ok()
    }

    pub fn curve(&self, id: EntityId) -> Option<&Curve> {
        self.curves.iter().find(|c| c.id == id)
    }

    /// The ends of a line.
    pub fn line(&self, id: EntityId) -> Option<(DVec2, DVec2)> {
        match self.sketch.entity(id).ok()?.geometry {
            Geometry::Line { start, end } => Some((self.point(start)?, self.point(end)?)),
            _ => None,
        }
    }

    /// Centre and radius of a circle or arc.
    pub fn round(&self, id: EntityId) -> Option<(DVec2, f64)> {
        match self.sketch.entity(id).ok()?.geometry {
            Geometry::Circle { center, radius } => Some((self.point(center)?, radius)),
            Geometry::Arc { center, start, .. } => {
                let c = self.point(center)?;
                Some((c, c.distance(self.point(start)?)))
            }
            _ => None,
        }
    }
}
