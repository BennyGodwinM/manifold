//! Predicate tests against an independent `i128` oracle.

use super::*;
use proptest::prelude::*;

type P2 = [i64; 2];
type P3 = [i64; 3];

fn sign128(v: i128) -> Sign {
    match v.signum() {
        1 => Sign::Positive,
        -1 => Sign::Negative,
        _ => Sign::Zero,
    }
}

fn d(a: i64, b: i64) -> i128 {
    i128::from(a) - i128::from(b)
}

fn oracle2(a: P2, b: P2, c: P2) -> Sign {
    sign128(d(a[0], c[0]) * d(b[1], c[1]) - d(a[1], c[1]) * d(b[0], c[0]))
}

fn oracle3(a: P3, b: P3, c: P3, o: P3) -> Sign {
    let r = [a, b, c].map(|p| [d(p[0], o[0]), d(p[1], o[1]), d(p[2], o[2])]);
    sign128(
        r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
            - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
            + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]),
    )
}

fn oracle_in(a: P2, b: P2, c: P2, o: P2) -> Sign {
    let r = [a, b, c].map(|p| {
        let (x, y) = (d(p[0], o[0]), d(p[1], o[1]));
        [x, y, x * x + y * y]
    });
    sign128(
        r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
            - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
            + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]),
    )
}

/// Scales exercising the filter, the expansions and the integer path.
const SCALES: [i32; 6] = [0, -60, 100, -139, -900, 900];

fn v2(p: P2, e: i32) -> DVec2 {
    DVec2::new(p[0] as f64, p[1] as f64) * 2f64.powi(e)
}

fn v3(p: P3, e: i32) -> DVec3 {
    DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) * 2f64.powi(e)
}

fn check2(a: P2, b: P2, c: P2) {
    let want = oracle2(a, b, c);
    for e in SCALES {
        let [x, y, z] = [a, b, c].map(|p| v2(p, e));
        assert_eq!(orient2d(x, y, z), want, "{a:?} {b:?} {c:?} 2^{e}");
        assert_eq!(orient2d(y, x, z), want.reverse());
        assert_eq!(orient2d(x, z, y), want.reverse());
        assert_eq!(orient2d(y, z, x), want);
    }
}

fn check3(a: P3, b: P3, c: P3, o: P3) {
    let want = oracle3(a, b, c, o);
    for e in SCALES {
        let [x, y, z, w] = [a, b, c, o].map(|p| v3(p, e));
        assert_eq!(orient3d(x, y, z, w), want, "{a:?} {b:?} {c:?} {o:?} 2^{e}");
        assert_eq!(orient3d(y, x, z, w), want.reverse());
        assert_eq!(orient3d(x, z, y, w), want.reverse());
        assert_eq!(orient3d(x, y, w, z), want.reverse());
    }
}

fn check_in(a: P2, b: P2, c: P2, o: P2) {
    let want = oracle_in(a, b, c, o);
    for e in SCALES {
        let [x, y, z, w] = [a, b, c, o].map(|p| v2(p, e));
        assert_eq!(incircle(x, y, z, w), want, "{a:?} {b:?} {c:?} {o:?} 2^{e}");
        assert_eq!(incircle(y, x, z, w), want.reverse());
        assert_eq!(incircle(x, z, y, w), want.reverse());
        assert_eq!(incircle(x, y, w, z), want.reverse());
    }
}

#[test]
fn basic_orientations() {
    let (o, x, y) = (DVec2::ZERO, DVec2::X, DVec2::Y);
    assert_eq!(orient2d(o, x, y), Sign::Positive);
    assert_eq!(orient2d(o, y, x), Sign::Negative);
    assert_eq!(orient2d(o, x, x * 2.0), Sign::Zero);
    assert_eq!(
        orient3d(DVec3::ZERO, DVec3::X, DVec3::Y, -DVec3::Z),
        Sign::Positive
    );
    assert_eq!(
        orient3d(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z),
        Sign::Negative
    );
    assert_eq!(incircle(o, x, y, DVec2::splat(0.5)), Sign::Positive);
    assert_eq!(incircle(o, x, y, DVec2::splat(2.0)), Sign::Negative);
    assert_eq!(incircle(o, x, y, DVec2::ONE), Sign::Zero);
}

#[test]
fn sign_helpers() {
    assert_eq!(Sign::Positive.as_i8(), 1);
    assert_eq!(Sign::Negative.reverse(), Sign::Positive);
    assert_eq!(Sign::Zero.reverse().as_i8(), 0);
}

#[test]
fn non_finite_is_zero() {
    let n = DVec2::new(f64::NAN, 0.0);
    assert_eq!(orient2d(n, DVec2::X, DVec2::Y), Sign::Zero);
    let i = DVec3::splat(f64::INFINITY);
    assert_eq!(orient3d(i, DVec3::X, DVec3::Y, DVec3::Z), Sign::Zero);
    assert_eq!(incircle(n, DVec2::X, DVec2::Y, DVec2::ONE), Sign::Zero);
}

#[test]
fn one_ulp_off_a_line() {
    // The classic case where naive evaluation returns noise.
    let b = DVec2::splat(12.0);
    let c = DVec2::splat(24.0);
    for i in 0..64u64 {
        for j in 0..64u64 {
            let half = 0.5f64.to_bits();
            let a = DVec2::new(f64::from_bits(half + i), f64::from_bits(half + j));
            let want = match j.cmp(&i) {
                Ordering::Greater => Sign::Positive,
                Ordering::Less => Sign::Negative,
                Ordering::Equal => Sign::Zero,
            };
            assert_eq!(orient2d(a, b, c), want, "{i} {j}");
        }
    }
}

