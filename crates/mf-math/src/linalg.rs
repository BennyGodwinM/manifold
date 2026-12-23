//! Small dense linear algebra on row-major matrices.

use thiserror::Error;

pub mod givens;
pub mod sparse;
pub mod svd;

/// Errors from the linear solvers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LinAlgError {
    /// Slice lengths do not match the stated dimensions.
    #[error("matrix or vector dimensions do not match")]
    Dimension,
    /// A pivot (or determinant) did not exceed the pivot tolerance.
    #[error("matrix is singular or rank deficient")]
    Singular,
    /// The input or the solution holds a NaN or infinity.
    #[error("non-finite value in linear system")]
    NonFinite,
}

fn finite(v: &[f64]) -> Result<(), LinAlgError> {
    if v.iter().all(|x| x.is_finite()) {
        Ok(())
    } else {
        Err(LinAlgError::NonFinite)
    }
}

/// LU factorisation with partial pivoting, `P·A = L·U`.
#[derive(Debug, Clone)]
pub struct Lu {
    n: usize,
    lu: Vec<f64>,
    perm: Vec<usize>,
    sign: f64,
}

impl Lu {
    /// Factorises the `n x n` row-major matrix `a`. Fails as singular when no
    /// pivot larger in magnitude than `pivot_tol` is available.
    pub fn factor(mut a: Vec<f64>, n: usize, pivot_tol: f64) -> Result<Self, LinAlgError> {
        if n.checked_mul(n) != Some(a.len()) {
            return Err(LinAlgError::Dimension);
        }
        finite(&a)?;
        let mut perm: Vec<usize> = (0..n).collect();
        let mut sign = 1.0;
        for k in 0..n {
            let mut p = k;
            for r in k + 1..n {
                if a[r * n + k].abs() > a[p * n + k].abs() {
                    p = r;
                }
            }
            let pivot = a[p * n + k];
            if !pivot.is_finite() {
                return Err(LinAlgError::NonFinite);
            }
            if pivot.abs() <= pivot_tol {
                return Err(LinAlgError::Singular);
            }
            if p != k {
                for c in 0..n {
                    a.swap(k * n + c, p * n + c);
                }
                perm.swap(k, p);
                sign = -sign;
            }
            for r in k + 1..n {
                let f = a[r * n + k] / pivot;
                a[r * n + k] = f;
                if f != 0.0 {
                    for c in k + 1..n {
                        a[r * n + c] -= f * a[k * n + c];
                    }
                }
            }
        }
        Ok(Self {
            n,
            lu: a,
            perm,
            sign,
        })
    }

    /// Solves `A·x = b`.
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, LinAlgError> {
        let n = self.n;
        if b.len() != n {
            return Err(LinAlgError::Dimension);
        }
        finite(b)?;
        let mut x: Vec<f64> = self.perm.iter().map(|&i| b[i]).collect();
        for r in 1..n {
            let s: f64 = (0..r).map(|c| self.lu[r * n + c] * x[c]).sum();
            x[r] -= s;
        }
        for r in (0..n).rev() {
            let s: f64 = (r + 1..n).map(|c| self.lu[r * n + c] * x[c]).sum();
            x[r] = (x[r] - s) / self.lu[r * n + r];
        }
        finite(&x)?;
        Ok(x)
    }

    /// Determinant of the factorised matrix.
    pub fn determinant(&self) -> f64 {
        (0..self.n).fold(self.sign, |d, i| d * self.lu[i * self.n + i])
    }
}

/// Solves the dense system `A·x = b`, `a` being `n x n` row-major with
/// `n = b.len()`.
pub fn solve_dense(a: &[f64], b: &[f64], pivot_tol: f64) -> Result<Vec<f64>, LinAlgError> {
    Lu::factor(a.to_vec(), b.len(), pivot_tol)?.solve(b)
}

