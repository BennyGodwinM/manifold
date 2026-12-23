//! Row-incremental sparse QR by Givens rotations (George and Heath), used to
//! find the rank of a sparse matrix and which of its rows are dependent on
//! earlier ones.

/// Sparse row: `(column, value)` with strictly increasing columns.
pub type SparseRow = Vec<(usize, f64)>;

/// Triangular factor `R` of the independent rows accepted so far.
#[derive(Debug, Clone)]
pub struct GivensQr {
    /// `r[c]` is the row of `R` whose leading column is `c`.
    r: Vec<Option<SparseRow>>,
    drop_tol: f64,
    smallest_pivot: f64,
    largest_rejected: f64,
}

/// `a * x + b * y` over two sparse rows, skipping column `skip`.
fn combine(a: f64, x: &[(usize, f64)], b: f64, y: &[(usize, f64)], skip: usize) -> SparseRow {
    let mut out = Vec::with_capacity(x.len() + y.len());
    let (mut i, mut j) = (0, 0);
    while i < x.len() || j < y.len() {
        let cx = x.get(i).map_or(usize::MAX, |e| e.0);
        let cy = y.get(j).map_or(usize::MAX, |e| e.0);
        let c = cx.min(cy);
        let mut v = 0.0;
        if cx == c {
            v += a * x[i].1;
            i += 1;
        }
        if cy == c {
            v += b * y[j].1;
            j += 1;
        }
        if c != skip && v != 0.0 {
            out.push((c, v));
        }
    }
    out
}

impl GivensQr {
    /// Empty factorisation of a matrix with `columns` columns. A remainder
    /// entry no larger than `drop_tol` counts as zero, so callers usually
    /// scale rows to unit length first.
    pub fn new(columns: usize, drop_tol: f64) -> Self {
        Self {
            r: vec![None; columns],
            drop_tol,
            smallest_pivot: f64::INFINITY,
            largest_rejected: 0.0,
        }
    }

    /// Number of independent rows accepted.
    pub fn rank(&self) -> usize {
        self.r.iter().filter(|r| r.is_some()).count()
    }

    /// Smallest leading value with which a row was accepted (infinite if none).
    pub fn smallest_pivot(&self) -> f64 {
        self.smallest_pivot
    }

    /// Largest remainder entry of any rejected row that was taken for zero.
    pub fn largest_rejected(&self) -> f64 {
        self.largest_rejected
    }

    /// Adds a row. Returns `false`, leaving `R` unchanged, when the row lies
    /// in the span of the accepted ones. Columns out of range are ignored.
    pub fn add_row(&mut self, row: &[(usize, f64)]) -> bool {
        let mut row: SparseRow = row.iter().copied().filter(|e| e.0 < self.r.len()).collect();
        let mut changed: Vec<(usize, SparseRow)> = Vec::new();
        let mut dropped = 0.0f64;
        let mut head = 0;
        while head < row.len() {
            let (c, v) = row[head];
            if v.abs() <= self.drop_tol {
                dropped = dropped.max(v.abs());
                head += 1;
                continue;
            }
            let Some(pivot) = &self.r[c] else {
                self.smallest_pivot = self.smallest_pivot.min(v.abs());
                changed.push((c, row.split_off(head)));
                for (c, new) in changed {
                    self.r[c] = Some(new);
                }
                return true;
            };
            let d = pivot[0].1;
            let h = d.hypot(v);
            let (cos, sin) = (d / h, v / h);
            let rest = &row[head..];
            let updated = combine(cos, pivot, sin, rest, usize::MAX);
            let remainder = combine(-sin, pivot, cos, rest, c);
            changed.push((c, updated));
            row = remainder;
            head = 0;
        }
        self.largest_rejected = self.largest_rejected.max(dropped);
        false
    }

    /// Solves `Rᵀ R z = b` on the pivot columns, with `z = 0` elsewhere. `b`
    /// must lie in the row space.
    pub fn solve_seminormal(&self, b: &[f64]) -> Vec<f64> {
        let n = self.r.len();
        let mut y = vec![0.0; n];
        let mut rhs = b.to_vec();
        rhs.resize(n, 0.0);
        for c in 0..n {
            if let Some(row) = &self.r[c] {
                y[c] = rhs[c] / row[0].1;
                for &(k, v) in &row[1..] {
                    rhs[k] -= v * y[c];
                }
            }
        }
        let mut z = vec![0.0; n];
        for c in (0..n).rev() {
            if let Some(row) = &self.r[c] {
                let s: f64 = row[1..].iter().map(|&(k, v)| v * z[k]).sum();
                z[c] = (y[c] - s) / row[0].1;
            }
        }
        z
    }

    /// Basis of the null space, given row by row: entry `v` is row `v` of the
    /// `columns x (columns - rank)` matrix whose columns span the null space.
    /// The rank of any subset of these rows is the number of degrees of
    /// freedom of those variables.
    pub fn null_space_rows(&self) -> Vec<SparseRow> {
        let n = self.r.len();
        let mut free = vec![0; n];
        let mut count = 0;
        for c in 0..n {
            if self.r[c].is_none() {
                free[c] = count;
                count += 1;
            }
        }
        let mut out: Vec<SparseRow> = vec![Vec::new(); n];
        let mut work = vec![0.0; count];
        let mut used: Vec<usize> = Vec::new();
        let mut mark = vec![false; count];
        for c in (0..n).rev() {
            let Some(row) = &self.r[c] else {
                out[c] = vec![(free[c], 1.0)];
                continue;
            };
            for &(k, v) in &row[1..] {
                for &(f, w) in &out[k] {
                    if !mark[f] {
                        mark[f] = true;
                        used.push(f);
                    }
                    work[f] += v * w;
                }
            }
            used.sort_unstable();
            let d = row[0].1;
            out[c] = used.iter().map(|&f| (f, -work[f] / d)).collect();
            for &f in &used {
                work[f] = 0.0;
                mark[f] = false;
            }
            used.clear();
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn finds_the_dependent_row() {
        let mut q = GivensQr::new(3, 1e-9);
        assert!(q.add_row(&[(0, 1.0), (1, 1.0)]));
        assert!(q.add_row(&[(1, 1.0), (2, 1.0)]));
        assert!(!q.add_row(&[(0, 1.0), (2, -1.0)]));
        assert!(!q.add_row(&[]));
        assert_eq!(q.rank(), 2);
        let null = q.null_space_rows();
        assert!((null[0][0].1 - null[2][0].1).abs() < 1e-12);
        assert!((null[0][0].1 + null[1][0].1).abs() < 1e-12);
    }

    proptest! {
        #[test]
        fn null_space_is_annihilated(
            rows in proptest::collection::vec(
                proptest::collection::btree_map(0usize..8, -3i32..4, 1..4), 1..12),
        ) {
            let rows: Vec<SparseRow> = rows
                .into_iter()
                .map(|r| r.into_iter().filter(|e| e.1 != 0).map(|(c, v)| (c, f64::from(v))).collect())
                .collect();
            let mut q = GivensQr::new(8, 1e-9);
            for r in &rows { q.add_row(r); }
            let null = q.null_space_rows();
            for r in &rows {
                let mut s = [0.0; 8];
                for &(c, v) in r {
                    for &(f, w) in &null[c] { s[f] += v * w; }
                }
                prop_assert!(s.iter().all(|v| v.abs() < 1e-6), "{s:?}");
            }
        }
    }
}
