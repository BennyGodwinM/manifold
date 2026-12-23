//! Polynomials. Coefficients are always listed from the highest degree down.
//!
//! Real roots are isolated between the roots of the derivative (found by the
//! same method, recursively) and refined by safeguarded Newton iteration. A
//! derivative root at which the polynomial is zero to within its rounding error
//! is reported as a multiple root.

/// A real root and its multiplicity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolyRoot {
    /// Value of the root.
    pub x: f64,
    /// How many times it occurs.
    pub multiplicity: usize,
}

/// Value of the polynomial at `x`.
pub fn horner(coeffs: &[f64], x: f64) -> f64 {
    coeffs.iter().fold(0.0, |acc, &c| acc * x + c)
}

/// Value and first derivative at `x`.
pub fn horner_deriv(coeffs: &[f64], x: f64) -> (f64, f64) {
    coeffs
        .iter()
        .fold((0.0, 0.0), |(p, d), &c| (p * x + c, d * x + p))
}

/// Binomial coefficient `C(n, k)` as a float; zero when `k > n`.
/// Exact while the result and intermediate products fit in 53 bits.
pub fn binomial(n: u32, k: u32) -> f64 {
    if k > n {
        return 0.0;
    }
    let mut r = 1.0;
    for i in 1..=k.min(n - k) {
        r = r * f64::from(n - k.min(n - k) + i) / f64::from(i);
        if r.is_infinite() {
            break;
        }
    }
    r.round()
}

/// Real roots of `a x² + b x + c`, ascending. Roots closer than `merge_tol`
/// are merged and their multiplicities added.
pub fn quadratic_roots(a: f64, b: f64, c: f64, merge_tol: f64) -> Vec<PolyRoot> {
    real_roots(&[a, b, c], merge_tol)
}

/// Real roots of `a x³ + b x² + c x + d`; see [`quadratic_roots`].
pub fn cubic_roots(a: f64, b: f64, c: f64, d: f64, merge_tol: f64) -> Vec<PolyRoot> {
    real_roots(&[a, b, c, d], merge_tol)
}

/// Real roots of `a x⁴ + b x³ + c x² + d x + e`; see [`quadratic_roots`].
pub fn quartic_roots(a: f64, b: f64, c: f64, d: f64, e: f64, merge_tol: f64) -> Vec<PolyRoot> {
    real_roots(&[a, b, c, d, e], merge_tol)
}

/// Real roots of a polynomial of any (small) degree, ascending. Leading zeros
/// lower the degree. A constant, including the zero polynomial, and any
/// non-finite coefficient give no roots.
pub fn real_roots(coeffs: &[f64], merge_tol: f64) -> Vec<PolyRoot> {
    if coeffs.iter().any(|c| !c.is_finite()) {
        return Vec::new();
    }
    let lead = coeffs.iter().position(|&c| c != 0.0);
    let Some(lead) = lead else {
        return Vec::new();
    };
    let mut merged: Vec<PolyRoot> = Vec::new();
    for r in isolate(&coeffs[lead..]) {
        match merged.last_mut() {
            Some(m) if r.x - m.x <= merge_tol => {
                let total = m.multiplicity + r.multiplicity;
                m.x += (r.x - m.x) * r.multiplicity as f64 / total as f64;
                m.multiplicity = total;
            }
            _ => merged.push(r),
        }
    }
    merged
}

/// Whether `p(x)` cannot be told apart from zero: compares with the standard
/// Horner rounding error bound `γ · Σ|aᵢ||x|ⁱ`, widened to `4(n+1)` units of
/// `f64::EPSILON` to cover rounding of the coefficients themselves.
fn is_noise(c: &[f64], x: f64) -> bool {
    let ax = x.abs();
    let size = c.iter().fold(0.0, |acc, &a| acc * ax + a.abs());
    let bound = 4.0 * c.len() as f64 * f64::EPSILON * size;
    bound.is_finite() && horner(c, x).abs() <= bound
}

