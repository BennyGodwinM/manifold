//! Cases realistic parts hit: tangent and flush cylinders, equal crossing
//! cylinders, spheres on edges and crossing holes. Volumes are by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::PI;

use boolean_common::*;
use mf_math::DVec3;
use mf_ops::{BooleanOptions, OpsError, intersect, mass_properties, subtract, union};
use mf_topo::Body;

type Operation = fn(&Body, &Body, &mf_math::Tol, &BooleanOptions) -> Result<Body, OpsError>;

fn volume(what: &str, op: Operation, a: &Body, b: &Body, expected: f64) -> Body {
    let r = run(op, a, b);
    let v = mass_properties(&r, 1e-11).unwrap().volume;
    println!("{what}: volume {v} (expected {expected})");
    assert!((v - expected).abs() <= 1e-9 * expected, "{what}: {v}");
    r
}

fn refused(op: Operation, a: &Body, b: &Body, says: &str) {
    match op(a, b, &tol(), &BooleanOptions::default()) {
        Ok(_) => panic!("accepted"),
        Err(e) => assert!(e.to_string().contains(says), "{e}"),
    }
}

fn plate() -> Body {
    block([0.0; 3], [20.0, 20.0, 10.0])
}

#[test]
fn a_hole_touching_a_side_wall_is_refused_plainly() {
    // Through and blind: a wall of no thickness is left.
    for (from, height) in [(-5.0, 20.0), (5.0, 5.0)] {
        let tool = cyl_z([3.0, 10.0, from], 3.0, height);
        refused(subtract, &plate(), &tool, "zero thickness");
    }
}

#[test]
fn flush_cylinder_ends() {
    let boss = 45.0 * PI;
    // Ending in the top face from inside, standing on it, and right through.
    let inside = cyl_z([10.0, 10.0, 5.0], 3.0, 5.0);
    volume("flush union", union, &plate(), &inside, 4000.0);
    volume("flush pocket", subtract, &plate(), &inside, 4000.0 - boss);
    let on = cyl_z([10.0, 10.0, 10.0], 3.0, 5.0);
    volume("boss", union, &plate(), &on, 4000.0 + boss);
    volume("boss subtract", subtract, &plate(), &on, 4000.0);
    let through = cyl_z([10.0, 10.0, 0.0], 3.0, 10.0);
    volume("through", subtract, &plate(), &through, 4000.0 - 90.0 * PI);
}

#[test]
fn a_boss_tangent_to_an_edge_line() {
    // Its side touches the line of the top face's edge, from inside and out.
    for x in [3.0, -3.0] {
        let boss = cyl_z([x, 10.0, 10.0], 3.0, 5.0);
        volume("tangent boss", union, &plate(), &boss, 4000.0 + 45.0 * PI);
        volume("tangent boss cut", subtract, &plate(), &boss, 4000.0);
    }
}

fn splitting() -> BooleanOptions {
    BooleanOptions {
        split_touching_lumps: true,
        ..BooleanOptions::default()
    }
}

/// `op` with lumps that touch at points kept, checked like [`volume`].
fn in_lumps(what: &str, op: Operation, a: &Body, b: &Body, expected: f64) {
    let r = op(a, b, &tol(), &splitting()).unwrap();
    assert!(r.check(&tol()).is_empty());
    let v = mass_properties(&r, 1e-11).unwrap().volume;
    println!("{what}: volume {v} (expected {expected})");
    assert!((v - expected).abs() <= 1e-9 * expected, "{what}: {v}");
    assert_eq!(r.shell_ids().len(), 2);
}

