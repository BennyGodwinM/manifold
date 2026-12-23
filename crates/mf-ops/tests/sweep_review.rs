//! Independent review cases for the sweeps: volumes and areas derived by hand,
//! separately from the implementation's own tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sweep_common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mf_math::DVec2;
use mf_ops::mass_properties;
use mf_ops::sweep::{Profile, ProfileCurve, extrude, revolve};
use mf_topo::Body;
use sweep_common::{arc, chain, circle, polygon, rect, tilted, tol, v};

fn measure(body: &Body) -> (f64, f64) {
    let defects = body.check(&tol());
    assert!(defects.is_empty(), "{defects:?}");
    let m = mass_properties(body, 1e-10).unwrap();
    (m.volume, m.area)
}

fn close(got: f64, want: f64) {
    assert!(((got - want) / want).abs() < 1e-9, "got {got}, want {want}");
}

#[test]
fn plate_with_a_hole() {
    // 20 x 10 plate, hole of radius 3, from -2 to 5 (height 7).
    let profile = Profile {
        outer: chain(&rect(0.0, 0.0, 20.0, 10.0), 1),
        holes: vec![circle(v(10.0, 5.0), 3.0, 9)],
    };
    let f = tilted();
    let body = extrude(&profile, f, -2.0, 5.0, None, 0.0, &tol()).unwrap();
    let (volume, area) = measure(&body);
    // (200 - 9 pi) * 7; two caps + outer wall 60 * 7 + hole wall 6 pi * 7.
    close(volume, 1400.0 - 63.0 * PI);
    close(area, 2.0 * (200.0 - 9.0 * PI) + 420.0 + 42.0 * PI);
    // Centre of the plate, mid-height (1.5 above the sketch plane).
    let m = mass_properties(&body, 1e-10).unwrap();
    let want = f.origin + f.x * 10.0 + f.y * 5.0 + f.z * 1.5;
    assert!(
        m.centroid.distance(want) < 1e-8,
        "{:?} {want:?}",
        m.centroid
    );
    // Outer wall 4 faces, hole 1, caps 2.
    assert_eq!(body.data().faces.len(), 7);
}

#[test]
fn cone_from_a_right_triangle() {
    // Legs 3 (radius) and 4 (height) about the y axis: slant 5.
    let p = polygon(&[v(0.0, 0.0), v(3.0, 0.0), v(0.0, 4.0)]);
    let body = revolve(&p, tilted(), DVec2::ZERO, DVec2::Y, 0.0, TAU, &tol()).unwrap();
    let (volume, area) = measure(&body);
    close(volume, 12.0 * PI);
    close(area, 9.0 * PI + 15.0 * PI);
}

#[test]
fn torus_from_a_disc() {
    // Disc of radius 2 centred 10 from the axis.
    let p = Profile {
        outer: circle(v(10.0, 0.0), 2.0, 1),
        holes: Vec::new(),
    };
    let body = revolve(&p, tilted(), DVec2::ZERO, DVec2::Y, 0.0, TAU, &tol()).unwrap();
    let (volume, area) = measure(&body);
    close(volume, 2.0 * PI * PI * 10.0 * 4.0);
    close(area, 4.0 * PI * PI * 10.0 * 2.0);
}

#[test]
fn sphere_from_a_half_disc() {
    // Half disc of radius 5 with its diameter on the axis.
    let p = Profile {
        outer: vec![
            arc(DVec2::ZERO, 5.0, -FRAC_PI_2, FRAC_PI_2, 1),
            ProfileCurve::segment(v(0.0, 5.0), v(0.0, -5.0), 2).unwrap(),
        ],
        holes: Vec::new(),
    };
    let body = revolve(&p, tilted(), DVec2::ZERO, DVec2::Y, 0.0, TAU, &tol()).unwrap();
    let (volume, area) = measure(&body);
    close(volume, 500.0 * PI / 3.0);
    close(area, 100.0 * PI);
    // The diameter lies on the axis and makes no face.
    assert_eq!(body.data().faces.len(), 1);
}

#[test]
fn quarter_turn_of_a_square_ring() {
    // 3 x 3 square from radius 2 to 5, turned 90 degrees.
    let p = polygon(&rect(2.0, 0.0, 5.0, 3.0));
    let body = revolve(&p, tilted(), DVec2::ZERO, DVec2::Y, 0.0, FRAC_PI_2, &tol()).unwrap();
    let (volume, area) = measure(&body);
    // Pappus: angle * centroid radius 3.5 * area 9.
    close(volume, FRAC_PI_2 * 3.5 * 9.0);
    // Sides: angle * (3 * 3.5 + 3 * 3.5 + 3 * 2 + 3 * 5); two caps of 9.
    close(area, FRAC_PI_2 * 42.0 + 18.0);
    assert_eq!(body.data().faces.len(), 6);
}
