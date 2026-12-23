//! Boolean operations against closed forms.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::PI;

use boolean_common::*;
use mf_math::DVec3;
use mf_ops::{BooleanOptions, OpsError, intersect, subtract, union};

#[test]
fn block_minus_through_cylinder() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let b = cyl_z([5.0, 5.0, -1.0], 2.0, 7.0);
    let r = run(subtract, &a, &b);
    close(
        "through hole",
        &r,
        500.0 - PI * 4.0 * 5.0,
        400.0 - 8.0 * PI + 20.0 * PI,
    );
    assert_eq!(r.shell_ids().len(), 1);
    assert_eq!(r.shell_genus(r.shell_ids().next().unwrap()), Some(1));
}

#[test]
fn block_minus_blind_cylinder() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let b = cyl_z([5.0, 5.0, 2.0], 2.0, 6.0);
    let r = run(subtract, &a, &b);
    close("blind hole", &r, 500.0 - PI * 4.0 * 3.0, 400.0 + 12.0 * PI);
}

#[test]
fn overlapping_blocks() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = block([5.0, 3.0, 2.0], [10.0, 10.0, 10.0]);
    close("union", &run(union, &a, &b), 1720.0, 938.0);
    close("intersect", &run(intersect, &a, &b), 280.0, 262.0);
    let d = run(subtract, &a, &b);
    close("subtract", &d, 720.0, 600.0 - (35.0 + 40.0 + 56.0) + 131.0);
}

#[test]
fn block_minus_sphere_on_a_corner() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = sphere([0.0; 3], 3.0);
    let r = run(subtract, &a, &b);
    close(
        "corner ball",
        &r,
        1000.0 - PI * 27.0 / 6.0,
        600.0 - 3.0 * PI * 9.0 / 4.0 + PI * 9.0 / 2.0,
    );
}

#[test]
fn sphere_minus_sphere() {
    let (big, small, d) = (5.0f64, 3.0f64, 6.0f64);
    let a = sphere([0.0; 3], big);
    let b = sphere([d, 0.0, 0.0], small);
    let lens = PI
        * (big + small - d).powi(2)
        * (d * d + 2.0 * d * (big + small) - 3.0 * (big - small).powi(2))
        / (12.0 * d);
    let cap = |r: f64, o: f64| (o - d + r) * (o + d - r) / (2.0 * d);
    let (ha, hb) = (cap(big, small), cap(small, big));
    let area = 4.0 * PI * big * big - 2.0 * PI * big * ha + 2.0 * PI * small * hb;
    close(
        "lens removed",
        &run(subtract, &a, &b),
        4.0 / 3.0 * PI * big.powi(3) - lens,
        area,
    );
    close(
        "lens",
        &run(intersect, &a, &b),
        lens,
        2.0 * PI * big * ha + 2.0 * PI * small * hb,
    );
}

/// Simpson's rule on `[a, b]`.
fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let n = 4000;
    let h = (b - a) / f64::from(n);
    let mut s = f(a) + f(b);
    for i in 1..n {
        s += f(a + h * f64::from(i)) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    s * h / 3.0
}

#[test]
fn crossing_cylinders_of_unequal_radius() {
    let (big, small) = (3.0f64, 1.5f64);
    let a = cyl_z([0.0, 0.0, -5.0], big, 10.0);
    let b = cyl([-6.0, 0.0, 0.0], DVec3::X, small, 12.0);
    let chord = |t: f64| (big * big - (small * t.sin()).powi(2)).sqrt();
    let common = 4.0 * small * small * simpson(|t| t.cos().powi(2) * chord(t), -PI / 2.0, PI / 2.0);
    let on_big = 2.0
        * 2.0
        * big
        * simpson(
            |t| small * small * t.cos().powi(2) / chord(t),
            -PI / 2.0,
            PI / 2.0,
        );
    let on_small = 2.0 * small * simpson(chord, 0.0, 2.0 * PI);
    let v = PI * big * big * 10.0 + PI * small * small * 12.0 - common;
    let area = 2.0 * PI * big * 10.0
        + 2.0 * PI * big * big
        + 2.0 * PI * small * 12.0
        + 2.0 * PI * small * small
        - on_big
        - on_small;
    close_to("crossing cylinders", &run(union, &a, &b), v, area, 1e-9);
}