#[test]
fn equal_crossing_cylinders() {
    let a = cyl([-10.0, 0.0, 0.0], DVec3::X, 3.0, 20.0);
    let b = cyl_z([0.0, 0.0, -10.0], 3.0, 20.0);
    let (one, common) = (180.0 * PI, 16.0 * 27.0 / 3.0);
    volume("steinmetz", intersect, &a, &b, common);
    volume("steinmetz union", union, &a, &b, 2.0 * one - common);
    // Two halves that touch at two points: refused unless asked for.
    refused(subtract, &a, &b, "NonManifoldVertex");
    in_lumps("steinmetz cut", subtract, &a, &b, one - common);
}

#[test]
fn equal_cylinders_crossing_at_a_slant() {
    let (sin, cos) = (PI / 3.0).sin_cos();
    let axis = DVec3::new(sin, 0.0, cos);
    let a = cyl([0.0, 0.0, -20.0], DVec3::Z, 3.0, 40.0);
    let b = cyl((-20.0 * axis).to_array(), axis, 3.0, 40.0);
    let common = 16.0 * 27.0 / (3.0 * sin);
    volume("slant common", intersect, &a, &b, common);
    volume("slant union", union, &a, &b, 720.0 * PI - common);
}

#[test]
fn a_sphere_centred_on_an_edge() {
    let ball = sphere([0.0, 0.0, 5.0], 3.0);
    let whole = 36.0 * PI;
    volume("edge union", union, &plate(), &ball, 4000.0 + 0.75 * whole);
    volume("edge cut", subtract, &plate(), &ball, 4000.0 - 0.25 * whole);
    volume("edge common", intersect, &plate(), &ball, 0.25 * whole);
}

/// The volume common to two cylinders of radii `a <= b` crossing at right
/// angles: `4 ∫ sqrt(a² - y²) sqrt(b² - y²) dy` over `[-a, a]`, with
/// `y = a sin θ` by the midpoint rule, which converges very fast here.
fn common(a: f64, b: f64) -> f64 {
    let n = 4000;
    let h = PI / f64::from(n);
    (0..n)
        .map(|i| {
            let t = -PI / 2.0 + (f64::from(i) + 0.5) * h;
            4.0 * (a * t.cos()).powi(2) * (b * b - (a * t.sin()).powi(2)).sqrt() * h
        })
        .sum()
}

/// The plate with a hole of radius 3 along x.
fn drilled() -> Body {
    run(
        subtract,
        &plate(),
        &cyl([-1.0, 10.0, 5.0], DVec3::X, 3.0, 22.0),
    )
}

#[test]
fn a_hole_through_a_hole() {
    let first = 4000.0 - 180.0 * PI;
    for r in [2.0, 4.0] {
        let drill = cyl_z([10.0, 10.0, -1.0], r, 12.0);
        // What the second drill takes that the first had not.
        let taken = 10.0 * PI * r * r - common(f64::min(r, 3.0), f64::max(r, 3.0));
        volume("crossed holes", subtract, &drilled(), &drill, first - taken);
    }
    let drill = cyl_z([10.0, 10.0, -1.0], 3.0, 12.0);
    let taken = 90.0 * PI - 144.0;
    volume("equal holes", subtract, &drilled(), &drill, first - taken);
    // The core of the drill: two plugs that touch at two points.
    refused(intersect, &drilled(), &drill, "NonManifoldVertex");
    in_lumps("equal plugs", intersect, &drilled(), &drill, taken);
}

#[test]
fn filling_an_equal_crossing_hole_is_refused() {
    let drill = cyl_z([10.0, 10.0, -1.0], 3.0, 12.0);
    refused(union, &drilled(), &drill, "NonManifoldVertex");
}

#[test]
#[ignore = "declined: union of a block holed along x with an equal cylinder along z. What is \
            left of the hole is two cavities' walls meeting at two points of one shell, which \
            is not manifold"]
fn a_peg_in_an_equal_crossing_hole() {
    let drill = cyl_z([10.0, 10.0, -1.0], 3.0, 12.0);
    let expected = 4000.0 - 180.0 * PI + 108.0 * PI - (90.0 * PI - 144.0);
    volume("peg", union, &drilled(), &drill, expected);
}
