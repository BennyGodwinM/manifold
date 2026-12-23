//! Global curve interpolation with chord-length parameters and averaged knots.

use mf_math::Tol;

use super::basis::{basis_derivs, find_span};
use crate::error::GeomError;
use crate::limits::MAX_DEGREE;
use crate::point::Point;

/// Returns `(knots, control points)` over the domain `[0, 1]`.
pub(crate) fn interpolate<P: Point>(
    data: &[P],
    degree: usize,
    tol: &Tol,
) -> Result<(Vec<f64>, Vec<P>), GeomError> {
    let n = data.len();
    let p = degree;
    if p == 0 || p > MAX_DEGREE || n <= p {
        return Err(GeomError::InvalidNurbs(
            "interpolation needs 1 <= degree < number of points",
        ));
    }
    if data.iter().any(|q| !q.is_finite()) {
        return Err(GeomError::InvalidVector(
            "interpolation point is not finite",
        ));
    }
    let mut params = vec![0.0; n];
    for i in 1..n {
        let chord = (data[i] - data[i - 1]).length();
        if chord <= tol.linear {
            return Err(GeomError::Degenerate("consecutive points coincide"));
        }
        params[i] = params[i - 1] + chord;
    }
    let total = params[n - 1];
    for v in &mut params {
        *v /= total;
    }
    params[n - 1] = 1.0;
    let mut knots = vec![0.0; p + 1];
    for j in 1..n - p {
        knots.push(params[j..j + p].iter().sum::<f64>() / p as f64);
    }
    knots.extend(std::iter::repeat_n(1.0, p + 1));

    // Banded collocation matrix: row i holds columns i-p ..= i+p. It is totally
    // positive, so elimination without pivoting is stable.
    let width = 2 * p + 1;
    let mut band = vec![0.0; n * width];
    for (i, &u) in params.iter().enumerate() {
        let span = find_span(&knots, p, n, u);
        let row = basis_derivs(&knots, p, span, u)[0];
        for (j, &v) in row.iter().enumerate().take(p + 1) {
            let col = span - p + j;
            if v != 0.0 {
                if col + p < i || col > i + p {
                    return Err(GeomError::Degenerate("interpolation system is singular"));
                }
                band[i * width + col + p - i] = v;
            }
        }
    }
    let mut rhs = data.to_vec();
    for k in 0..n {
        let pivot = band[k * width + p];
        if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
            return Err(GeomError::Degenerate("interpolation system is singular"));
        }
        for i in k + 1..n.min(k + p + 1) {
            let f = band[i * width + k + p - i] / pivot;
            if f != 0.0 {
                for col in k..n.min(k + p + 1) {
                    band[i * width + col + p - i] -= f * band[k * width + col + p - k];
                }
                rhs[i] = rhs[i] - rhs[k] * f;
            }
        }
    }
    for k in (0..n).rev() {
        let mut v = rhs[k];
        for col in k + 1..n.min(k + p + 1) {
            v = v - rhs[col] * band[k * width + col + p - k];
        }
        rhs[k] = v / band[k * width + p];
    }
    Ok((knots, rhs))
}
