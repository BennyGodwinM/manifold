//! One-sided Jacobi singular value decomposition, used as a dense
//! rank-revealing reference. Unlike triangular factorisations, pivoted or not,
//! it cannot be fooled by matrices of Kahan's type.

use super::LinAlgError;

/// Most sweeps over all column pairs; Jacobi converges quadratically and needs
/// about ten.
const MAX_SWEEPS: usize = 60;

/// Rank of a set of rows and how the dependent ones arise.
#[derive(Debug, Clone, PartialEq)]
pub struct RowDependencies {
    /// Singular values larger than the tolerance.
    pub rank: usize,
    /// Singular values, descending.
    pub singular_values: Vec<f64>,
    /// One entry per dependent row, ascending. Each is the latest row of a
    /// linear relation; the entry lists that relation as `(row, coefficient)`.
    pub dependent: Vec<(usize, Vec<(usize, f64)>)>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn rotate(cols: &mut [Vec<f64>], i: usize, j: usize, c: f64, s: f64) {
    let (head, tail) = cols.split_at_mut(j);
    for (x, y) in head[i].iter_mut().zip(&mut tail[0]) {
        (*x, *y) = (c * *x - s * *y, s * *x + c * *y);
    }
}

/// Analyses the `m x n` row-major matrix `a`: rank is the number of singular
/// values above `tol`, and `m - rank` rows are reported as dependent, preferring
/// later rows. A coefficient no larger than `support_tol` is left out of a
/// relation.
pub fn row_dependencies(
    a: &[f64],
    m: usize,
    n: usize,
    tol: f64,
    support_tol: f64,
) -> Result<RowDependencies, LinAlgError> {
    if m.checked_mul(n) != Some(a.len()) {
        return Err(LinAlgError::Dimension);
    }
    if a.iter().any(|v| !v.is_finite()) {
        return Err(LinAlgError::NonFinite);
    }
    // Orthogonalise the rows of `a`; `v` records the combinations taken.
    let mut g: Vec<Vec<f64>> = (0..m).map(|r| a[r * n..(r + 1) * n].to_vec()).collect();
    let mut v: Vec<Vec<f64>> = (0..m)
        .map(|r| (0..m).map(|c| f64::from(u8::from(r == c))).collect())
        .collect();
    for _ in 0..MAX_SWEEPS {
        let mut turned = false;
        for i in 0..m {
            for j in i + 1..m {
                let (p, q, c) = (dot(&g[i], &g[i]), dot(&g[j], &g[j]), dot(&g[i], &g[j]));
                if c.abs() <= 4.0 * f64::EPSILON * (p * q).sqrt() || c == 0.0 {
                    continue;
                }
                turned = true;
                let zeta = (q - p) / (2.0 * c);
                let t = zeta.signum() / (zeta.abs() + zeta.hypot(1.0));
                let cos = 1.0 / t.hypot(1.0);
                rotate(&mut g, i, j, cos, cos * t);
                rotate(&mut v, i, j, cos, cos * t);
            }
        }
        if !turned {
            break;
        }
    }
    let sigma: Vec<f64> = g.iter().map(|c| dot(c, c).sqrt()).collect();
    let mut null: Vec<Vec<f64>> = (0..m)
        .filter(|&k| sigma[k] <= tol)
        .map(|k| std::mem::take(&mut v[k]))
        .collect();
    let rank = m - null.len();
    // Echelon form from the last row backwards.
    let mut dependent = Vec::new();
    let mut row = m;
    let mut done = Vec::new();
    while !null.is_empty() && row > 0 {
        row -= 1;
        let Some(best) =
            (0..null.len()).max_by(|&x, &y| null[x][row].abs().total_cmp(&null[y][row].abs()))
        else {
            break;
        };
        if null[best][row].abs() <= support_tol {
            continue;
        }
        let pivot = null.swap_remove(best);
        for other in &mut null {
            let f = other[row] / pivot[row];
            for (o, p) in other.iter_mut().zip(&pivot) {
                *o -= f * p;
            }
            other[row] = 0.0;
        }
        done.push((row, pivot));
    }
    for (row, y) in done.into_iter().rev() {
        let scale = y[row];
        let relation = y
            .iter()
            .enumerate()
            .map(|(i, &c)| (i, c / scale))
            .filter(|e| e.1.abs() > support_tol)
            .collect();
        dependent.push((row, relation));
    }
    let mut singular_values = sigma;
    singular_values.sort_by(|a, b| b.total_cmp(a));
    Ok(RowDependencies {
        rank,
        singular_values,
        dependent,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::linalg::givens::GivensQr;
    use proptest::prelude::*;

    #[test]
    fn later_rows_are_the_dependent_ones() {
        let a = [1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0];
        let d = row_dependencies(&a, 4, 2, 1e-9, 1e-9).unwrap();
        assert_eq!(d.rank, 2);
        let rows: Vec<usize> = d.dependent.iter().map(|e| e.0).collect();
        assert_eq!(rows, vec![2, 3]);
        assert_eq!(d.dependent[0].1.len(), 3);
        assert_eq!(d.dependent[1].1, vec![(3, 1.0)]);
    }

    /// Kahan's matrix: triangular with a harmless looking diagonal, yet almost
    /// singular. Factorising without seeing that counts one rank too many.
    #[test]
    fn kahan_matrix_fools_unpivoted_qr() {
        let n = 90;
        let c = 0.285f64;
        let s = (1.0 - c * c).sqrt();
        let mut a = vec![0.0; n * n];
        let mut q = GivensQr::new(n, 1e-7);
        for i in 0..n {
            let lead = s.powi(i as i32);
            let row: Vec<(usize, f64)> = (i..n)
                .map(|j| (j, if j == i { lead } else { -c * lead }))
                .collect();
            for &(j, v) in &row {
                a[i * n + j] = v;
            }
            q.add_row(&row);
        }
        assert_eq!(q.rank(), n);
        let d = row_dependencies(&a, n, n, 1e-7, 1e-9).unwrap();
        assert_eq!(d.rank, n - 1);
        assert!(d.singular_values[n - 1] < 1e-9);
        assert!(d.singular_values[n - 2] > 1e-4);
    }

    proptest! {
        /// Products of thin random factors have the rank of the thin side.
        #[test]
        fn known_rank((r, left, right) in (1usize..5).prop_flat_map(|r| (
            Just(r),
            proptest::collection::vec(-1.0f64..1.0, 7 * r),
            proptest::collection::vec(-1.0f64..1.0, 6 * r),
        ))) {
            // Identity blocks keep both factors well away from deficiency.
            let (mut left, mut right) = (left, right);
            for i in 0..r {
                left[i * r + i] += 5.0;
                right[i * 6 + i] += 5.0;
            }
            let mut a = vec![0.0; 42];
            for i in 0..7 {
                for j in 0..6 {
                    a[i * 6 + j] = (0..r).map(|k| left[i * r + k] * right[k * 6 + j]).sum();
                }
            }
            let d = row_dependencies(&a, 7, 6, 1e-9, 1e-9).unwrap();
            prop_assert_eq!(d.rank, r);
            prop_assert_eq!(d.dependent.len(), 7 - r);
            for (_, relation) in &d.dependent {
                for j in 0..6 {
                    let s: f64 = relation.iter().map(|&(i, c)| c * a[i * 6 + j]).sum();
                    prop_assert!(s.abs() < 1e-6, "{s}");
                }
            }
        }
    }
}