#[test]
fn block_minus_half_sunk_torus() {
    let a = block([-10.0, -10.0, 0.0], [20.0, 20.0, 5.0]);
    let b = torus([0.0, 0.0, 5.0], 5.0, 1.0);
    let r = run(subtract, &a, &b);
    close(
        "torus groove",
        &r,
        2000.0 - PI * PI * 5.0,
        1200.0 - 20.0 * PI + 10.0 * PI * PI,
    );
}

#[test]
fn tool_inside_makes_a_void() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = sphere([5.0, 5.0, 5.0], 2.0);
    let r = run(subtract, &a, &b);
    close("void", &r, 1000.0 - 32.0 / 3.0 * PI, 600.0 + 16.0 * PI);
    assert_eq!(
        r.shell_ids().filter(|&s| r.shell(s).unwrap().void).count(),
        1
    );
    close("inner", &run(intersect, &a, &b), 32.0 / 3.0 * PI, 16.0 * PI);
    close("outer", &run(union, &a, &b), 1000.0, 600.0);
}

#[test]
fn disjoint_bodies() {
    let a = block([0.0; 3], [2.0, 2.0, 2.0]);
    let b = block([5.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let u = run(union, &a, &b);
    close("apart", &u, 9.0, 30.0);
    assert_eq!(u.shell_ids().len(), 2);
    close("unchanged", &run(subtract, &a, &b), 8.0, 24.0);
    let e = intersect(&a, &b, &tol(), &BooleanOptions::default());
    assert!(matches!(e, Err(OpsError::EmptyResult { .. })), "{e:?}");
}

#[test]
fn boss_on_a_plate() {
    let a = block([0.0; 3], [20.0, 20.0, 5.0]);
    let b = block([5.0, 5.0, 5.0], [5.0, 5.0, 5.0]);
    let r = run(union, &a, &b);
    close("boss", &r, 2125.0, 1200.0 + 100.0);
    assert_eq!((r.shell_ids().len(), r.face_ids().len()), (1, 11));
}

#[test]
fn blocks_sharing_a_face() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = block([10.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
    let r = run(union, &a, &b);
    close("stacked", &r, 2000.0, 1000.0);
    assert_eq!((r.shell_ids().len(), r.face_ids().len()), (1, 10));
    let opts = BooleanOptions {
        merge_faces: true,
        ..Default::default()
    };
    let a = a.with_feature(1);
    let merged = union(&a, &b.with_feature(1), &tol(), &opts).unwrap();
    close("merged", &merged, 2000.0, 1000.0);
}

#[test]
fn through_pocket_flush_with_the_floor() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let b = block([3.0, 3.0, 0.0], [3.0, 3.0, 8.0]);
    let r = run(subtract, &a, &b);
    close("flush pocket", &r, 455.0, 400.0 - 18.0 + 60.0);
    assert_eq!(r.shell_genus(r.shell_ids().next().unwrap()), Some(1));
}

#[test]
fn cylinder_standing_on_a_block() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let b = cyl_z([5.0, 5.0, 5.0], 2.0, 3.0);
    let r = run(union, &a, &b);
    close(
        "standing cylinder",
        &r,
        500.0 + 12.0 * PI,
        400.0 + 12.0 * PI,
    );
}

#[test]
fn tool_sharing_a_side_face() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = block([0.0, 2.0, 2.0], [4.0, 3.0, 3.0]);
    close(
        "notch",
        &run(subtract, &a, &b),
        964.0,
        600.0 + 2.0 * 12.0 + 2.0 * 12.0,
    );
    // Two shared faces and an edge.
    let c = block([0.0, 0.0, 2.0], [4.0, 3.0, 3.0]);
    let r = run(subtract, &a, &c);
    close("edge notch", &r, 964.0, 624.0);
    // Sharing five faces: a slab off the end.
    let d = block([6.0, 0.0, 0.0], [4.0, 10.0, 10.0]);
    close("slab", &run(subtract, &a, &d), 600.0, 440.0);
    close("same block", &run(union, &a, &a), 1000.0, 600.0);
    close("same block", &run(intersect, &a, &a), 1000.0, 600.0);
    let e = subtract(&a, &a, &tol(), &BooleanOptions::default());
    assert!(matches!(e, Err(OpsError::EmptyResult { .. })), "{e:?}");
}
