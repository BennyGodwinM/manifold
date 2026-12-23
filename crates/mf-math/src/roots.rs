//! Root finding: bisection, Brent, safeguarded Newton, and damped Newton in
//! two and three unknowns.
//!
//! Every solver takes its tolerances and iteration limit from the caller.

use glam::{DMat2, DMat3, DVec2, DVec3};
use thiserror::Error;

/// Errors from root finding.
#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum RootError {
    /// The function does not change sign over the bracket.
    #[error("interval does not bracket a root")]
    NotBracketed,
    /// The iteration limit was reached or no further progress was possible.
    #[error("root finder did not converge (best estimate {best})")]
    NoConvergence {
        /// Best abscissa found (first coordinate for systems).
        best: f64,
    },
    /// The function returned NaN, or a system returned a non-finite value.
    #[error("function is not finite at {at}")]
    NonFinite {
        /// Abscissa of the failure (first coordinate for systems).
        at: f64,
    },
    /// The Jacobian of a system is singular.
    #[error("singular Jacobian")]
    SingularJacobian,
    /// A bound was not finite or a tolerance was negative.
    #[error("invalid argument")]
    InvalidArgument,
}

fn check_args(a: f64, b: f64, xtol: f64) -> Result<(), RootError> {
    if a.is_finite() && b.is_finite() && xtol >= 0.0 {
        Ok(())
    } else {
        Err(RootError::InvalidArgument)
    }
}

fn finite_at(y: f64, x: f64) -> Result<f64, RootError> {
    if y.is_nan() {
        Err(RootError::NonFinite { at: x })
    } else {
        Ok(y)
    }
}

/// Evaluated bracket: `Ok(Err(root))` when an end point is already a root.
type Bracket = Result<(f64, f64), f64>;

fn bracket(f: &mut impl FnMut(f64) -> f64, a: f64, b: f64) -> Result<Bracket, RootError> {
    let fa = finite_at(f(a), a)?;
    if fa == 0.0 {
        return Ok(Err(a));
    }
    let fb = finite_at(f(b), b)?;
    if fb == 0.0 {
        return Ok(Err(b));
    }
    if (fa > 0.0) == (fb > 0.0) {
        return Err(RootError::NotBracketed);
    }
    Ok(Ok((fa, fb)))
}

/// Bisection on a sign-changing bracket, until the bracket is no wider than
/// `xtol` or cannot be split in `f64`.
pub fn bisection(
    mut f: impl FnMut(f64) -> f64,
    a: f64,
    b: f64,
    xtol: f64,
    max_iter: usize,
) -> Result<f64, RootError> {
    check_args(a, b, xtol)?;
    let (fa, _) = match bracket(&mut f, a, b)? {
        Ok(v) => v,
        Err(x) => return Ok(x),
    };
    let (mut lo, mut hi) = (a, b);
    let lo_positive = fa > 0.0;
    let mut mid = 0.5 * lo + 0.5 * hi;
    for _ in 0..max_iter {
        if (hi - lo).abs() <= xtol || mid == lo || mid == hi {
            return Ok(mid);
        }
        let fm = finite_at(f(mid), mid)?;
        if fm == 0.0 {
            return Ok(mid);
        }
        if (fm > 0.0) == lo_positive {
            lo = mid;
        } else {
            hi = mid;
        }
        mid = 0.5 * lo + 0.5 * hi;
    }
    Err(RootError::NoConvergence { best: mid })
}

/// Brent's method (inverse quadratic / secant with bisection safeguard) on a
/// sign-changing bracket.
pub fn brent(
    mut f: impl FnMut(f64) -> f64,
    a: f64,
    b: f64,
    xtol: f64,
    max_iter: usize,
) -> Result<f64, RootError> {
    check_args(a, b, xtol)?;
    let (mut fa, mut fb) = match bracket(&mut f, a, b)? {
        Ok(v) => v,
        Err(x) => return Ok(x),
    };
    let (mut a, mut b) = (a, b);
    let (mut c, mut fc) = (a, fa);
    let mut d = b - a;
    let mut e = d;
    for _ in 0..max_iter {
        if (fb > 0.0) == (fc > 0.0) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }
        // Smallest useful step: the caller's tolerance plus the f64 spacing at b.
        let tol1 = 2.0 * f64::EPSILON * b.abs() + 0.5 * xtol;
        let m = 0.5 * (c - b);
        if m.abs() <= tol1 || fb == 0.0 {
            return Ok(b);
        }
        if e.abs() >= tol1 && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (mut p, mut q) = if a == c {
                (2.0 * m * s, 1.0 - s)
            } else {
                let q = fa / fc;
                let r = fb / fc;
                (
                    s * (2.0 * m * q * (q - r) - (b - a) * (r - 1.0)),
                    (q - 1.0) * (r - 1.0) * (s - 1.0),
                )
            };
            if p > 0.0 {
                q = -q;
            } else {
                p = -p;
            }
            if 2.0 * p < (3.0 * m * q - (tol1 * q).abs()).min((e * q).abs()) {
                e = d;
                d = p / q;
            } else {
                d = m;
                e = m;
            }
        } else {
            d = m;
            e = m;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol1 { d } else { tol1.copysign(m) };
        fb = finite_at(f(b), b)?;
    }
    Err(RootError::NoConvergence { best: b })
}

