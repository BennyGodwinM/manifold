//! Swept solids tessellate watertight, with the exact volume in the limit.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sweep_common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mf_math::DVec2;
use mf_ops::sweep::{Profile, ProfileCurve, extrude, revolve};
use mf_tess::{TessOptions, mesh_stats, tessellate};
use mf_topo::Body;
use sweep_common::*;

fn solid(label: &str, body: &Body) {
    let exact = mass(body).volume;
    let options = TessOptions {
        chord_tol: 0.005,
        ..TessOptions::default()
    };
    let mesh = tessellate(body, &options).unwrap_or_else(|e| panic!("{label}: {e}"));
    let s = mesh_stats(&mesh);
    assert!(s.is_watertight() && s.is_oriented(), "{label}: {s:?}");
    assert_eq!(s.degenerate_triangles, 0, "{label}: {s:?}");
    assert!(
        (s.volume - exact).abs() < 0.02 * exact,
        "{label}: {} {exact}",
        s.volume
    );
}

fn single(outer: Vec<ProfileCurve>) -> Profile {
    Profile {
        outer,
        holes: Vec::new(),
    }
}

fn profiles() -> Vec<(&'static str, Profile)> {
    let mut holed = polygon(&rect(2.0, 0.0, 12.0, 8.0));
    holed.holes.push(circle(v(5.0, 4.0), 1.5, 10));
    holed.holes.push(chain(&rect(8.0, 2.0, 10.0, 6.0), 20));
    let mut turned_slot = slot(5.0, 2.0);
    for c in &mut turned_slot.outer {
        // Move clear of the axis.
        c.curve = c
            .curve
            .transformed(&mf_math::DAffine2::from_translation(v(6.0, 0.0)), &tol())
            .unwrap();
    }
    vec![
        ("holed", holed),
        ("slot", turned_slot),
        ("disc", single(circle(v(6.0, 1.0), 2.0, 1))),
        ("ellipse", single(ellipse(v(6.0, 0.0), 2.0, 1.0, 0.5, 1))),
        ("spline", single(spline(v(7.0, 2.0), 3.0, 1))),
    ]
}

#[test]
fn extrusions_mesh() {
    let f = tilted();
    let t = tol();
    for (label, p) in profiles() {
        solid(label, &extrude(&p, f, -1.0, 3.0, None, 0.0, &t).unwrap());
        let skew = Some(f.z + f.x * 0.4);
        solid(label, &extrude(&p, f, 0.0, 3.0, skew, 0.0, &t).unwrap());
    }
    let mut p = slot(6.0, 2.0);
    p.holes.push(circle(v(3.0, 0.0), 0.5, 9));
    solid("draft", &extrude(&p, f, 0.0, 3.0, None, 0.15, &t).unwrap());
}

#[test]
fn revolutions_mesh() {
    let f = tilted();
    let t = tol();
    let mut all = profiles();
    all.push((
        "sphere",
        single(vec![
            arc(v(0.0, 1.0), 3.0, -FRAC_PI_2, FRAC_PI_2, 1),
            ProfileCurve::segment(v(0.0, 4.0), v(0.0, -2.0), 2).unwrap(),
        ]),
    ));
    all.push(("cone", polygon(&[v(0.0, 0.0), v(3.0, 0.0), v(0.0, 4.0)])));
    all.push(("cylinder", polygon(&rect(0.0, -1.0, 3.0, 4.0))));
    all.push((
        "apple",
        single(vec![
            arc(v(1.0, 0.0), 2.0, -2.0 * PI / 3.0, 2.0 * PI / 3.0, 1),
            ProfileCurve::segment(v(0.0, 3f64.sqrt()), v(0.0, -(3f64.sqrt())), 2).unwrap(),
        ]),
    ));
    for (label, p) in all {
        for angle in [TAU, FRAC_PI_2, 3.0 * FRAC_PI_2] {
            let body = revolve(&p, f, DVec2::ZERO, DVec2::Y, 0.3, 0.3 + angle, &t).unwrap();
            solid(label, &body);
        }
    }
}

#[test]
fn large_and_small_sweeps_stay_valid() {
    for s in [0.01, 1.0, 1000.0] {
        let p = single(ellipse(v(6.0 * s, 0.0), 2.0 * s, s, 0.5, 1));
        let q = single(spline(v(7.0 * s, 2.0 * s), 3.0 * s, 1));
        for p in [p, q] {
            check_turn(&p, 0.0, TAU);
            check_turn(&p, 1.0, 0.01);
            check_prism(&p, 0.0, s);
        }
    }
}
