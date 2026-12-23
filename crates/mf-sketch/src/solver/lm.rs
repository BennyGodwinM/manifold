//! Levenberg-Marquardt on one cluster. The damped step lies in the range of the
//! transposed Jacobian, so geometry that no residual pulls on stays put.

use mf_math::linalg::LinAlgError;
use mf_math::linalg::givens::SparseRow;
use mf_math::linalg::sparse::SparseCholesky;

use super::SolverOptions;
use super::system::System;

pub(crate) struct Stepper<'a> {
    pub sys: &'a System,
    pub cluster: usize,
    /// Equations iterated on: the cluster's, unless narrowed.
    pub eqs: Vec<usize>,
    pub chol: SparseCholesky,
}

impl<'a> Stepper<'a> {
    pub fn new(sys: &'a System, cluster: usize) -> Result<Self, LinAlgError> {
        let c = &sys.clusters[cluster];
        let cliques: Vec<Vec<usize>> = c
            .eqs
            .iter()
            .map(|&i| {
                sys.eqs[i]
                    .vars
                    .iter()
                    .filter(|&&v| !sys.params.locked[v])
                    .map(|&v| sys.local[v])
                    .collect()
            })
            .collect();
        Ok(Stepper {
            sys,
            cluster,
            eqs: c.eqs.clone(),
            chol: SparseCholesky::analyze(c.vars.len(), &cliques)?,
        })
    }

    fn rows(&self, x: &[f64]) -> Vec<(f64, SparseRow)> {
        self.eqs.iter().map(|&i| self.sys.row(i, x)).collect()
    }

    fn cost(&self, x: &[f64]) -> f64 {
        self.eqs
            .iter()
            .map(|&i| self.sys.residual(i, x).powi(2))
            .sum()
    }

    /// Solves `(JᵀJ + diag) dx = pull - Jᵀr`.
    pub fn step(
        &mut self,
        x: &[f64],
        diag: &dyn Fn(usize) -> f64,
        pull: &[(usize, f64)],
    ) -> Result<Vec<f64>, LinAlgError> {
        let n = self.sys.clusters[self.cluster].vars.len();
        let rows = self.rows(x);
        let mut rhs = vec![0.0; n];
        for &(i, v) in pull {
            rhs[i] += v;
        }
        self.chol.clear();
        for (r, grad) in &rows {
            for (k, &(i, a)) in grad.iter().enumerate() {
                rhs[i] -= a * r;
                for &(j, b) in &grad[k..] {
                    self.chol.add(i, j, a * b)?;
                }
            }
        }
        for i in 0..n {
            let v = self.sys.clusters[self.cluster].vars[i];
            self.chol.add(i, i, diag(i) * self.sys.params.metric[v])?;
        }
        self.chol.factor()?;
        self.chol.solve(&rhs)
    }

    pub fn apply(&self, x: &[f64], dx: &[f64]) -> Vec<f64> {
        let mut out = x.to_vec();
        for (&v, d) in self.sys.clusters[self.cluster].vars.iter().zip(dx) {
            out[v] += d;
        }
        out
    }

    /// Squared residual the linearisation at `x` expects after the step `dx`.
    fn predicted(&self, x: &[f64], dx: &[f64]) -> f64 {
        self.rows(x)
            .iter()
            .map(|(r, grad)| (r + grad.iter().map(|&(i, a)| a * dx[i]).sum::<f64>()).powi(2))
            .sum()
    }

    /// Improves `x` until the residuals are well inside their thresholds or
    /// stop improving. Returns the number of steps taken. The damping follows
    /// the ratio of actual to predicted gain (Nielsen).
    pub fn solve(&mut self, x: &mut Vec<f64>, o: &SolverOptions) -> usize {
        let eqs = &self.eqs.clone();
        let mut cost = self.cost(x);
        let mut lambda = o.initial_damping;
        let mut grow = 2.0;
        let mut slow = 0;
        let mut steps = 0;
        while steps < o.max_iterations {
            let worst = self.sys.worst(eqs, x);
            if worst <= o.polish {
                break;
            }
            steps += 1;
            let next = self.step(x, &|_| lambda, &[]).ok().map(|dx| {
                let t = self.apply(x, &dx);
                (self.cost(&t), dx, t)
            });
            let Some((new_cost, dx, trial)) = next.filter(|n| n.0 < cost) else {
                // Rounding floor when already satisfied.
                if worst <= 1.0 {
                    break;
                }
                lambda = lambda.max(o.min_damping) * grow;
                grow *= 2.0;
                if lambda > o.max_damping {
                    break;
                }
                continue;
            };
            let gain = (cost - new_cost) / (cost - self.predicted(x, &dx));
            let shrink = if gain.is_finite() {
                (1.0 - (2.0 * gain - 1.0).powi(3)).clamp(0.1, 10.0)
            } else {
                1.0
            };
            lambda = (lambda * shrink).max(o.min_damping);
            grow = 2.0;
            slow = if new_cost > cost * (1.0 - o.stall) {
                slow + 1
            } else {
                0
            };
            *x = trial;
            cost = new_cost;
            if slow >= o.stall_limit {
                break;
            }
        }
        self.refine(x, o);
        steps
    }

    /// Convergence is quadratic near the solution, so a step or two from
    /// "within tolerance" reaches rounding level: dimensions then hold to
    /// about 1e-13 instead of a fraction of the tolerance.
    fn refine(&mut self, x: &mut Vec<f64>, o: &SolverOptions) {
        let eqs = &self.eqs.clone();
        if self.sys.worst(eqs, x) > o.polish {
            return;
        }
        let mut cost = self.cost(x);
        for _ in 0..o.refine_steps {
            if cost == 0.0 {
                break;
            }
            let Ok(dx) = self.step(x, &|_| o.min_damping, &[]) else {
                break;
            };
            let trial = self.apply(x, &dx);
            let new_cost = self.cost(&trial);
            if new_cost >= cost {
                break;
            }
            *x = trial;
            cost = new_cost;
        }
    }
}
