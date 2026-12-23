//! Sparse symmetric positive definite systems: minimum-degree ordering and
//! Cholesky factorisation with a fixed pattern.
//!
//! The pattern is analysed once ([`SparseCholesky::analyze`]); values are then
//! cleared, assembled and factorised as often as needed.

use std::collections::BTreeSet;

use super::LinAlgError;

/// Symbolic pattern and numeric values of a sparse Cholesky factorisation.
///
/// Positions are addressed with the caller's (unpermuted) indices.
#[derive(Debug, Clone)]
pub struct SparseCholesky {
    /// `order[k]` is the original index eliminated `k`-th.
    order: Vec<usize>,
    /// Inverse of `order`.
    rank: Vec<usize>,
    /// Column starts into `rows` / `values`; each column begins with its diagonal.
    start: Vec<usize>,
    /// Row indices (elimination numbering), ascending within a column.
    rows: Vec<usize>,
    values: Vec<f64>,
}

impl SparseCholesky {
    /// Orders the `n x n` symmetric pattern by minimum degree and records the
    /// fill of the factor. Every pair of indices inside one clique is a
    /// non-zero; the diagonal always is. Indices out of range give an error.
    pub fn analyze(n: usize, cliques: &[Vec<usize>]) -> Result<Self, LinAlgError> {
        let mut adj: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
        for clique in cliques {
            for &i in clique {
                if i >= n {
                    return Err(LinAlgError::Dimension);
                }
                for &j in clique {
                    if i != j && j < n {
                        adj[i].insert(j);
                    }
                }
            }
        }
        let mut queue: BTreeSet<(usize, usize)> = (0..n).map(|i| (adj[i].len(), i)).collect();
        let mut order = Vec::with_capacity(n);
        let mut columns: Vec<Vec<usize>> = Vec::with_capacity(n);
        while let Some((_, v)) = queue.pop_first() {
            let near: Vec<usize> = std::mem::take(&mut adj[v]).into_iter().collect();
            for &u in &near {
                queue.remove(&(adj[u].len(), u));
                adj[u].remove(&v);
                for &w in &near {
                    if w != u {
                        adj[u].insert(w);
                    }
                }
                queue.insert((adj[u].len(), u));
            }
            order.push(v);
            columns.push(near);
        }
        let mut rank = vec![0; n];
        for (k, &v) in order.iter().enumerate() {
            rank[v] = k;
        }
        let mut start = vec![0];
        let mut rows = Vec::new();
        for (k, near) in columns.iter().enumerate() {
            rows.push(k);
            let first = rows.len();
            rows.extend(near.iter().map(|&u| rank[u]));
            rows[first..].sort_unstable();
            start.push(rows.len());
        }
        let values = vec![0.0; rows.len()];
        Ok(Self {
            order,
            rank,
            start,
            rows,
            values,
        })
    }

    /// Dimension of the matrix.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether the matrix is `0 x 0`.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// `order()[k]` is the index eliminated `k`-th (a good column order for a
    /// sparse QR of the same pattern).
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// Sets every value to zero.
    pub fn clear(&mut self) {
        self.values.fill(0.0);
    }

    /// Adds `v` to the symmetric entry `(i, j)`; give each unordered pair once.
    /// Fails if the entry is not part of the analysed pattern.
    pub fn add(&mut self, i: usize, j: usize, v: f64) -> Result<(), LinAlgError> {
        let (Some(&a), Some(&b)) = (self.rank.get(i), self.rank.get(j)) else {
            return Err(LinAlgError::Dimension);
        };
        let (col, row) = (a.min(b), a.max(b));
        let range = self.start[col]..self.start[col + 1];
        let at = self.rows[range.clone()]
            .binary_search(&row)
            .map_err(|_| LinAlgError::Dimension)?;
        self.values[range.start + at] += v;
        Ok(())
    }

    /// Replaces the assembled matrix by its Cholesky factor. Fails as singular
    /// when a pivot is not positive.
    pub fn factor(&mut self) -> Result<(), LinAlgError> {
        for j in 0..self.len() {
            let (lo, hi) = (self.start[j], self.start[j + 1]);
            let d = self.values[lo];
            if !d.is_finite() {
                return Err(LinAlgError::NonFinite);
            }
            if d <= 0.0 {
                return Err(LinAlgError::Singular);
            }
            let d = d.sqrt();
            self.values[lo] = d;
            for v in &mut self.values[lo + 1..hi] {
                *v /= d;
            }
            // Right-looking update: rows >= i of column j are a subset of the
            // pattern of column i, so one forward walk finds every target.
            for p in lo + 1..hi {
                let i = self.rows[p];
                let f = self.values[p];
                let mut at = self.start[i];
                for q in p..hi {
                    while self.rows[at] < self.rows[q] {
                        at += 1;
                    }
                    self.values[at] -= f * self.values[q];
                }
            }
        }
        Ok(())
    }

    /// Solves `A x = b` after [`SparseCholesky::factor`].
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, LinAlgError> {
        let n = self.len();
        if b.len() != n {
            return Err(LinAlgError::Dimension);
        }
        let mut y: Vec<f64> = self.order.iter().map(|&i| b[i]).collect();
        for j in 0..n {
            y[j] /= self.values[self.start[j]];
            for k in self.start[j] + 1..self.start[j + 1] {
                y[self.rows[k]] -= self.values[k] * y[j];
            }
        }
        for j in (0..n).rev() {
            for k in self.start[j] + 1..self.start[j + 1] {
                y[j] -= self.values[k] * y[self.rows[k]];
            }
            y[j] /= self.values[self.start[j]];
        }
        let mut x = vec![0.0; n];
        for (k, &i) in self.order.iter().enumerate() {
            x[i] = y[k];
        }
        if x.iter().all(|v| v.is_finite()) {
            Ok(x)
        } else {
            Err(LinAlgError::NonFinite)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn rejects_bad_input() {
        assert!(SparseCholesky::analyze(2, &[vec![0, 2]]).is_err());
        let mut c = SparseCholesky::analyze(2, &[]).unwrap();
        assert!(c.add(0, 1, 1.0).is_err());
        assert_eq!(c.factor(), Err(LinAlgError::Singular));
    }

    proptest! {
        #[test]
        fn solves_random_sparse_systems(
            cliques in proptest::collection::vec(proptest::collection::vec(0usize..20, 1..4), 0..30),
            seed in proptest::collection::vec(-1.0f64..1.0, 20),
        ) {
            let n = 20;
            let mut a = vec![0.0; n * n];
            for (k, c) in cliques.iter().enumerate() {
                for &i in c {
                    for &j in c {
                        let (vi, vj) = (seed[(i + k) % n], seed[(j + k) % n]);
                        a[i * n + j] += vi * vj;
                    }
                }
            }
            for i in 0..n { a[i * n + i] += 1.0; }
            let mut s = SparseCholesky::analyze(n, &cliques).unwrap();
            for i in 0..n {
                for j in i..n {
                    if a[i * n + j] != 0.0 {
                        s.add(i, j, a[i * n + j]).unwrap();
                    }
                }
            }
            s.factor().unwrap();
            let x = s.solve(&seed).unwrap();
            for i in 0..n {
                let r: f64 = (0..n).map(|j| a[i * n + j] * x[j]).sum::<f64>() - seed[i];
                prop_assert!(r.abs() < 1e-9, "{r}");
            }
        }
    }
}
