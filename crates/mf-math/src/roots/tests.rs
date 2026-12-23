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
