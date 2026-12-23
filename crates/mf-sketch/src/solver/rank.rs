//! Rank of a cluster's Jacobian and what its dependent equations mean.
//!
//! The sparse incremental factorisation is fast but takes no pivots, so near a
//! decision it is checked against a dense singular value decomposition. A
//! dependency found at the current position is then tested for being real: it
//! may only hold because the geometry is in a special position.

use mf_math::linalg::givens::{GivensQr, SparseRow};
use mf_math::linalg::svd::row_dependencies;

use super::SolverOptions;
use super::lm::Stepper;

/// One dependent equation and, if known, the relation it belongs to.
pub(crate) struct Dependent {
    pub eq: usize,
    pub row: SparseRow,
    /// Equations of the relation, when the dense reference produced it.
    pub relation: Option<Vec<usize>>,
}

/// Rows of a cluster split by rank.
pub(crate) struct Split {
    pub qr: GivensQr,
    pub independent: Vec<(usize, SparseRow)>,
    pub dependent: Vec<Dependent>,
    /// `false` when a doubtful decision was too large to check.
    pub confirmed: bool,
}

/// Splits unit rows (in dependency order, `columns` wide) into independent and
/// dependent ones.
pub(crate) fn split(rows: Vec<(usize, SparseRow)>, columns: usize, o: &SolverOptions) -> Split {
    let mut s = Split {
        qr: GivensQr::new(columns, o.rank_tolerance),
        independent: Vec::new(),
        dependent: Vec::new(),
        confirmed: true,
    };
    for (eq, row) in rows {
        if !row.is_empty() && s.qr.add_row(&row) {
            s.independent.push((eq, row));
        } else {
            s.dependent.push(Dependent {
                eq,
                row,
                relation: None,
            });
        }
    }
    let doubtful = s.qr.smallest_pivot() < o.rank_tolerance * o.rank_margin
        || s.qr.largest_rejected() > o.rank_tolerance / o.rank_margin;
    if doubtful {
        confirm(&mut s, columns, o);
    }
    s
}

/// Replaces the split by the dense reference's where the two disagree.
fn confirm(s: &mut Split, columns: usize, o: &SolverOptions) {
    let mut all: Vec<(usize, SparseRow)> = s.independent.clone();
    all.extend(s.dependent.iter().map(|d| (d.eq, d.row.clone())));
    all.sort_by_key(|r| r.0);
    let m = all.len();
    if m > o.reference_limit || columns > 4 * o.reference_limit {
        s.confirmed = false;
        return;
    }
    let mut dense = vec![0.0; m * columns];
    for (k, (_, row)) in all.iter().enumerate() {
        for &(c, v) in row {
            dense[k * columns + c] = v;
        }
    }
    let Ok(found) = row_dependencies(&dense, m, columns, o.rank_tolerance, o.dependency_tolerance)
    else {
        s.confirmed = false;
        return;
    };
    let chosen: Vec<usize> = found.dependent.iter().map(|d| all[d.0].0).collect();
    let mut current: Vec<usize> = s.dependent.iter().map(|d| d.eq).collect();
    current.sort_unstable();
    if chosen == current {
        return;
    }
    // Rank is settled, so the rebuilt factor takes every independent row.
    s.qr = GivensQr::new(columns, 0.0);
    s.independent.clear();
    s.dependent.clear();
    let mut relations = found.dependent.into_iter().peekable();
    for (k, (eq, row)) in all.iter().enumerate() {
        if let Some((_, relation)) = relations.next_if(|d| d.0 == k) {
            s.dependent.push(Dependent {
                eq: *eq,
                row: row.clone(),
                relation: Some(relation.iter().map(|&(i, _)| all[i].0).collect()),
            });
        } else {
            s.qr.add_row(row);
            s.independent.push((*eq, row.clone()));
        }
    }
}

impl Split {
    /// Equations that combine into the dependent one.
    pub fn relation(&self, d: &Dependent, o: &SolverOptions) -> Vec<usize> {
        if let Some(r) = &d.relation {
            return r.clone();
        }
        let mut dense = vec![0.0; self.qr_width()];
        for &(c, v) in &d.row {
            dense[c] = v;
        }
        let z = self.qr.solve_seminormal(&dense);
        let mut group = vec![d.eq];
        group.extend(self.independent.iter().filter_map(|(j, other)| {
            let c: f64 = other.iter().map(|&(col, v)| v * z[col]).sum();
            (c.abs() > o.dependency_tolerance).then_some(*j)
        }));
        group
    }

    fn qr_width(&self) -> usize {
        self.independent
            .iter()
            .map(|r| &r.1)
            .chain(self.dependent.iter().map(|d| &d.row))
            .filter_map(|r| r.last())
            .map(|e| e.0 + 1)
            .max()
            .unwrap_or(0)
    }

    /// A nearby position satisfying the independent equations: a short step
    /// along a generic one of their free directions, then corrected. A real
    /// dependency still holds there; one owed to a special position does not.
    /// `None` when no such position was reached.
    pub fn probe(
        &self,
        stepper: &mut Stepper<'_>,
        column: &[usize],
        x: &[f64],
        o: &SolverOptions,
    ) -> Option<Vec<f64>> {
        let n = column.len();
        // Fixed pseudo-random direction, the same on every run.
        let v: Vec<f64> = (0..n).map(|k| (1.0 + k as f64 * 2.399_963).sin()).collect();
        let mut normal = vec![0.0; n];
        for (_, row) in &self.independent {
            let along: f64 = row.iter().map(|&(c, a)| a * v[c]).sum();
            for &(c, a) in row {
                normal[c] += a * along;
            }
        }
        let z = self.qr.solve_seminormal(&normal);
        let sys = stepper.sys;
        let vars = &sys.clusters[stepper.cluster].vars;
        let dx: Vec<f64> = (0..n)
            .map(|i| (v[column[i]] - z[column[i]]) / sys.params.metric[vars[i]].sqrt())
            .collect();
        let largest = dx.iter().fold(0.0f64, |m, d| m.max(d.abs()));
        if !(largest > 0.0 && largest.is_finite()) {
            return None;
        }
        let scale = o.probe_step * super::extent(x, vars) / largest;
        let dx: Vec<f64> = dx.iter().map(|d| d * scale).collect();
        let mut near = stepper.apply(x, &dx);
        stepper.eqs = self.independent.iter().map(|r| r.0).collect();
        stepper.solve(&mut near, o);
        (sys.worst(&stepper.eqs, &near) <= 1.0).then_some(near)
    }
}