/// Closed-form (Cramer) solve of a 2x2 system, `a[row][col]`. Singular when
/// `|det a| <= pivot_tol`.
pub fn solve2(a: [[f64; 2]; 2], b: [f64; 2], pivot_tol: f64) -> Result<[f64; 2], LinAlgError> {
    let det = a[0][0] * a[1][1] - a[0][1] * a[1][0];
    if !det.is_finite() {
        return Err(LinAlgError::NonFinite);
    }
    if det.abs() <= pivot_tol {
        return Err(LinAlgError::Singular);
    }
    let x = [
        (b[0] * a[1][1] - a[0][1] * b[1]) / det,
        (a[0][0] * b[1] - b[0] * a[1][0]) / det,
    ];
    finite(&x)?;
    Ok(x)
}

/// Closed-form (Cramer) solve of a 3x3 system, `a[row][col]`. Singular when
/// `|det a| <= pivot_tol`.
pub fn solve3(a: [[f64; 3]; 3], b: [f64; 3], pivot_tol: f64) -> Result<[f64; 3], LinAlgError> {
    let det3 = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let det = det3(&a);
    if !det.is_finite() {
        return Err(LinAlgError::NonFinite);
    }
    if det.abs() <= pivot_tol {
        return Err(LinAlgError::Singular);
    }
    let x = std::array::from_fn(|col| {
        let mut m = a;
        for (row, v) in m.iter_mut().zip(b) {
            row[col] = v;
        }
        det3(&m) / det
    });
    finite(&x)?;
    Ok(x)
}

