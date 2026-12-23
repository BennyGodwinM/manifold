//! Closeness to the true geometry and convergence of measures.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::{DVec3, Frame};
use mf_ops::mass_properties;
use mf_tess::{TessOptions, mesh_stats};
use mf_topo::Body;
use proptest::prelude::*;

/// Room for rounding to `f32` at the sizes used here.
const ROUNDING: f64 = 3e-5;

fn within(body: &Body, chord: f64) {
    let m = mesh(body, &options(chord));
    let worst = deviation(&m, body);
    assert!(
        worst <= chord + ROUNDING,
        "deviation {worst} for chord {chord}"
    );
}

fn fixed(kind: usize) {
    let body = primitive(
        kind,
        frame([3.0, -4.0, 5.0], [0.1, 0.5, -0.3, 0.8]),
        10.0,
        0.45,
        0.6,
    );
    for chord in [0.5, 0.05, 0.005] {
        within(&body, chord);
    }
}

#[test]
fn block_accuracy() {
    fixed(0);
}
#[test]
fn cylinder_accuracy() {
    fixed(1);
}
#[test]
fn frustum_accuracy() {
    fixed(2);
}
#[test]
fn full_cone_accuracy() {
    fixed(3);
}
#[test]
fn sphere_accuracy() {
    fixed(4);
}
#[test]
fn torus_accuracy() {
    fixed(5);
}
#[test]
fn prism_accuracy() {
    fixed(8);
}

#[test]
fn holed_plate_accuracy() {
    let body = round_holed(Frame::world(), DVec3::new(12.0, 9.0, 4.0), 3.0);
    for chord in [0.3, 0.01] {
        within(&body, chord);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn random_accuracy(
        kind in 1..6usize,
        s in 1.0f64..30.0,
        a in 0.02f64..0.98,
        b in 0.02f64..0.98,
        chord in 0.02f64..1.0,
    ) {
        within(&primitive(kind, Frame::world(), s, a, b), chord);
    }
}

/// Volume and area errors fall at each step and end below `1e-4`.
fn converges(name: &str, body: &Body) {
    let exact = mass_properties(body, 1e-9).unwrap();
    let mut last = (f64::INFINITY, f64::INFINITY);
    for chord in [0.08, 0.008, 0.0006] {
        let o = TessOptions {
            angle_tol: 1.0,
            max_points_per_face: 2_000_000,
            ..options(chord)
        };
        let s = mesh_stats(&mesh(body, &o));
        assert!(s.is_watertight() && s.is_oriented());
        let error = (
            (s.volume - exact.volume).abs() / exact.volume,
            (s.area - exact.area).abs() / exact.area,
        );
        println!(
            "{name} chord {chord}: volume {:.2e} area {:.2e}",
            error.0, error.1
        );
        assert!(
            error.0 <= last.0 + 1e-7 && error.1 <= last.1 + 1e-7,
            "{error:?} after {last:?}"
        );
        last = error;
    }
    assert!(last.0 < 1e-4 && last.1 < 1e-4, "{last:?}");
}

#[test]
fn block_converges() {
    converges("block", &primitive(0, Frame::world(), 10.0, 0.4, 0.5));
}
#[test]
fn cylinder_converges() {
    converges("cylinder", &primitive(1, Frame::world(), 10.0, 0.4, 0.5));
}
#[test]
fn frustum_converges() {
    converges("frustum", &primitive(2, Frame::world(), 10.0, 0.4, 0.5));
}
#[test]
fn full_cone_converges() {
    converges("cone", &primitive(3, Frame::world(), 10.0, 0.6, 0.8));
}
#[test]
fn sphere_converges() {
    converges("sphere", &primitive(4, Frame::world(), 10.0, 0.6, 0.5));
}
#[test]
fn torus_converges() {
    converges("torus", &primitive(5, Frame::world(), 8.0, 0.4, 0.6));
}
#[test]
fn prism_converges() {
    converges("prism", &primitive(8, Frame::world(), 10.0, 0.4, 0.5));
}
#[test]
fn round_holed_converges() {
    converges(
        "round hole",
        &round_holed(Frame::world(), DVec3::new(20.0, 18.0, 6.0), 7.0),
    );
}
