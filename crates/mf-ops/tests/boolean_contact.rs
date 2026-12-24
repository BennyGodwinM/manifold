//! Contacts that do not cross: tangent along a curve or at a point.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::PI;

use boolean_common::*;
use mf_ops::Cause;
use mf_ops::{BooleanOptions, OpsError, intersect, subtract, union};
use mf_topo::Body;

fn empty(a: &Body, b: &Body) {
    let got = intersect(a, b, &tol(), &BooleanOptions::default());
    assert!(matches!(got, Err(OpsError::EmptyResult { .. })), "{got:?}");
}

fn zero_wall(a: &Body, b: &Body) {
    let e = subtract(a, b, &tol(), &BooleanOptions::default()).unwrap_err();
    println!("declined: {e}");
    assert_eq!(Cause::ops(&e).code(), "ops.boolean.zero_wall", "{e}");
}

/// Outside contact: two lumps, the first body unchanged, nothing in common.
fn kissing(a: &Body, b: &Body, va: f64, aa: f64, vb: f64, ab: f64) {
    for (x, y) in [(a, b), (b, a)] {
        let u = run(union, x, y);
        assert_eq!(u.shell_ids().len(), 2);
        close("lumps", &u, va + vb, aa + ab);
        empty(x, y);
        let off = BooleanOptions {
            allow_touching_lumps: false,
            ..Default::default()
        };
        assert!(union(x, y, &tol(), &off).is_err());
    }
    close("first", &run(subtract, a, b), va, aa);
    close("second", &run(subtract, b, a), vb, ab);
}

#[test]
fn sphere_in_a_cylinder_of_the_same_radius() {
    let ball = sphere([0.0; 3], 5.0);
    let tube = cyl_z([0.0, 0.0, -10.0], 5.0, 20.0);
    let (v, a) = (500.0 * PI, 250.0 * PI);
    let (w, s) = (500.0 * PI / 3.0, 100.0 * PI);
    for (x, y) in [(&ball, &tube), (&tube, &ball)] {
        close("union", &run(union, x, y), v, a);
        close("intersect", &run(intersect, x, y), w, s);
    }
    zero_wall(&tube, &ball);
    let got = subtract(&ball, &tube, &tol(), &BooleanOptions::default());
    assert!(matches!(got, Err(OpsError::EmptyResult { .. })), "{got:?}");
}

#[test]
fn cylinder_against_a_wall_from_inside_flush() {
    let cube = block([0.0; 3], [10.0; 3]);
    let pin = cyl_z([2.0, 5.0, 0.0], 2.0, 10.0);
    for (x, y) in [(&cube, &pin), (&pin, &cube)] {
        close("union", &run(union, x, y), 1000.0, 600.0);
        close("intersect", &run(intersect, x, y), 40.0 * PI, 48.0 * PI);
    }
    zero_wall(&cube, &pin);
}

#[test]
fn cylinder_against_a_wall_poking_out_of_the_top() {
    let cube = block([0.0; 3], [10.0; 3]);
    let pin = cyl_z([2.0, 5.0, 0.0], 2.0, 14.0);
    for (x, y) in [(&cube, &pin), (&pin, &cube)] {
        close(
            "union",
            &run(union, x, y),
            1000.0 + 16.0 * PI,
            600.0 + 16.0 * PI,
        );
        close("intersect", &run(intersect, x, y), 40.0 * PI, 48.0 * PI);
    }
    zero_wall(&cube, &pin);
}

#[test]
fn sphere_resting_on_a_cube() {
    let cube = block([0.0; 3], [10.0; 3]);
    let ball = sphere([5.0, 5.0, 11.0], 1.0);
    kissing(&cube, &ball, 1000.0, 600.0, 4.0 * PI / 3.0, 4.0 * PI);
    let off_centre = sphere([3.2, 6.7, 11.0], 1.0);
    kissing(&cube, &off_centre, 1000.0, 600.0, 4.0 * PI / 3.0, 4.0 * PI);
}

#[test]
fn cylinder_lying_on_a_block() {
    let slab = block([0.0; 3], [10.0; 3]);
    let rod = cyl([0.0, 5.0, 12.0], mf_math::DVec3::X, 2.0, 10.0);
    kissing(&slab, &rod, 1000.0, 600.0, 40.0 * PI, 48.0 * PI);
    let short = cyl([2.0, 4.0, 11.0], mf_math::DVec3::X, 1.0, 5.0);
    kissing(&slab, &short, 1000.0, 600.0, 5.0 * PI, 12.0 * PI);
}

#[test]
fn two_spheres_kissing() {
    let a = sphere([0.0; 3], 2.0);
    let b = sphere([3.0, 0.0, 0.0], 1.0);
    let v = |r: f64| 4.0 * PI * r * r * r / 3.0;
    let s = |r: f64| 4.0 * PI * r * r;
    kissing(&a, &b, v(2.0), s(2.0), v(1.0), s(1.0));
}

#[test]
fn sphere_inside_a_sphere_or_cube_touching() {
    let v = |r: f64| 4.0 * PI * r * r * r / 3.0;
    let big = sphere([0.0; 3], 3.0);
    let small = sphere([2.0, 0.0, 0.0], 1.0);
    let cube = block([-1.0, -3.0, -3.0], [8.0, 6.0, 6.0]);
    let resting = sphere([0.0; 3], 1.0);
    for (outer, inner, volume) in [(&big, &small, v(1.0)), (&cube, &resting, v(1.0))] {
        let whole = mf_ops::mass_properties(outer, 1e-11).unwrap();
        close("union", &run(union, outer, inner), whole.volume, whole.area);
        close("intersect", &run(intersect, outer, inner), volume, 4.0 * PI);
        zero_wall(outer, inner);
    }
}
