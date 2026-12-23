//! The equation system and its split into independent clusters.

use mf_math::linalg::givens::SparseRow;

use super::build::Params;
use super::forms::{Ctx, Form};
use crate::constraint::ConstraintId;

#[derive(Debug, Clone)]
pub(crate) struct Equation {
    pub form: Form,
    /// `None` for conditions owned by an entity.
    pub constraint: Option<ConstraintId>,
    pub weight: f64,
    /// Largest weighted residual that counts as satisfied.
    pub threshold: f64,
    /// Parameters read.
    pub vars: Vec<usize>,
}

/// Parameters and equations that are connected to each other.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cluster {
    /// Free parameters, ascending.
    pub vars: Vec<usize>,
    /// Equations in dependency order.
    pub eqs: Vec<usize>,
}

pub(crate) struct System {
    pub params: Params,
    pub eqs: Vec<Equation>,
    pub clusters: Vec<Cluster>,
    /// Equations without any free parameter.
    pub loose: Vec<usize>,
    /// Vectors no longer than this have no direction.
    pub zero_length: f64,
    /// Position of each free parameter within its cluster.
    pub local: Vec<usize>,
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

impl System {
    pub fn new(params: Params, eqs: Vec<Equation>, zero_length: f64) -> Self {
        let n = params.x.len();
        let mut parent: Vec<usize> = (0..n).collect();
        for e in &eqs {
            let mut free = e.vars.iter().copied().filter(|&v| !params.locked[v]);
            if let Some(first) = free.next() {
                for v in free {
                    let (a, b) = (root(&mut parent, first), root(&mut parent, v));
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
        let mut used = vec![false; n];
        let mut loose = Vec::new();
        let mut owner: Vec<Option<usize>> = vec![None; n];
        let mut clusters: Vec<Cluster> = Vec::new();
        for (i, e) in eqs.iter().enumerate() {
            let Some(first) = e.vars.iter().copied().find(|&v| !params.locked[v]) else {
                loose.push(i);
                continue;
            };
            for &v in &e.vars {
                used[v] = !params.locked[v];
            }
            let r = root(&mut parent, first);
            let c = *owner[r].get_or_insert_with(|| {
                clusters.push(Cluster::default());
                clusters.len() - 1
            });
            clusters[c].eqs.push(i);
        }
        let mut local = vec![usize::MAX; n];
        for v in (0..n).filter(|&v| used[v]) {
            let r = root(&mut parent, v);
            if let Some(c) = owner[r] {
                local[v] = clusters[c].vars.len();
                clusters[c].vars.push(v);
            }
        }
        System {
            params,
            eqs,
            clusters,
            loose,
            zero_length,
            local,
        }
    }

    /// Weighted residual and gradient of one equation, the gradient in the
    /// cluster's numbering with columns ascending.
    pub fn row(&self, i: usize, x: &[f64]) -> (f64, SparseRow) {
        let e = &self.eqs[i];
        let mut ctx = Ctx::new(x);
        let d = e.form.eval(&mut ctx);
        let mut grad: SparseRow = ctx.vars[..ctx.used]
            .iter()
            .enumerate()
            .filter(|&(_, &v)| !self.params.locked[v] && self.local[v] != usize::MAX)
            .map(|(slot, &v)| (self.local[v], e.weight * d.g[slot]))
            .collect();
        grad.sort_unstable_by_key(|g| g.0);
        (e.weight * d.v, grad)
    }

    pub fn residual(&self, i: usize, x: &[f64]) -> f64 {
        let e = &self.eqs[i];
        e.weight * e.form.eval(&mut Ctx::new(x)).v
    }

    /// Whether an equation has no derivative at `x` because a length or
    /// direction it reads has collapsed.
    pub fn singular(&self, i: usize, x: &[f64]) -> bool {
        let mut ctx = Ctx::at(x, self.zero_length);
        self.eqs[i].form.eval(&mut ctx);
        ctx.singular
    }

    /// Largest residual of the equations in units of their thresholds.
    pub fn worst(&self, eqs: &[usize], x: &[f64]) -> f64 {
        eqs.iter().fold(0.0, |m: f64, &i| {
            let r = self.residual(i, x).abs() / self.eqs[i].threshold;
            if r.is_nan() { f64::INFINITY } else { m.max(r) }
        })
    }
}
