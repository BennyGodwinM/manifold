//! Display sampling.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use mf_geom::*;
use mf_math::{DVec3, Frame};
use proptest::prelude::*;
use std::f64::consts::TAU;

fn segment_distance(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    let s = if d.length_squared() > 0.0 {
        ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + d * s)
}

fn max_deviation(c: &Curve3, ts: &[f64]) -> f64 {
    ts.windows(2)
        .flat_map(|w| {
            let (a, b) = (c.eval(w[0]), c.eval(w[1]));
            (0..=40).map(move |i| {
                let t = w[0] + (w[1] - w[0]) * f64::from(i) / 40.0;
                segment_distance(c.eval(t), a, b)
            })
        })
        .fold(0.0, f64::max)
}

#[test]
fn line_needs_only_its_ends() {
    let l = Line3::new(DVec3::ZERO, DVec3::X).unwrap();
    assert_eq!(l.sample(iv(0.0, 5.0), 0.1, 0.1, 100), vec![0.0, 5.0]);
    assert!(l.sample(l.domain(), 0.1, 0.1, 100).is_empty());
}

#[test]
fn circle_angle_limit() {
    let c = Circle3::new(Frame::world(), 1.0).unwrap();
    let ts = c.sample(c.domain(), 100.0, 0.1, 10_000);
    assert!(ts.windows(2).all(|w| w[1] - w[0] <= 0.1 + 1e-12));
    assert!(ts.len() < 140);
}

#[test]
fn max_points_is_respected() {
    let c = Circle3::new(Frame::world(), 1000.0).unwrap();
    for max in [2, 3, 17, 100] {
        let ts = c.sample(c.domain(), 1e-6, 1e-3, max);
        assert!(ts.len() <= max && ts.len() >= 2);
        assert_eq!((ts[0], ts[ts.len() - 1]), (0.0, TAU));
    }
}

#[test]
fn invalid_limits_give_the_ends() {
    let c = Circle3::new(Frame::world(), 1.0).unwrap();
    assert_eq!(c.sample(c.domain(), 0.0, 0.1, 10), vec![0.0, TAU]);
    assert_eq!(c.sample(c.domain(), 0.1, 0.1, 1), vec![0.0, TAU]);
}

#[test]
fn cusp_terminates() {
    let c = NurbsCurve3::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::ZERO,
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
        ],
        None,
    )
    .unwrap();
    let ts = c.sample(c.domain(), 1e-3, 0.1, 100_000);
    assert!(ts.len() < 2000, "{}", ts.len());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn polyline_stays_within_chord_tolerance(c in curve3(), chord in 0.001..0.5f64,
                                             a in 0.0..1.0f64, b in 0.0..1.0f64) {
        let r = iv(pick(c.domain(), a), pick(c.domain(), b));
        prop_assume!(r.length() > 1e-6);
        let ts = c.sample(r, chord, 0.3, 200_000);
        prop_assert!(ts.windows(2).all(|w| w[0] < w[1]));
        prop_assert_eq!(ts[0], r.lo);
        prop_assert_eq!(ts[ts.len() - 1], r.hi);
        let worst = max_deviation(&c, &ts);
        prop_assert!(worst <= chord * (1.0 + 1e-9), "{worst} > {chord}");
    }

    #[test]
    fn sampling_is_deterministic(c in curve3()) {
        let r = finite(c.domain());
        prop_assert_eq!(c.sample(r, 0.01, 0.2, 500), c.sample(r, 0.01, 0.2, 500));
    }
}
