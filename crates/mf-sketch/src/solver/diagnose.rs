//! Degrees of freedom, redundancy and conflicts from the rank of the Jacobian.

use std::collections::{BTreeMap, BTreeSet};

use mf_math::linalg::LinAlgError;
use mf_math::linalg::givens::{GivensQr, SparseRow};

use super::lm::Stepper;
use super::rank::split;
use super::system::System;
use super::{EntityStatus, SolverOptions};
use crate::constraint::ConstraintId;
use crate::entity::EntityId;
use crate::sketch::Sketch;

#[derive(Default)]
pub(crate) struct Diagnosis {
    pub dof: usize,
    pub redundant: BTreeSet<ConstraintId>,
    pub conflicting: BTreeSet<ConstraintId>,
    pub degenerate: BTreeSet<ConstraintId>,
    pub confirmed: bool,
    pub entities: BTreeMap<EntityId, EntityStatus>,
}

/// Unit row in the elimination numbering.
fn normalise(grad: &SparseRow, column: &[usize], tiny: f64) -> SparseRow {
    let norm = grad.iter().map(|g| g.1 * g.1).sum::<f64>().sqrt();
    if !(norm > tiny && norm.is_finite()) {
        return Vec::new();
    }
    let mut row: SparseRow = grad.iter().map(|&(c, v)| (column[c], v / norm)).collect();
    row.sort_unstable_by_key(|g| g.0);
    row
}

/// Free directions of every parameter of the system.
struct Freedom {
    rows: Vec<SparseRow>,
}

impl Freedom {
    /// Number of independent motions of a set of parameters.
    fn count(&self, vars: &[usize], tol: f64) -> usize {
        let mut columns: Vec<usize> = vars
            .iter()
            .flat_map(|&v| self.rows[v].iter().map(|e| e.0))
            .collect();
        columns.sort_unstable();
        columns.dedup();
        let mut q = GivensQr::new(columns.len(), tol);
        for &v in vars {
            let row: SparseRow = self.rows[v]
                .iter()
                .filter_map(|&(c, w)| columns.binary_search(&c).ok().map(|k| (k, w)))
                .collect();
            q.add_row(&row);
        }
        q.rank()
    }
}

pub(crate) fn diagnose(
    s: &Sketch,
    sys: &System,
    x: &[f64],
    o: &SolverOptions,
) -> Result<Diagnosis, LinAlgError> {
    let mut d = Diagnosis {
        confirmed: true,
        ..Diagnosis::default()
    };
    let n = x.len();
    let mut freedom = Freedom {
        rows: vec![Vec::new(); n],
    };
    let mut free_columns = 0;
    for (k, cluster) in sys.clusters.iter().enumerate() {
        let stepper = Stepper::new(sys, k)?;
        let m = cluster.vars.len();
        let mut column = vec![0; m];
        for (pos, &v) in stepper.chol.order().iter().enumerate() {
            column[v] = pos;
        }
        let satisfied = sys.worst(&cluster.eqs, x) <= 1.0;
        let mut rows = Vec::new();
        for &i in &cluster.eqs {
            if sys.singular(i, x) {
                // No derivative here: it cannot be counted either way.
                d.degenerate.extend(sys.eqs[i].constraint);
            } else {
                rows.push((i, normalise(&sys.row(i, x).1, &column, o.zero_gradient)));
            }
        }
        let parts = split(rows, m, o);
        d.confirmed &= parts.confirmed;
        let rank = parts.qr.rank();
        d.dof += m - rank;
        let mut stepper = stepper;
        let near = if satisfied && !parts.dependent.is_empty() {
            parts.probe(&mut stepper, &column, x, o)
        } else {
            None
        };
        for dep in &parts.dependent {
            let i = dep.eq;
            let group = if satisfied {
                vec![i]
            } else {
                parts.relation(dep, o)
            };
            let consistent = group
                .iter()
                .all(|&j| sys.residual(j, x).abs() <= sys.eqs[j].threshold);
            if !consistent {
                let ids = group.iter().filter_map(|&j| sys.eqs[j].constraint);
                d.conflicting.extend(ids);
            } else if near
                .as_ref()
                .is_some_and(|y| sys.residual(i, y).abs() > sys.eqs[i].threshold)
            {
                d.degenerate.extend(sys.eqs[i].constraint);
            } else {
                d.redundant.extend(sys.eqs[i].constraint);
            }
        }
        let qr = parts.qr;
        for (pos, null) in qr.null_space_rows().into_iter().enumerate() {
            let v = cluster.vars[stepper.chol.order()[pos]];
            freedom.rows[v] = null
                .into_iter()
                .map(|(c, w)| (c + free_columns, w))
                .collect();
        }
        free_columns += m - rank;
    }
    for v in 0..n {
        if !sys.params.locked[v] && sys.local[v] == usize::MAX {
            freedom.rows[v] = vec![(free_columns, 1.0)];
            free_columns += 1;
            d.dof += 1;
        }
    }
    for &i in &sys.loose {
        if let Some(id) = sys.eqs[i].constraint {
            if sys.residual(i, x).abs() <= sys.eqs[i].threshold {
                d.redundant.insert(id);
            } else {
                d.conflicting.insert(id);
            }
        }
    }
    d.degenerate.retain(|id| !d.conflicting.contains(id));
    d.redundant
        .retain(|id| !d.conflicting.contains(id) && !d.degenerate.contains(id));
    for (id, e) in s.entities() {
        let mut vars = Vec::new();
        let mut own = e.geometry.points();
        own.push(id);
        for q in own {
            if let Some(&at) = sys.params.offset.get(&q) {
                let size = match s.entity(q).map(|e| &e.geometry) {
                    Ok(crate::entity::Geometry::Point { .. }) => 2,
                    Ok(crate::entity::Geometry::Circle { .. }) => 1,
                    _ => 3,
                };
                vars.extend(at..at + size);
            }
        }
        vars.sort_unstable();
        vars.dedup();
        let status = if e.reference {
            EntityStatus::Reference
        } else {
            match freedom.count(&vars, o.rank_tolerance) {
                0 => EntityStatus::Fixed,
                free => EntityStatus::Under { free },
            }
        };
        d.entities.insert(id, status);
    }
    Ok(d)
}