/// Newton's method kept inside a sign-changing bracket, with bisection whenever
/// a step would leave it or converges too slowly. `fdf` returns `(f, f')`.
/// `x0` outside the bracket is replaced by the midpoint.
pub fn newton_safe(
    mut fdf: impl FnMut(f64) -> (f64, f64),
    a: f64,
    b: f64,
    x0: f64,
    xtol: f64,
    max_iter: usize,
) -> Result<f64, RootError> {
    check_args(a, b, xtol)?;
    let (fa, _) = match bracket(&mut |x| fdf(x).0, a, b)? {
        Ok(v) => v,
        Err(x) => return Ok(x),
    };
    // neg has f < 0, pos has f > 0.
    let (mut neg, mut pos) = if fa < 0.0 { (a, b) } else { (b, a) };
    let inside = |x: f64, p: f64, q: f64| (x - p) * (x - q) < 0.0;
    let mut x = if inside(x0, a, b) {
        x0
    } else {
        0.5 * a + 0.5 * b
    };
    let mut prev_step = (b - a).abs();
    let (mut f, mut df) = fdf(x);
    for _ in 0..max_iter {
        finite_at(f, x)?;
        if f == 0.0 {
            return Ok(x);
        }
        if f < 0.0 {
            neg = x;
        } else {
            pos = x;
        }
        let mut next = x - f / df;
        // Also taken for a zero or NaN derivative.
        if !inside(next, neg, pos) || (next - x).abs() > 0.5 * prev_step {
            next = 0.5 * neg + 0.5 * pos;
        }
        // A Newton step smaller than the spacing of x lands on x itself.
        if df.is_finite() && x - f / df == x {
            return Ok(x);
        }
        let step = (next - x).abs();
        if step <= xtol || next == neg || next == pos {
            return Ok(next);
        }
        prev_step = step;
        x = next;
        (f, df) = fdf(x);
    }
    Err(RootError::NoConvergence { best: x })
}

