//! Revolution against Pappus' theorems.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sweep_common;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mf_geom::Surface;
use mf_math::DVec2;
use mf_ops::sweep::{Profile, ProfileCurve, revolve};
use mf_topo::{Body, Role};
use sweep_common::*;

const ANGLES: [(f64, f64); 4] = [
    (0.0, TAU),
    (0.0, FRAC_PI_2),
    (-1.0, 3.0 * FRAC_PI_2),
    (2.5, 0.3),
];

fn all_angles(p: &Profile) -> Vec<Body> {
    ANGLES
        .iter()
        .map(|&(start, angle)| {
            let (body, ..) = check_turn(p, start, angle);
            let caps = usize::from(angle < TAU);
            assert_eq!(count(&body, Role::StartCap), caps);
            assert_eq!(count(&body, Role::EndCap), caps);
            body
        })
        .collect()
}

fn has(b: &Body, want: fn(&Surface) -> bool) -> bool {
    b.face_ids().any(|f| want(&b.face(f).unwrap().surface))
}

fn single(outer: Vec<ProfileCurve>) -> Profile {
    Profile {
        outer,
        holes: Vec::new(),
    }
}

#[test]
fn tube_cylinder_and_cone() {
    let tube = all_angles(&polygon(&rect(2.0, 0.0, 5.0, 4.0)));
    assert_eq!(tube[0].face_ids().len(), 4);
    let cyl = all_angles(&polygon(&rect(0.0, -1.0, 3.0, 4.0)));
    assert_eq!(cyl[0].face_ids().len(), 3);
    let cone = all_angles(&polygon(&[v(0.0, 0.0), v(3.0, 0.0), v(0.0, 4.0)]));
    assert!(has(&cone[0], |s| matches!(s, Surface::Cone(_))));
    let inverted = all_angles(&polygon(&[v(0.0, 0.0), v(3.0, 4.0), v(0.0, 4.0)]));
    assert!(has(&inverted[0], |s| matches!(s, Surface::Cone(_))));
    let (_, got, want) = check_turn(&polygon(&[v(0.0, 0.0), v(3.0, 0.0), v(0.0, 4.0)]), 0.0, TAU);
    close("cone", want, PI * 9.0 * 4.0 / 3.0, 1e-10);
    println!("cone: {got} vs {want}: {:e}", (got - want) / want);
}

#[test]
fn sphere_with_poles() {
    let half = single(vec![
        arc(v(0.0, 1.0), 3.0, -FRAC_PI_2, FRAC_PI_2, 1),
        ProfileCurve::segment(v(0.0, 4.0), v(0.0, -2.0), 2).unwrap(),
    ]);
    let bodies = all_angles(&half);
    assert!(has(&bodies[0], |s| matches!(s, Surface::Sphere(_))));
    assert_eq!(bodies[0].face_ids().len(), 1);
    let (_, got, _) = check_turn(&half, 0.0, TAU);
    close("sphere", got, 4.0 / 3.0 * PI * 27.0, 1e-10);
    // Clockwise input, so the arc comes reversed.
    let backwards = single(vec![
        arc(v(0.0, 1.0), 3.0, FRAC_PI_2, -FRAC_PI_2, 1),
        ProfileCurve::segment(v(0.0, -2.0), v(0.0, 4.0), 2).unwrap(),
    ]);
    all_angles(&backwards);
}

#[test]
fn torus_and_hollow_ring() {
    let disc = single(circle(v(5.0, 1.0), 2.0, 1));
    let bodies = all_angles(&disc);
    assert!(has(&bodies[0], |s| matches!(s, Surface::Torus(_))));
    let (_, got, _) = check_turn(&disc, 0.0, TAU);
    close("torus", got, TAU * 5.0 * PI * 4.0, 1e-10);
    let mut ring = disc;
    ring.holes.push(circle(v(5.0, 1.0), 1.0, 2));
    let bodies = all_angles(&ring);
    assert_eq!(bodies[0].shell_ids().len(), 2);

    let mut square = polygon(&rect(2.0, 0.0, 6.0, 4.0));
    square.holes.push(chain(&rect(3.0, 1.0, 5.0, 3.0), 10));
    all_angles(&square);
}