/// Roots of a polynomial with a non-zero leading coefficient, ascending.
fn isolate(c: &[f64]) -> Vec<PolyRoot> {
    let n = c.len() - 1;
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        let x = -c[1] / c[0];
        return if x.is_finite() {
            vec![PolyRoot { x, multiplicity: 1 }]
        } else {
            Vec::new()
        };
    }
    let deriv: Vec<f64> = (0..n).map(|i| c[i] * (n - i) as f64).collect();
    let crit = isolate(&deriv);

    // Twice the Cauchy bound, so that rounding cannot put a root on or outside
    // an end point.
    let ratio = c[1..].iter().fold(0.0f64, |m, &a| m.max((a / c[0]).abs()));
    let bound = (2.0 * (1.0 + ratio)).min(f64::MAX);

    // Breakpoints with the sign of p there (0 for a root).
    let mut points: Vec<(f64, i8)> = vec![(-bound, sign(horner(c, -bound)))];
    let mut roots = Vec::new();
    let mut i = 0;
    while i < crit.len() {
        let x = crit[i].x;
        if !is_noise(c, x) {
            points.push((x, sign(horner(c, x))));
            i += 1;
            continue;
        }
        // p is monotone between neighbouring derivative roots, so a run of
        // near-zero ones is a single multiple root.
        let mut best = x;
        let mut last = x;
        let mut mult = 1;
        while i < crit.len() && is_noise(c, crit[i].x) {
            mult += crit[i].multiplicity;
            last = crit[i].x;
            if horner(c, last).abs() < horner(c, best).abs() {
                best = last;
            }
            i += 1;
        }
        points.push((x, 0));
        points.push((last, 0));
        roots.push(PolyRoot {
            x: best,
            multiplicity: mult.min(n),
        });
    }
    points.push((bound, sign(horner(c, bound))));

    for w in points.windows(2) {
        let ((a, sa), (b, sb)) = (w[0], w[1]);
        if sa * sb < 0 {
            roots.push(PolyRoot {
                x: refine(c, a, b, sa < 0),
                multiplicity: 1,
            });
        }
    }
    roots.sort_by(|p, q| p.x.total_cmp(&q.x));
    roots
}

fn sign(v: f64) -> i8 {
    i8::from(v > 0.0) - i8::from(v < 0.0)
}