macro_rules! newton_system {
    ($(#[$doc:meta])* $name:ident, $vec:ident, $mat:ident) => {
        $(#[$doc])*
        ///
        /// `fj` returns the residual and its Jacobian. The iteration stops when
        /// the residual length is at most `ftol`, or when the full Newton step
        /// is at most `xtol`. Steps are halved until the residual decreases.
        pub fn $name(
            mut fj: impl FnMut($vec) -> ($vec, $mat),
            x0: $vec,
            xtol: f64,
            ftol: f64,
            max_iter: usize,
        ) -> Result<$vec, RootError> {
            if !x0.is_finite() || xtol.is_nan() || ftol.is_nan() || xtol < 0.0 || ftol < 0.0 {
                return Err(RootError::InvalidArgument);
            }
            let mut x = x0;
            let (mut f, mut j) = fj(x);
            for _ in 0..max_iter {
                if !f.is_finite() || !j.is_finite() {
                    return Err(RootError::NonFinite { at: x.x });
                }
                if f.length() <= ftol {
                    return Ok(x);
                }
                let det = j.determinant();
                if det == 0.0 || !det.is_finite() {
                    return Err(RootError::SingularJacobian);
                }
                let step = -(j.inverse() * f);
                if !step.is_finite() {
                    return Err(RootError::SingularJacobian);
                }
                if step.length() <= xtol {
                    return Ok(x + step);
                }
                let mut lambda = 1.0;
                loop {
                    let trial = x + step * lambda;
                    let (ft, jt) = fj(trial);
                    if ft.is_finite() && ft.length() < f.length() {
                        (x, f, j) = (trial, ft, jt);
                        break;
                    }
                    lambda *= 0.5;
                    if trial == x || lambda < f64::EPSILON {
                        return Err(RootError::NoConvergence { best: x.x });
                    }
                }
            }
            if f.length() <= ftol {
                Ok(x)
            } else {
                Err(RootError::NoConvergence { best: x.x })
            }
        }
    };
}

newton_system!(
    /// Damped Newton iteration for two equations in two unknowns.
    newton2,
    DVec2,
    DMat2
);
newton_system!(
    /// Damped Newton iteration for three equations in three unknowns.
    newton3,
    DVec3,
    DMat3
);

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;
    use proptest::prelude::*;

    const SQRT2: f64 = std::f64::consts::SQRT_2;

    fn sq(x: f64) -> f64 {
        x * x - 2.0
    }

    #[test]
    fn finds_sqrt_two() {
        assert_abs_diff_eq!(
            bisection(sq, 0.0, 2.0, 1e-12, 100).unwrap(),
            SQRT2,
            epsilon = 1e-12
        );
        assert_abs_diff_eq!(
            brent(sq, 0.0, 2.0, 1e-14, 100).unwrap(),
            SQRT2,
            epsilon = 1e-13
        );
        let n = newton_safe(|x| (sq(x), 2.0 * x), 0.0, 2.0, 1.0, 1e-14, 100).unwrap();
        assert_abs_diff_eq!(n, SQRT2, epsilon = 1e-14);
    }

    #[test]
    fn reversed_and_endpoint_brackets() {
        assert_abs_diff_eq!(
            brent(sq, 2.0, 0.0, 1e-14, 100).unwrap(),
            SQRT2,
            epsilon = 1e-13
        );
        assert_eq!(bisection(|x| x, 0.0, 1.0, 1e-9, 1), Ok(0.0));
        assert_eq!(brent(|x| x - 1.0, 0.0, 1.0, 1e-9, 1), Ok(1.0));
    }

    #[test]
    fn errors() {
        assert_eq!(brent(sq, 2.0, 3.0, 1e-9, 50), Err(RootError::NotBracketed));
        assert_eq!(
            bisection(sq, 0.0, f64::INFINITY, 1e-9, 50),
            Err(RootError::InvalidArgument)
        );
        assert!(matches!(
            bisection(sq, 0.0, 2.0, 0.0, 3),
            Err(RootError::NoConvergence { .. })
        ));
        assert!(matches!(
            brent(|_| f64::NAN, 0.0, 1.0, 1e-9, 9),
            Err(RootError::NonFinite { .. })
        ));
    }

    #[test]
    fn newton_survives_flat_derivative() {
        // Plain Newton diverges for atan from far away; the bracket saves it.
        let r = newton_safe(
            |x: f64| (x.atan(), 1.0 / (1.0 + x * x)),
            -100.0,
            150.0,
            140.0,
            1e-13,
            100,
        )
        .unwrap();
        assert_abs_diff_eq!(r, 0.0, epsilon = 1e-12);
        let z = newton_safe(|x| (x - 0.3, 0.0), 0.0, 1.0, 0.5, 1e-12, 100).unwrap();
        assert_abs_diff_eq!(z, 0.3, epsilon = 1e-11);
    }

    #[test]
    fn two_unknowns() {
        let r = newton2(
            |p| {
                (
                    DVec2::new(p.x * p.x + p.y * p.y - 4.0, p.x - p.y),
                    DMat2::from_cols(DVec2::new(2.0 * p.x, 1.0), DVec2::new(2.0 * p.y, -1.0)),
                )
            },
            DVec2::new(3.0, 0.5),
            1e-14,
            1e-12,
            50,
        )
        .unwrap();
        assert!(r.distance(DVec2::splat(SQRT2)) < 1e-10);
    }

    #[test]
    fn three_unknowns() {
        let target = DVec3::new(8.0, 27.0, 64.0);
        let r = newton3(
            |p| (p * p * p - target, DMat3::from_diagonal(3.0 * p * p)),
            DVec3::ONE,
            1e-14,
            1e-11,
            100,
        )
        .unwrap();
        assert!(r.distance(DVec3::new(2.0, 3.0, 4.0)) < 1e-10);
    }

    #[test]
    fn singular_jacobian() {
        let r = newton2(|_| (DVec2::ONE, DMat2::ZERO), DVec2::ZERO, 0.0, 0.0, 5);
        assert_eq!(r, Err(RootError::SingularJacobian));
    }

    #[test]
    fn no_solution() {
        let r = newton2(
            |p| {
                (
                    DVec2::new(p.x * p.x + 1.0, p.y),
                    DMat2::from_diagonal(DVec2::new(2.0 * p.x, 1.0)),
                )
            },
            DVec2::new(1.0, 1.0),
            0.0,
            1e-9,
            50,
        );
        assert!(r.is_err());
    }

    proptest! {
        #[test]
        fn monotone_cubics(r in -10.0f64..10.0, a in 0.1f64..5.0, c in 0.1f64..5.0) {
            // f = a(x-r)^3 + c(x-r) is strictly increasing with its root at r.
            let f = |x: f64| a * (x - r).powi(3) + c * (x - r);
            let df = |x: f64| 3.0 * a * (x - r).powi(2) + c;
            let b = brent(f, -20.0, 20.0, 1e-13, 200).unwrap();
            prop_assert!((b - r).abs() < 1e-11);
            let n = newton_safe(|x| (f(x), df(x)), -20.0, 20.0, 0.0, 1e-13, 200).unwrap();
            prop_assert!((n - r).abs() < 1e-11);
            let h = bisection(f, -20.0, 20.0, 1e-12, 200).unwrap();
            prop_assert!((h - r).abs() < 1e-11);
        }
    }
}
