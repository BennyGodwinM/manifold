//! Gauss-Legendre quadrature.

use thiserror::Error;

use crate::quad_tables::TABLES;

/// Highest tabulated Gauss-Legendre order.
pub const MAX_ORDER: usize = TABLES.len();

/// Order used on each panel by [`adaptive`].
const PANEL_ORDER: usize = 10;

/// Errors from quadrature.
#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum QuadError {
    /// The order is zero or above [`MAX_ORDER`].
    #[error("unsupported quadrature order {0}")]
    Order(usize),
    /// A bound was not finite or the tolerance was not positive.
    #[error("invalid argument")]
    InvalidArgument,
    /// The integrand returned a non-finite value.
    #[error("integrand is not finite")]
    NonFinite,
    /// The panel limit was reached before the tolerance was met.
    #[error("quadrature did not converge (estimate {estimate})")]
    NoConvergence {
        /// Best value available.
        estimate: f64,
    },
}

fn panel(f: &mut impl FnMut(f64) -> f64, a: f64, b: f64, order: usize) -> f64 {
    let c = 0.5 * a + 0.5 * b;
    let h = 0.5 * (b - a);
    let sum: f64 = TABLES[order - 1]
        .iter()
        .map(|&(x, w)| {
            if x == 0.0 {
                w * f(c)
            } else {
                w * (f(c - h * x) + f(c + h * x))
            }
        })
        .sum();
    sum * h
}

/// `order`-point Gauss-Legendre estimate of the integral of `f` over `[a, b]`,
/// exact for polynomials up to degree `2 * order - 1`. `a > b` gives the
/// negated integral.
pub fn gauss_legendre(
    mut f: impl FnMut(f64) -> f64,
    a: f64,
    b: f64,
    order: usize,
) -> Result<f64, QuadError> {
    if !(1..=MAX_ORDER).contains(&order) {
        return Err(QuadError::Order(order));
    }
    Ok(panel(&mut f, a, b, order))
}

/// Integrates `f` over `[a, b]` by repeated halving of panels until the summed
/// difference between a panel and its two halves is within the absolute
/// tolerance `tol`. At most `max_panels` panels are split.
pub fn adaptive(
    mut f: impl FnMut(f64) -> f64,
    a: f64,
    b: f64,
    tol: f64,
    max_panels: usize,
) -> Result<f64, QuadError> {
    if !(a.is_finite() && b.is_finite() && tol > 0.0) {
        return Err(QuadError::InvalidArgument);
    }
    if a == b {
        return Ok(0.0);
    }
    let width = (b - a).abs();
    let first = panel(&mut f, a, b, PANEL_ORDER);
    let mut stack = vec![(a, b, first)];
    let mut total = 0.0;
    let mut splits = 0;
    let mut converged = true;
    while let Some((lo, hi, whole)) = stack.pop() {
        let mid = 0.5 * lo + 0.5 * hi;
        let left = panel(&mut f, lo, mid, PANEL_ORDER);
        let right = panel(&mut f, mid, hi, PANEL_ORDER);
        let sum = left + right;
        if !sum.is_finite() || !whole.is_finite() {
            return Err(QuadError::NonFinite);
        }
        // Each panel gets the share of the tolerance matching its width.
        if (sum - whole).abs() <= tol * ((hi - lo).abs() / width) {
            total += sum;
        } else if splits < max_panels && mid != lo && mid != hi {
            splits += 1;
            stack.push((mid, hi, right));
            stack.push((lo, mid, left));
        } else {
            converged = false;
            total += sum;
        }
    }
    if converged {
        Ok(total)
    } else {
        Err(QuadError::NoConvergence { estimate: total })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;
    use proptest::prelude::*;
    use std::f64::consts::PI;

    #[test]
    fn weights_sum_to_two() {
        for n in 1..=MAX_ORDER {
            let v = gauss_legendre(|_| 1.0, -1.0, 1.0, n).unwrap();
            assert_abs_diff_eq!(v, 2.0, epsilon = 1e-14);
        }
    }

    #[test]
    fn monomials_exact_to_degree_2n_minus_1() {
        for n in 1..=MAX_ORDER {
            for d in 0..2 * n {
                let v = gauss_legendre(|x| x.powi(d as i32), 0.0, 1.0, n).unwrap();
                assert_abs_diff_eq!(v, 1.0 / (d as f64 + 1.0), epsilon = 1e-14);
            }
        }
    }

    #[test]
    fn not_exact_beyond() {
        let v = gauss_legendre(|x| x.powi(4), -1.0, 1.0, 2).unwrap();
        assert!((v - 0.4).abs() > 0.1);
    }

    #[test]
    fn bad_arguments() {
        assert_eq!(gauss_legendre(|x| x, 0.0, 1.0, 0), Err(QuadError::Order(0)));
        assert_eq!(
            gauss_legendre(|x| x, 0.0, 1.0, 17),
            Err(QuadError::Order(17))
        );
        assert_eq!(
            adaptive(|x| x, 0.0, 1.0, 0.0, 10),
            Err(QuadError::InvalidArgument)
        );
        assert_eq!(
            adaptive(|_| f64::NAN, 0.0, 1.0, 1e-9, 10),
            Err(QuadError::NonFinite)
        );
    }

    #[test]
    fn adaptive_smooth_and_reversed() {
        assert_abs_diff_eq!(
            adaptive(f64::sin, 0.0, PI, 1e-12, 100).unwrap(),
            2.0,
            epsilon = 1e-12
        );
        assert_abs_diff_eq!(
            adaptive(f64::sin, PI, 0.0, 1e-12, 100).unwrap(),
            -2.0,
            epsilon = 1e-12
        );
        assert_eq!(adaptive(f64::sin, 1.0, 1.0, 1e-12, 100), Ok(0.0));
    }

    #[test]
    fn adaptive_endpoint_singularity() {
        let v = adaptive(f64::sqrt, 0.0, 1.0, 1e-10, 1000).unwrap();
        assert_abs_diff_eq!(v, 2.0 / 3.0, epsilon = 1e-9);
    }

    #[test]
    fn adaptive_reports_failure() {
        let r = adaptive(|x| (50.0 * x).sin().abs(), 0.0, 10.0, 1e-13, 4);
        assert!(matches!(r, Err(QuadError::NoConvergence { .. })));
    }

    proptest! {
        #[test]
        fn polynomials_exact(
            (n, c) in (1usize..=16).prop_flat_map(|n| (Just(n), proptest::collection::vec(-5.0f64..5.0, 1..=2 * n))),
            a in -1.0f64..0.0,
            b in 0.0f64..1.0,
        ) {
            let deg = c.len() - 1;
            let v = gauss_legendre(|x| crate::poly::horner(&c, x), a, b, n).unwrap();
            let exact: f64 = c.iter().enumerate().map(|(i, k)| {
                let p = (deg - i + 1) as i32;
                k * (b.powi(p) - a.powi(p)) / f64::from(p)
            }).sum();
            prop_assert!((v - exact).abs() < 1e-12, "{v} vs {exact}");
        }
    }
}