/// Safeguarded Newton on a sign-changing interval, run to full `f64` precision.
fn refine(c: &[f64], a: f64, b: f64, a_negative: bool) -> f64 {
    let (mut neg, mut pos) = if a_negative { (a, b) } else { (b, a) };
    let mut x = 0.5 * a + 0.5 * b;
    let mut prev_step = f64::INFINITY;
    // Enough for bisection across the whole exponent range.
    for _ in 0..2200 {
        let (p, d) = horner_deriv(c, x);
        if p == 0.0 {
            break;
        }
        if p < 0.0 {
            neg = x;
        } else {
            pos = x;
        }
        let newton = x - p / d;
        if newton == x {
            break;
        }
        let usable = (newton - neg) * (newton - pos) < 0.0 && (newton - x).abs() < 0.5 * prev_step;
        let next = if usable {
            newton
        } else {
            0.5 * neg + 0.5 * pos
        };
        if next == neg || next == pos {
            break;
        }
        prev_step = (next - x).abs();
        x = next;
    }
    x
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;
    use proptest::prelude::*;

    fn expand(roots: &[f64]) -> Vec<f64> {
        let mut c = vec![1.0];
        for &r in roots {
            c.push(0.0);
            for i in (1..c.len()).rev() {
                c[i] -= r * c[i - 1];
            }
        }
        c
    }

    fn check(found: &[PolyRoot], expected: &[(f64, usize)], eps: f64) {
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (f, &(x, m)) in found.iter().zip(expected) {
            assert_abs_diff_eq!(f.x, x, epsilon = eps);
            assert_eq!(f.multiplicity, m, "{found:?}");
        }
    }

    #[test]
    fn horner_values() {
        assert_eq!(horner(&[1.0, 2.0, 3.0], 2.0), 11.0);
        assert_eq!(horner_deriv(&[1.0, 2.0, 3.0], 2.0), (11.0, 6.0));
        assert_eq!(horner(&[], 5.0), 0.0);
    }

    #[test]
    fn binomials() {
        assert_eq!(binomial(0, 0), 1.0);
        assert_eq!(binomial(5, 2), 10.0);
        assert_eq!(binomial(50, 25), 126_410_606_437_752.0);
        assert_eq!(binomial(3, 4), 0.0);
    }

    #[test]
    fn simple_quadratics() {
        check(
            &quadratic_roots(1.0, -3.0, 2.0, 0.0),
            &[(1.0, 1), (2.0, 1)],
            1e-15,
        );
        check(&quadratic_roots(1.0, 0.0, 1.0, 0.0), &[], 0.0);
        check(&quadratic_roots(0.0, 2.0, -4.0, 0.0), &[(2.0, 1)], 0.0);
        check(&quadratic_roots(0.0, 0.0, 1.0, 0.0), &[], 0.0);
        check(&quadratic_roots(0.0, 0.0, 0.0, 0.0), &[], 0.0);
        check(&quadratic_roots(f64::NAN, 1.0, 1.0, 0.0), &[], 0.0);
    }

    #[test]
    fn cancellation_prone_quadratic() {
        let r = quadratic_roots(1.0, -1e8, 1.0, 0.0);
        assert_eq!(r.len(), 2);
        assert!((r[0].x - 1e-8).abs() < 1e-22);
        assert!((r[1].x - 1e8).abs() < 1e-6);
    }

    #[test]
    fn multiple_roots() {
        check(&quadratic_roots(1.0, -2.0, 1.0, 0.0), &[(1.0, 2)], 1e-12);
        let c = expand(&[0.1, 0.1]);
        check(&quadratic_roots(c[0], c[1], c[2], 0.0), &[(0.1, 2)], 1e-8);
        let c = expand(&[2.0, 2.0, 2.0]);
        check(
            &cubic_roots(c[0], c[1], c[2], c[3], 0.0),
            &[(2.0, 3)],
            1e-10,
        );
        let c = expand(&[-1.0, 3.0, 3.0]);
        check(
            &cubic_roots(c[0], c[1], c[2], c[3], 0.0),
            &[(-1.0, 1), (3.0, 2)],
            1e-10,
        );
        let c = expand(&[1.0; 4]);
        check(
            &quartic_roots(c[0], c[1], c[2], c[3], c[4], 0.0),
            &[(1.0, 4)],
            1e-10,
        );
        let c = expand(&[-2.0, -2.0, 5.0, 5.0]);
        check(
            &quartic_roots(c[0], c[1], c[2], c[3], c[4], 0.0),
            &[(-2.0, 2), (5.0, 2)],
            1e-10,
        );
    }

    #[test]
    fn merge_tolerance() {
        let c = expand(&[1.0, 1.001]);
        check(
            &quadratic_roots(c[0], c[1], c[2], 0.0),
            &[(1.0, 1), (1.001, 1)],
            1e-10,
        );
        check(
            &quadratic_roots(c[0], c[1], c[2], 0.01),
            &[(1.0005, 2)],
            1e-10,
        );
    }

    #[test]
    fn quartic_without_real_roots_and_biquadratic() {
        check(&quartic_roots(1.0, 0.0, 0.0, 0.0, 1.0, 0.0), &[], 0.0);
        check(
            &quartic_roots(1.0, 0.0, -5.0, 0.0, 4.0, 0.0),
            &[(-2.0, 1), (-1.0, 1), (1.0, 1), (2.0, 1)],
            1e-14,
        );
    }

    #[test]
    fn extreme_scales() {
        let r = quadratic_roots(1e-200, 0.0, -1e-200, 0.0);
        check(&r, &[(-1.0, 1), (1.0, 1)], 1e-15);
        let r = quadratic_roots(1e-30, 1.0, -1.0, 0.0);
        assert_eq!(r.len(), 2);
        assert_abs_diff_eq!(r[1].x, 1.0, epsilon = 1e-15);
    }

    fn separated(n: usize) -> impl Strategy<Value = Vec<f64>> {
        proptest::collection::vec(-10.0f64..10.0, n).prop_filter_map("too close", |mut v| {
            v.sort_by(f64::total_cmp);
            v.windows(2).all(|w| w[1] - w[0] > 0.1).then_some(v)
        })
    }

    proptest! {
        #[test]
        fn reconstructs_random_roots(
            roots in (1usize..5).prop_flat_map(separated),
            lead in prop_oneof![-100.0f64..-0.01, 0.01f64..100.0],
        ) {
            let c: Vec<f64> = expand(&roots).iter().map(|v| v * lead).collect();
            let found = real_roots(&c, 0.0);
            prop_assert_eq!(found.len(), roots.len(), "{:?}", found);
            for (f, r) in found.iter().zip(&roots) {
                prop_assert!((f.x - r).abs() < 1e-7, "{} vs {}", f.x, r);
                prop_assert_eq!(f.multiplicity, 1);
            }
        }

        #[test]
        fn residuals_are_small(c in proptest::collection::vec(-100.0f64..100.0, 3..6)) {
            for r in real_roots(&c, 0.0) {
                let size = c.iter().fold(0.0, |acc, a| acc * r.x.abs() + a.abs());
                prop_assert!(horner(&c, r.x).abs() <= 1e-12 * size);
            }
        }

        #[test]
        fn odd_degree_has_a_root(a in 0.01f64..10.0, b in -10.0f64..10.0, c in -10.0f64..10.0, d in -10.0f64..10.0) {
            let r = cubic_roots(a, b, c, d, 0.0);
            prop_assert!(!r.is_empty());
            prop_assert!(r.iter().map(|r| r.multiplicity).sum::<usize>() <= 3);
        }

        #[test]
        fn integer_multiple_roots(a in -5i32..6, gap in 1i32..11, m in 1usize..4) {
            let b = (a + 5 + gap) % 11 - 5;
            let mut v = vec![f64::from(a); m];
            v.push(f64::from(b));
            let found = real_roots(&expand(&v), 0.0);
            prop_assert_eq!(found.len(), 2, "{:?}", found);
            let ma = found.iter().find(|r| (r.x - f64::from(a)).abs() < 1e-4);
            prop_assert_eq!(ma.map(|r| r.multiplicity), Some(m));
        }
    }
}