/// Minimises `‖A·x − b‖₂` for an `m x n` row-major matrix (`m >= n`) by
/// Householder QR. Fails as singular when a diagonal entry of `R` does not
/// exceed `pivot_tol` in magnitude.
pub fn least_squares(
    a: &[f64],
    m: usize,
    n: usize,
    b: &[f64],
    pivot_tol: f64,
) -> Result<Vec<f64>, LinAlgError> {
    if m.checked_mul(n) != Some(a.len()) || b.len() != m || m < n {
        return Err(LinAlgError::Dimension);
    }
    finite(a)?;
    finite(b)?;
    let mut r = a.to_vec();
    let mut y = b.to_vec();
    let mut v = vec![0.0; m];
    let mut diag = vec![0.0; n];
    for k in 0..n {
        let scale = (k..m).fold(0.0f64, |s, i| s.max(r[i * n + k].abs()));
        let norm = if scale == 0.0 {
            0.0
        } else {
            scale
                * (k..m)
                    .map(|i| (r[i * n + k] / scale).powi(2))
                    .sum::<f64>()
                    .sqrt()
        };
        if norm <= pivot_tol {
            return Err(LinAlgError::Singular);
        }
        let alpha = -norm.copysign(r[k * n + k]);
        diag[k] = alpha;
        // Reflector v = x - alpha*e1, scaled so that v[k] = 1.
        let head = r[k * n + k] - alpha;
        v[k] = 1.0;
        for i in k + 1..m {
            v[i] = r[i * n + k] / head;
        }
        let beta = -head / alpha;
        for c in k + 1..n {
            let s = beta * (k..m).map(|i| v[i] * r[i * n + c]).sum::<f64>();
            for i in k..m {
                r[i * n + c] -= s * v[i];
            }
        }
        let s = beta * (k..m).map(|i| v[i] * y[i]).sum::<f64>();
        for i in k..m {
            y[i] -= s * v[i];
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let s: f64 = (k + 1..n).map(|c| r[k * n + c] * x[c]).sum();
        x[k] = (y[k] - s) / diag[k];
    }
    finite(&x)?;
    Ok(x)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;
    use proptest::prelude::*;

    #[test]
    fn needs_pivoting() {
        let x = solve_dense(&[0.0, 1.0, 1.0, 0.0], &[2.0, 3.0], 0.0).unwrap();
        assert_eq!(x, vec![3.0, 2.0]);
    }

    #[test]
    fn singular_and_dimension_errors() {
        let s = [1.0, 2.0, 2.0, 4.0];
        assert_eq!(
            solve_dense(&s, &[1.0, 1.0], 1e-12),
            Err(LinAlgError::Singular)
        );
        assert_eq!(solve_dense(&s, &[1.0], 0.0), Err(LinAlgError::Dimension));
        assert_eq!(
            solve_dense(&[f64::NAN], &[1.0], 0.0),
            Err(LinAlgError::NonFinite)
        );
    }

    #[test]
    fn determinant() {
        let lu = Lu::factor(vec![0.0, 2.0, 3.0, 4.0], 2, 0.0).unwrap();
        assert_abs_diff_eq!(lu.determinant(), -6.0);
    }

    #[test]
    fn closed_forms() {
        let x = solve2([[2.0, 1.0], [1.0, 3.0]], [3.0, 4.0], 0.0).unwrap();
        assert_abs_diff_eq!(x[0], 1.0);
        assert_abs_diff_eq!(x[1], 1.0);
        let y = solve3(
            [[2.0, 0.0, 1.0], [0.0, 3.0, 0.0], [1.0, 0.0, 2.0]],
            [3.0, 3.0, 3.0],
            0.0,
        )
        .unwrap();
        for v in y {
            assert_abs_diff_eq!(v, 1.0);
        }
        assert_eq!(
            solve2([[1.0, 1.0], [1.0, 1.0]], [0.0, 0.0], 0.0),
            Err(LinAlgError::Singular)
        );
        assert_eq!(
            solve3([[0.0; 3]; 3], [0.0; 3], 0.0),
            Err(LinAlgError::Singular)
        );
    }

    #[test]
    fn fits_a_line() {
        let a = [1.0, 0.0, 1.0, 1.0, 1.0, 2.0];
        let x = least_squares(&a, 3, 2, &[1.0, 3.0, 5.0], 1e-12).unwrap();
        assert_abs_diff_eq!(x[0], 1.0, epsilon = 1e-12);
        assert_abs_diff_eq!(x[1], 2.0, epsilon = 1e-12);
    }

    #[test]
    fn rank_deficient_fit() {
        let a = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let r = least_squares(&a, 3, 2, &[1.0, 2.0, 3.0], 1e-12);
        assert_eq!(r, Err(LinAlgError::Singular));
    }

    proptest! {
        #[test]
        fn lu_residual((n, mut a, b) in (1usize..9).prop_flat_map(|n| (
            Just(n),
            proptest::collection::vec(-10.0f64..10.0, n * n),
            proptest::collection::vec(-10.0f64..10.0, n),
        ))) {
            // Diagonal dominance keeps the system well conditioned.
            for i in 0..n { a[i * n + i] += 100.0; }
            let x = solve_dense(&a, &b, 1e-12).unwrap();
            for r in 0..n {
                let s: f64 = (0..n).map(|c| a[r * n + c] * x[c]).sum();
                prop_assert!((s - b[r]).abs() < 1e-10);
            }
        }

        #[test]
        fn least_squares_normal_equations(
            a in proptest::collection::vec(-10.0f64..10.0, 18),
            b in proptest::collection::vec(-10.0f64..10.0, 6),
        ) {
            let Ok(x) = least_squares(&a, 6, 3, &b, 1e-2) else { return Ok(()); };
            // The residual is orthogonal to every column of A.
            let size = 1.0 + x.iter().map(|v| v.abs()).sum::<f64>();
            for c in 0..3 {
                let g: f64 = (0..6).map(|r| {
                    let res: f64 = (0..3).map(|k| a[r * 3 + k] * x[k]).sum::<f64>() - b[r];
                    a[r * 3 + c] * res
                }).sum();
                prop_assert!(g.abs() < 1e-9 * size, "gradient {g}");
            }
        }
    }
}
