//! Coincident surfaces and features through edges and corners.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::PI;

use boolean_common::*;
use mf_math::{DVec3, Frame};
use mf_ops::{BooleanOptions, intersect, primitives, subtract, union};
use mf_topo::Body;

/// A cylinder along `z` whose seam is turned by `angle`.
fn turned(origin: [f64; 3], r: f64, h: f64, angle: f64) -> Body {
    let x = DVec3::new(angle.cos(), angle.sin(), 0.0);
    let f = Frame::from_origin_zx(DVec3::from_array(origin), DVec3::Z, x, &tol()).unwrap();
    primitives::cylinder(f, r, h, &tol()).unwrap()
}

#[test]
fn stacked_coaxial_cylinders() {
    for angle in [0.0, 1.0] {
        let a = cyl_z([0.0; 3], 2.0, 3.0);
        let b = turned([0.0, 0.0, 3.0], 2.0, 4.0, angle);
        let r = run(union, &a, &b);
        close("stack", &r, PI * 4.0 * 7.0, 2.0 * PI * 2.0 * 7.0 + 8.0 * PI);
    }
}

#[test]
fn overlapping_coaxial_cylinders() {
    for angle in [0.0, 1.0] {
        let a = cyl_z([0.0; 3], 2.0, 5.0);
        let b = turned([0.0, 0.0, 3.0], 2.0, 5.0, angle);
        close("sum", &run(union, &a, &b), PI * 4.0 * 8.0, 40.0 * PI);
        close("common", &run(intersect, &a, &b), PI * 4.0 * 2.0, 16.0 * PI);
        close("rest", &run(subtract, &a, &b), PI * 4.0 * 3.0, 20.0 * PI);
    }
}

#[test]
fn a_hole_drilled_twice() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let once = run(subtract, &a, &cyl_z([5.0, 5.0, 2.0], 2.0, 4.0));
    let twice = run(subtract, &once, &turned([5.0, 5.0, -1.0], 2.0, 7.0, 2.0));
    close(
        "deeper",
        &twice,
        500.0 - 20.0 * PI,
        400.0 - 8.0 * PI + 20.0 * PI,
    );
}

#[test]
fn hole_on_a_block_edge() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let r = run(subtract, &a, &cyl_z([0.0, 0.0, -1.0], 2.0, 7.0));
    close(
        "quarter",
        &r,
        500.0 - 5.0 * PI,
        400.0 - 2.0 * PI - 20.0 + 5.0 * PI,
    );
}

#[test]
fn boss_flush_with_the_side_of_a_plate() {
    let a = block([0.0; 3], [20.0, 20.0, 5.0]);
    let b = block([0.0, 5.0, 5.0], [5.0, 5.0, 5.0]);
    close("flush", &run(union, &a, &b), 2125.0, 1300.0);
    let c = block([0.0, 0.0, 5.0], [5.0, 5.0, 5.0]);
    close("corner", &run(union, &a, &c), 2125.0, 1300.0);
}

#[test]
fn partly_overlapping_faces() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = block([10.0, 4.0, 3.0], [10.0, 10.0, 10.0]);
    let r = run(union, &a, &b);
    close("offset", &r, 2000.0, 1200.0 - 2.0 * 42.0);
    let c = block([5.0, 5.0, 0.0], [10.0, 10.0, 10.0]);
    close("shifted", &run(union, &a, &c), 1750.0, 950.0);
    close("shifted common", &run(intersect, &a, &c), 250.0, 250.0);
}

#[test]
fn identical_spheres_in_turned_frames() {
    let a = sphere([0.0; 3], 3.0);
    let f = Frame::from_origin_zx(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).unwrap();
    let b = primitives::sphere(f, 3.0, &tol()).unwrap();
    let v = 36.0 * PI;
    close("sphere", &run(union, &a, &b), v, 36.0 * PI);
}

#[test]
fn touching_along_an_edge_or_at_a_corner_keeps_lumps_or_declines() {
    let a = block([0.0; 3], [2.0, 2.0, 2.0]);
    for origin in [[2.0, 2.0, 0.0], [2.0, 2.0, 2.0]] {
        let b = block(origin, [2.0, 2.0, 2.0]);
        let opts = BooleanOptions {
            allow_touching_lumps: false,
            ..Default::default()
        };
        assert_eq!(run(union, &a, &b).shell_ids().len(), 2);
        let e = union(&a, &b, &tol(), &opts).unwrap_err();
        println!("{e}");
        close("apart", &run(subtract, &a, &b), 8.0, 24.0);
    }
}

#[test]
fn merged_faces() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]).with_feature(1);
    let b = block([10.0, 0.0, 0.0], [10.0, 10.0, 10.0]).with_feature(1);
    let opts = BooleanOptions {
        merge_faces: true,
        ..Default::default()
    };
    let r = union(&a, &b, &tol(), &opts).unwrap();
    close("merged", &r, 2000.0, 1000.0);
    assert_eq!(r.face_ids().len(), 6);
}

/// Results must be usable: tessellated watertight, and as operands again, also
/// when their edges are traced curves.
#[test]
fn results_tessellate_and_take_further_operations() {
    let a = cyl_z([0.0, 0.0, -5.0], 3.0, 10.0);
    let b = cyl([-6.0, 0.0, 0.0], DVec3::X, 1.5, 12.0);
    let cross = run(union, &a, &b);
    let drilled = run(
        subtract,
        &cross,
        &cyl([0.0, -6.0, 2.8], DVec3::Y, 1.0, 12.0),
    );
    let cut = run(
        subtract,
        &drilled,
        &block([1.2, -10.0, -10.0], [20.0, 20.0, 20.0]),
    );
    let ball = run(union, &cut, &sphere([0.0, 0.0, 5.0], 2.0));
    for (name, body) in [
        ("cross", cross),
        ("drilled", drilled),
        ("cut", cut),
        ("ball", ball),
    ] {
        let mesh = mf_tess::tessellate(&body, &mf_tess::TessOptions::default())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let s = mf_tess::mesh_stats(&mesh);
        assert!(s.is_watertight() && s.is_oriented(), "{name}: {s:?}");
    }
}