#[test]
fn stepped_shaft_with_fillet() {
    // Radius 5 up to z = 4, a concave fillet of radius 1, then radius 3, and a
    // rounded end.
    let p = single(vec![
        ProfileCurve::segment(v(0.0, 0.0), v(5.0, 0.0), 1).unwrap(),
        ProfileCurve::segment(v(5.0, 0.0), v(5.0, 4.0), 2).unwrap(),
        ProfileCurve::segment(v(5.0, 4.0), v(4.0, 4.0), 3).unwrap(),
        arc(v(4.0, 5.0), 1.0, -FRAC_PI_2, -PI, 4),
        ProfileCurve::segment(v(3.0, 5.0), v(3.0, 8.0), 5).unwrap(),
        arc(v(2.0, 8.0), 1.0, 0.0, FRAC_PI_2, 6),
        ProfileCurve::segment(v(2.0, 9.0), v(0.0, 9.0), 7).unwrap(),
        ProfileCurve::segment(v(0.0, 9.0), v(0.0, 0.0), 8).unwrap(),
    ]);
    let bodies = all_angles(&p);
    assert_eq!(count(&bodies[0], Role::Side), 7);
}

#[test]
fn ellipses_splines_and_spindle_arcs() {
    let ring = single(ellipse(v(6.0, 0.0), 2.0, 1.0, 0.5, 1));
    let bodies = all_angles(&ring);
    assert!(has(&bodies[0], |s| matches!(s, Surface::Nurbs(_))));
    let blob = single(spline(v(7.0, 2.0), 3.0, 1));
    all_angles(&blob);
    let (_, got, want) = check_turn(&blob, 0.0, TAU);
    println!("spline ring: {got} vs {want}: {:e}", (got - want) / want);

    // Half an ellipsoid: a NURBS face with poles.
    let e = mf_geom::Ellipse2::new(DVec2::ZERO, DVec2::X, 3.0, 2.0, false).unwrap();
    let dome = single(vec![
        ProfileCurve::new(
            mf_geom::Curve2::Ellipse(e),
            mf_math::Interval::new(-FRAC_PI_2, FRAC_PI_2),
            1,
        ),
        ProfileCurve::segment(v(0.0, 2.0), v(0.0, -2.0), 2).unwrap(),
    ]);
    all_angles(&dome);
    // An arc whose centre is nearer the axis than its radius: no torus.
    let apple = single(vec![
        arc(v(1.0, 0.0), 2.0, -2.0 * PI / 3.0, 2.0 * PI / 3.0, 1),
        ProfileCurve::segment(v(0.0, 3f64.sqrt()), v(0.0, -(3f64.sqrt())), 2).unwrap(),
    ]);
    all_angles(&apple);
}

#[test]
fn cavity_from_two_touches_of_the_axis() {
    let u = [
        (0., 0.),
        (4., 0.),
        (4., 6.),
        (0., 6.),
        (0., 4.),
        (2., 4.),
        (2., 2.),
        (0., 2.),
    ];
    let u: Vec<_> = u.iter().map(|&(x, y)| v(x, y)).collect();
    let bodies = all_angles(&polygon(&u));
    assert_eq!(bodies[0].shell_ids().len(), 2);
}

#[test]
fn other_axes_and_the_left_side() {
    let t = tol();
    let p = polygon(&rect(-5.0, 0.0, -2.0, 4.0));
    let body = revolve(&p, tilted(), DVec2::ZERO, DVec2::Y, 0.0, TAU, &t).unwrap();
    close("left", mass(&body).volume, PI * 21.0 * 4.0, 1e-9);
    // A slanted axis well away from the profile.
    let square = polygon(&rect(0.0, 0.0, 2.0, 2.0));
    let dir = v(1.0, 1.0);
    let body = revolve(&square, tilted(), v(4.0, 0.0), dir, 0.0, 1.0, &t).unwrap();
    let distance = (v(1.0, 1.0) - v(4.0, 0.0)).perp_dot(dir.normalize()).abs();
    close("slanted", mass(&body).volume, 4.0 * distance, 1e-9);
}

#[test]
fn bad_revolutions_are_errors() {
    let f = tilted();
    let t = tol();
    let reject = |p: &Profile, word: &str| {
        let e = revolve(p, f, DVec2::ZERO, DVec2::Y, 0.0, TAU, &t).unwrap_err();
        assert!(e.to_string().contains(word), "{word}: {e}");
    };
    reject(&polygon(&rect(-1.0, 0.0, 2.0, 1.0)), "cross");
    reject(&single(circle(v(1.0, 0.0), 2.0, 1)), "cross");
    reject(&single(circle(v(2.0, 0.0), 2.0, 1)), "axis");
    reject(
        &polygon(&[v(0.0, 0.0), v(2.0, -1.0), v(2.0, 1.0)]),
        "single point",
    );
    let p = polygon(&rect(1.0, 0.0, 2.0, 1.0));
    for (axis, a, b) in [
        (DVec2::ZERO, 0.0, 1.0),
        (DVec2::Y, 1.0, 1.0),
        (DVec2::Y, 0.0, 7.0),
        (DVec2::Y, 0.0, f64::INFINITY),
    ] {
        assert!(revolve(&p, f, DVec2::ZERO, axis, a, b, &t).is_err());
    }
}
