//! Solving, dragging and diagnosing sketches.

mod build;
mod diagnose;
mod drag;
mod dual;
mod forms;
mod lm;
mod rank;
mod special;
mod system;
mod tangent;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rank;

use std::collections::{BTreeMap, BTreeSet};

use mf_math::Tol;

use crate::constraint::ConstraintId;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::Sketch;
use system::System;

/// Limits of the solver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolverOptions {
    /// Most Levenberg-Marquardt steps per cluster.
    pub max_iterations: usize,
    /// Damping of the first step.
    pub initial_damping: f64,
    /// Smallest damping; also keeps free directions regular.
    pub min_damping: f64,
    /// Damping beyond which a cluster is given up.
    pub max_damping: f64,
    /// Iterate until residuals are this fraction of their tolerance (or stop
    /// improving).
    pub polish: f64,
    /// Most extra steps taken after a cluster is within `polish`, to bring the
    /// residuals from "within tolerance" down to rounding level. A step is
    /// kept only if it lowers the residual.
    pub refine_steps: usize,
    /// A step lowering the squared residual by less than this fraction is slow.
    pub stall: f64,
    /// Consecutive slow steps after which a cluster is given up.
    pub stall_limit: usize,
    /// Remainder of a unit Jacobian row treated as zero in the rank test.
    pub rank_tolerance: f64,
    /// Gradient norm treated as no gradient at all.
    pub zero_gradient: f64,
    /// Smallest coefficient that puts an equation into a dependency set.
    pub dependency_tolerance: f64,
    /// A rank decision within this factor of `rank_tolerance` is checked
    /// against the dense reference.
    pub rank_margin: f64,
    /// Most equations in a cluster that the dense reference is run on.
    pub reference_limit: usize,
    /// Length of the step that tests whether a dependency is real, as a
    /// fraction of the cluster's size.
    pub probe_step: f64,
    /// Most predictor-corrector rounds of one drag.
    pub drag_iterations: usize,
    /// How much heavier reaching the target weighs than other movement.
    pub drag_pull: f64,
    /// Cost of movement while dragging.
    pub drag_damping: f64,
    /// Longest pull of one round, as a fraction of the cluster's size.
    pub drag_step: f64,
}

/// The numerics of the Levenberg-Marquardt iteration and its rank test, set from
/// the measured behaviour of the solver on the test sketches. They concern the
/// algorithm and not the model, whose accuracy is the document tolerance passed
/// to `solve`, so no user or document could want other values; a caller of the
/// library may still change them.
const DEFAULTS: SolverOptions = SolverOptions {
    max_iterations: 100,
    initial_damping: 1e-8,
    min_damping: 1e-10,
    max_damping: 1e12,
    polish: 1e-3,
    refine_steps: 2,
    stall: 1e-4,
    stall_limit: 8,
    rank_tolerance: 1e-7,
    zero_gradient: 1e-12,
    dependency_tolerance: 1e-6,
    rank_margin: 1e3,
    reference_limit: 400,
    probe_step: 1e-2,
    drag_iterations: 40,
    drag_pull: 1e3,
    drag_damping: 1e-8,
    drag_step: 0.25,
};

impl Default for SolverOptions {
    fn default() -> Self {
        DEFAULTS
    }
}

/// Outcome of a solve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Every constraint holds within tolerance.
    Solved,
    /// No satisfying shape was found and no dependency explains why.
    NotConverged,
    /// Constraints contradict each other.
    Conflicting,
}

/// How free an entity is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityStatus {
    /// Fixed reference geometry.
    Reference,
    /// Fully determined by the constraints.
    Fixed,
    /// Can still move.
    Under {
        /// Independent motions of the entity, its points included.
        free: usize,
    },
}

/// Result of [`Sketch::solve`], [`Sketch::drag`] and [`Sketch::diagnose`].
#[derive(Debug, Clone, PartialEq)]
pub struct SolveReport {
    /// Outcome. Only `Solved` changes the sketch.
    pub status: Status,
    /// Solver steps over all clusters.
    pub iterations: usize,
    /// Euclidean norm of the weighted residuals, millimetres.
    pub residual: f64,
    /// Degrees of freedom left in the whole sketch.
    pub degrees_of_freedom: usize,
    /// Constraints that repeat what others already demand, ascending.
    pub redundant: Vec<ConstraintId>,
    /// Constraints that contradict each other, ascending.
    pub conflicting: Vec<ConstraintId>,
    /// Constraints that cannot act at this position: a length or direction they
    /// read has collapsed, or they repeat others only because of a special
    /// arrangement (collinear points, for instance). They are not counted as
    /// removing freedom here, but are not superfluous. Ascending.
    pub degenerate: Vec<ConstraintId>,
    /// `false` if a doubtful rank decision was too large to check, so that the
    /// count may be wrong.
    pub rank_confirmed: bool,
    /// State of every entity.
    pub entities: BTreeMap<EntityId, EntityStatus>,
}

fn singular(_: mf_math::LinAlgError) -> SketchError {
    SketchError::Invalid("sketch.linear_system")
}

