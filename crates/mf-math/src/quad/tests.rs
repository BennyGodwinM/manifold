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
fn public_rules_sum_and_exactness() {
    for n in 1..=MAX_ORDER {
        let (x, w) = gauss_legendre_rule(n).unwrap();
        assert_eq!((x.len(), w.len()), (n, n));
        assert!(x.windows(2).all(|p| p[0] < p[1]));
        assert_abs_diff_eq!(w.iter().sum::<f64>(), 2.0, epsilon = 1e-14);
        for i in 0..n {
            assert_eq!((x[i], w[i]), (-x[n - 1 - i], w[n - 1 - i]));
        }
        for d in 0..2 * n {
            let v: f64 = x.iter().zip(w).map(|(x, w)| w * x.powi(d as i32)).sum();
            let exact = if d % 2 == 0 {
                2.0 / (d as f64 + 1.0)
            } else {
                0.0
            };
            assert_abs_diff_eq!(v, exact, epsilon = 1e-14);
        }
    }
    for bad in [0, MAX_ORDER + 1, usize::MAX] {
        assert_eq!(gauss_legendre_rule(bad), Err(QuadError::Order(bad)));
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

/// Integrates over `[0, 1]`, both ways round, for tolerances 1e-4 to 1e-10
/// and requires every answer to be within the request.
fn check_tolerances(f: impl Fn(f64) -> f64, exact: f64) {
    for e in 4..=10 {
        let tol = 10f64.powi(-e);
        for (a, b, sign) in [(0.0, 1.0, 1.0), (1.0, 0.0, -1.0)] {
            let v = adaptive(&f, a, b, tol, 10_000).unwrap();
            let err = (v - sign * exact).abs();
            assert!(err <= tol, "tol {tol:e}: error {err:e}");
        }
    }
}

fn check_abs(c: f64) {
    check_tolerances(|x| (x - c).abs(), 0.5 * (c * c + (1.0 - c) * (1.0 - c)));
}

fn check_sqrt(c: f64) {
    check_tolerances(
        |x| (x - c).abs().sqrt(),
        (c * c.sqrt() + (1.0 - c) * (1.0 - c).sqrt()) / 1.5,
    );
}

fn check_ramp(c: f64) {
    check_tolerances(|x| (x - c).max(0.0).powi(2), (1.0 - c).powi(3) / 3.0);
}

fn check_piecewise(c: f64) {
    check_tolerances(
        |x| if x < c { x * x } else { c * c + 3.0 * (x - c) },
        c.powi(3) / 3.0 + c * c * (1.0 - c) + 1.5 * (1.0 - c).powi(2),
    );
}

/// Peak of standard deviation 1e-3, at least ten of them from either end.
fn check_peak(c: f64) {
    let s = 1e-3;
    check_tolerances(
        |x| (-0.5 * ((x - c) / s).powi(2)).exp(),
        s * (2.0 * PI).sqrt(),
    );
}

#[test]
fn kinks_at_awkward_places() {
    // Panel ends, panel middles and just beside them.
    for k in [0.0_f64, 1.0, 5.0, 16.0, 31.0, 32.0, 63.0, 64.0] {
        for offset in [-1e-4, -1e-6, 0.0, 1e-9, 1e-5, 2e-4] {
            let c = (k / 64.0 + offset).clamp(0.0, 1.0);
            check_abs(c);
            check_sqrt(c);
            check_ramp(c);
            check_piecewise(c);
        }
    }
}

#[test]
fn kinks_swept() {
    for i in 0..200 {
        let c = (f64::from(i) + 0.29) / 200.0;
        check_abs(c);
        check_sqrt(c);
        check_ramp(c);
        check_piecewise(c);
    }
}

#[test]
fn narrow_peaks_swept() {
    for i in 0..400 {
        check_peak(0.01 + 0.98 * (f64::from(i) + 0.5) / 400.0);
    }
}

#[test]
fn jump_in_value() {
    for c in [0.5, 0.3, 1.0 / 3.0, 0.999_99] {
        check_tolerances(|x| if x < c { 0.0 } else { 1.0 }, 1.0 - c);
    }
}

#[test]
fn monomials_to_rule_degree() {
    for k in 0..2 * PANEL_ORDER {
        let exact = 1.0 / (k as f64 + 1.0);
        check_tolerances(|x| x.powi(k as i32), exact);
        let v = adaptive(|x| x.powi(k as i32), 0.0, 1.0, 1e-7, 0).unwrap();
        assert_abs_diff_eq!(v, exact, epsilon = 1e-14);
    }
}

#[test]
fn integrable_end_singularity() {
    let v = adaptive(|x| 1.0 / x.sqrt(), 0.0, 1.0, 1e-6, 10_000).unwrap();
    assert_abs_diff_eq!(v, 2.0, epsilon = 1e-6);
}

#[test]
fn impossible_requests_fail_explicitly() {
    let kink = |x: f64| (x - 0.3).abs();
    for (tol, panels) in [(1e-30, 200), (1e-12, 1), (1e-300, 2000)] {
        let r = adaptive(kink, 0.0, 1.0, tol, panels);
        assert!(matches!(r, Err(QuadError::NoConvergence { .. })), "{r:?}");
    }
    // Not integrable: the panel at the pole cannot be refined far enough.
    let r = adaptive(|x| 1.0 / (x - 1.0).abs(), 1.0, 2.0, 1e-9, 2000);
    assert!(r.is_err(), "{r:?}");
}

#[test]
fn deterministic() {
    let run = || adaptive(|x| (x - 0.37).abs().sqrt(), 0.0, 1.0, 1e-9, 1000).unwrap();
    assert_eq!(run().to_bits(), run().to_bits());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn random_kinks_meet_tolerance(c in 0.0f64..=1.0) {
        check_abs(c);
        check_sqrt(c);
        check_ramp(c);
        check_piecewise(c);
    }

    #[test]
    fn random_peaks_meet_tolerance(c in 0.01f64..0.99) {
        check_peak(c);
    }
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