#[test]
fn mixed_extreme_magnitudes() {
    let tiny = f64::from_bits(1);
    let huge = f64::MAX;
    let a = DVec2::new(-huge, -huge);
    let b = DVec2::new(huge, huge);
    assert_eq!(orient2d(a, b, DVec2::ZERO), Sign::Zero);
    assert_eq!(orient2d(a, b, DVec2::new(0.0, tiny)), Sign::Positive);
    assert_eq!(orient2d(a, b, DVec2::new(tiny, 0.0)), Sign::Negative);
    let p = DVec3::new(huge, 0.0, 0.0);
    let q = DVec3::new(0.0, huge, 0.0);
    let o = DVec3::ZERO;
    assert_eq!(
        orient3d(p, q, o, DVec3::new(1.0, 1.0, -tiny)),
        Sign::Positive
    );
    assert_eq!(orient3d(p, q, o, DVec3::new(1.0, 1.0, 0.0)), Sign::Zero);
    // Cocircular square of huge side, then nudged by the smallest double.
    let s = 2f64.powi(1000);
    let (u, v, w) = (DVec2::ZERO, DVec2::new(s, 0.0), DVec2::new(s, s));
    assert_eq!(incircle(u, v, w, DVec2::new(0.0, s)), Sign::Zero);
    assert_eq!(incircle(u, v, w, DVec2::new(tiny, s)), Sign::Positive);
    assert_eq!(incircle(u, v, w, DVec2::new(-tiny, s)), Sign::Negative);
}

#[test]
fn large_cocircular_points() {
    // Pythagorean points on a circle of radius 5k, nudged by one unit.
    let k = 1 << 24;
    let (a, b, c) = ([5 * k, 0], [3 * k, 4 * k], [-4 * k, 3 * k]);
    for dx in -1..=1 {
        check_in(a, b, c, [dx, -5 * k]);
        check_in(a, b, c, [-3 * k + dx, -4 * k]);
    }
}

fn small2() -> impl Strategy<Value = P2> {
    prop::array::uniform2(-8i64..9)
}

fn small3() -> impl Strategy<Value = P3> {
    prop::array::uniform3(-4i64..5)
}

fn wide(bits: u32) -> impl Strategy<Value = i64> {
    -(1i64 << bits)..(1i64 << bits)
}

proptest! {
    #[test]
    fn orient2d_small(a in small2(), b in small2(), c in small2()) {
        check2(a, b, c);
    }

    #[test]
    fn orient3d_small(a in small3(), b in small3(), c in small3(), o in small3()) {
        check3(a, b, c, o);
    }

    #[test]
    fn incircle_small(a in small2(), b in small2(), c in small2(), o in small2()) {
        check_in(a, b, c, o);
    }

    #[test]
    fn orient2d_near_collinear(
        base in prop::array::uniform2(wide(40)),
        dir in prop::array::uniform2(wide(30)),
        s in wide(10), t in wide(10),
        nudge in prop::array::uniform2(-1i64..2),
    ) {
        let at = |k: i64| [base[0] + k * dir[0], base[1] + k * dir[1]];
        let c = at(t);
        check2(base, at(s), [c[0] + nudge[0], c[1] + nudge[1]]);
    }

    #[test]
    fn orient3d_near_coplanar(
        base in prop::array::uniform3(wide(36)),
        u in prop::array::uniform3(wide(28)),
        v in prop::array::uniform3(wide(28)),
        s in wide(6), t in wide(6),
        nudge in prop::array::uniform3(-1i64..2),
    ) {
        let b: P3 = std::array::from_fn(|i| base[i] + u[i]);
        let c: P3 = std::array::from_fn(|i| base[i] + v[i]);
        let o: P3 = std::array::from_fn(|i| base[i] + s * u[i] + t * v[i] + nudge[i]);
        check3(base, b, c, o);
    }

    #[test]
    fn incircle_near_cocircular(
        centre in prop::array::uniform2(wide(27)),
        m in 1i64..4000, n in 1i64..4000,
        nudge in prop::array::uniform2(-1i64..2),
    ) {
        // Reflections of one integer point are exactly cocircular.
        let (x, y) = (m * 1009, n * 997);
        let at = |sx: i64, sy: i64| [centre[0] + sx * x, centre[1] + sy * y];
        let o = at(1, -1);
        check_in(at(1, 1), at(-1, 1), at(-1, -1), [o[0] + nudge[0], o[1] + nudge[1]]);
    }

    #[test]
    fn exact_backends_agree(p in prop::array::uniform8(-1e3f64..1e3)) {
        prop_assert_eq!(orient2d_exact::<Expansion>(&p[..6]), orient2d_exact::<Int>(&integers(&p[..6])));
        prop_assert_eq!(incircle_exact::<Expansion>(&p), incircle_exact::<Int>(&integers(&p)));
    }

    #[test]
    fn exact_backends_agree_3d(p in proptest::collection::vec(prop_oneof![-1e3f64..1e3, -1e-9f64..1e-9, -1e12f64..1e12], 12)) {
        prop_assert_eq!(orient3d_exact::<Expansion>(&p), orient3d_exact::<Int>(&integers(&p)));
    }
}