/// Larger side of the box around a cluster's parameters.
pub(super) fn extent(x: &[f64], vars: &[usize]) -> f64 {
    let (lo, hi) = vars
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
            (lo.min(x[v]), hi.max(x[v]))
        });
    (hi - lo).max(1.0)
}

/// Whether radii that the solver moved are still positive.
fn radii_sound(s: &Sketch, sys: &System, x: &[f64], tol: &Tol) -> bool {
    s.entities().all(|(id, e)| {
        let count = match e.geometry {
            Geometry::Circle { .. } => 1,
            Geometry::Ellipse { .. } | Geometry::EllipseArc { .. } => 2,
            _ => return true,
        };
        sys.params.offset.get(&id).is_some_and(|&at| {
            (at..at + count).all(|i| x[i] == sys.params.x[i] || x[i] > tol.linear)
        })
    })
}

/// Whether every equation is met and the radii are still positive.
fn holds(s: &Sketch, sys: &System, x: &[f64], tol: &Tol) -> bool {
    let all: Vec<usize> = (0..sys.eqs.len()).collect();
    sys.worst(&all, x) <= 1.0 && radii_sound(s, sys, x, tol)
}

fn report(
    s: &Sketch,
    sys: &System,
    x: &[f64],
    iterations: usize,
    tol: &Tol,
    o: &SolverOptions,
) -> Result<SolveReport, SketchError> {
    let d = diagnose::diagnose(s, sys, x, o).map_err(singular)?;
    let all: Vec<usize> = (0..sys.eqs.len()).collect();
    let status = if holds(s, sys, x, tol) {
        Status::Solved
    } else if d.conflicting.is_empty() {
        Status::NotConverged
    } else {
        Status::Conflicting
    };
    let residual = all
        .iter()
        .map(|&i| sys.residual(i, x).powi(2))
        .sum::<f64>()
        .sqrt();
    Ok(SolveReport {
        status,
        iterations,
        residual,
        degrees_of_freedom: d.dof,
        redundant: d.redundant.into_iter().collect(),
        conflicting: d.conflicting.into_iter().collect(),
        degenerate: d.degenerate.into_iter().collect(),
        rank_confirmed: d.confirmed,
        entities: d.entities,
    })
}

/// Driving constraints whose equations all hold in the sketch as it is.
pub(crate) fn satisfied(s: &Sketch, tol: &Tol) -> Result<BTreeSet<ConstraintId>, SketchError> {
    let sys = build::build(s, tol)?;
    let mut out: BTreeSet<ConstraintId> = s
        .constraints()
        .filter(|(_, c)| c.driving)
        .map(|(i, _)| i)
        .collect();
    for (i, eq) in sys.eqs.iter().enumerate() {
        let r = sys.residual(i, &sys.params.x).abs();
        if let Some(id) = eq.constraint
            && (r.is_nan() || r > eq.threshold)
        {
            out.remove(&id);
        }
    }
    Ok(out)
}

/// Solves every unsatisfied cluster from the current parameters.
fn run(sys: &System, o: &SolverOptions) -> Result<(Vec<f64>, usize), SketchError> {
    let mut x = sys.params.x.clone();
    let mut iterations = 0;
    for (k, cluster) in sys.clusters.iter().enumerate() {
        if sys.worst(&cluster.eqs, &x) <= o.polish {
            continue;
        }
        iterations += lm::Stepper::new(sys, k).map_err(singular)?.solve(&mut x, o);
    }
    Ok((x, iterations))
}

impl Sketch {
    /// Writes solved parameters back.
    fn store(&mut self, sys: &System, x: &[f64]) {
        for (id, &at) in &sys.params.offset {
            let Some(e) = self.entities.get_mut(id) else {
                continue;
            };
            match &mut e.geometry {
                Geometry::Point { at: p } => *p = mf_math::DVec2::new(x[at], x[at + 1]),
                Geometry::Circle { radius, .. } => *radius = x[at],
                Geometry::Ellipse {
                    radius_x,
                    radius_y,
                    angle,
                    ..
                }
                | Geometry::EllipseArc {
                    radius_x,
                    radius_y,
                    angle,
                    ..
                } => {
                    (*radius_x, *radius_y, *angle) = (x[at], x[at + 1], x[at + 2]);
                }
                _ => {}
            }
        }
    }

    /// Moves the geometry, as little as it can, until every driving constraint
    /// holds. Unless the report says `Solved` the sketch is left unchanged.
    pub fn solve(&mut self, tol: &Tol, o: &SolverOptions) -> Result<SolveReport, SketchError> {
        let sys = build::build(self, tol)?;
        let (x, iterations) = run(&sys, o)?;
        let out = report(self, &sys, &x, iterations, tol, o)?;
        if out.status == Status::Solved {
            self.store(&sys, &x);
        }
        Ok(out)
    }

    /// Reports on the sketch as it is, without moving anything.
    pub fn diagnose(&self, tol: &Tol, o: &SolverOptions) -> Result<SolveReport, SketchError> {
        let sys = build::build(self, tol)?;
        report(self, &sys, &sys.params.x, 0, tol, o)
    }
}
