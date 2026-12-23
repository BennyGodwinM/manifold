//! Dragging: pull one point toward a target while the constraints hold.

use mf_math::{DVec2, Tol};

use super::lm::Stepper;
use super::{SolveReport, SolverOptions, Status, build, extent, holds, report, run, singular};
use crate::entity::EntityId;
use crate::error::SketchError;
use crate::sketch::{Sketch, finite_point};

impl Sketch {
    /// Moves `point` as close to `target` as the constraints allow, moving
    /// other geometry as little as possible. A sketch that does not satisfy its
    /// constraints is solved first; if that fails it is left unchanged and the
    /// report says why.
    pub fn drag(
        &mut self,
        point: EntityId,
        target: DVec2,
        tol: &Tol,
        o: &SolverOptions,
    ) -> Result<SolveReport, SketchError> {
        finite_point(target)?;
        self.point(point)?;
        let sys = build::build(self, tol)?;
        let (mut x, mut iterations) = run(&sys, o)?;
        let at = sys.params.at(point)?;
        let satisfied = holds(self, &sys, &x, tol);
        if !satisfied || sys.params.locked[at] {
            if satisfied {
                self.store(&sys, &x);
            }
            return report(self, &sys, &x, iterations, tol, o);
        }
        let cluster = sys
            .clusters
            .iter()
            .position(|c| c.vars.binary_search(&at).is_ok());
        let Some(k) = cluster else {
            (x[at], x[at + 1]) = (target.x, target.y);
            self.store(&sys, &x);
            return report(self, &sys, &x, iterations, tol, o);
        };
        let mut stepper = Stepper::new(&sys, k).map_err(singular)?;
        let (px, py) = (sys.local[at], sys.local[at + 1]);
        // Scaled by the cluster size: moving a large body to follow the point
        // must not be outweighed by the movement of all its parts.
        let pull = o.drag_damping * o.drag_pull * sys.clusters[k].vars.len() as f64;
        let diag = |i: usize| {
            if i == px || i == py {
                o.drag_damping + pull
            } else {
                o.drag_damping
            }
        };
        let reach = o.drag_step * extent(&x, &sys.clusters[k].vars);
        let miss = |x: &[f64]| DVec2::new(x[at], x[at + 1]).distance(target);
        let mut scale = 1.0;
        for _ in 0..o.drag_iterations {
            let distance = miss(&x);
            if distance <= tol.linear * o.polish {
                break;
            }
            let d = (target - DVec2::new(x[at], x[at + 1])).clamp_length_max(reach) * scale;
            let mut trial = match stepper.step(&x, &diag, &[(px, pull * d.x), (py, pull * d.y)]) {
                Ok(dx) => stepper.apply(&x, &dx),
                Err(_) => break,
            };
            iterations += 1 + stepper.solve(&mut trial, o);
            let gain = distance - miss(&trial);
            if gain > 0.0 && sys.worst(&sys.clusters[k].eqs, &trial) <= 1.0 {
                x = trial;
                scale = (scale * 2.0).min(1.0);
                if gain <= tol.linear * o.polish {
                    break;
                }
            } else {
                scale *= 0.25;
                if scale < o.polish {
                    break;
                }
            }
        }
        let out = report(self, &sys, &x, iterations, tol, o)?;
        if out.status == Status::Solved {
            self.store(&sys, &x);
        }
        Ok(out)
    }
}
