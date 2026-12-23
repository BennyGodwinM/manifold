//! Curved neighbours, intersection edges and the self-intersection guard.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod offset_common;

use std::f64::consts::{FRAC_PI_6, PI};

use mf_math::{DVec3, Frame};
use mf_ops::{
    BlendOptions, BooleanOptions, fillet_edges, offset_faces, primitives, shell, subtract,
};
use mf_topo::{Body, FaceId};
use offset_common::*;

fn hollow(body: &Body, t: f64) -> Body {
    checked(shell(body, &[], t, &tol(), &options()))
}

fn frame(o: [f64; 3], z: DVec3) -> Frame {
    Frame::from_origin_zx(DVec3::from_array(o), z, DVec3::X, &tol()).unwrap()
}

#[test]
fn closed_shells_of_curved_solids() {
    let s = primitives::sphere(at([0.0; 3]), 5.0, &tol()).unwrap();
    let r = hollow(&s, 1.0);
    close(
        "sphere",
        &r,
        4.0 / 3.0 * PI * (125.0 - 64.0),
        Some(4.0 * PI * 41.0),
    );
    all_named(&r);
    let t = primitives::torus(at([0.0; 3]), 10.0, 3.0, &tol()).unwrap();
    close("torus", &hollow(&t, 1.0), 2.0 * PI * PI * 10.0 * 5.0, None);
    let c = primitives::cone(at([0.0; 3]), 10.0, 0.0, 10.0, &tol()).unwrap();
    let h = 9.0 - 2.0_f64.sqrt();
    close(
        "cone",
        &hollow(&c, 1.0),
        PI / 3.0 * (1000.0 - h * h * h),
        None,
    );
    let f = primitives::cone(at([0.0; 3]), 10.0, 5.0, 10.0, &tol()).unwrap();
    let in_r = |z: f64| 10.0 - 0.5 * z - 1.25_f64.sqrt();
    let frustum = |h: f64, a: f64, b: f64| PI * h / 3.0 * (a * a + a * b + b * b);
    let v = frustum(10.0, 10.0, 5.0) - frustum(8.0, in_r(1.0), in_r(9.0));
    close("frustum", &hollow(&f, 1.0), v, None);
}

#[test]
fn elliptical_edges_are_intersected() {
    // A cylinder cut at 30 degrees, 20 high on its axis.
    let n = DVec3::new(0.0, FRAC_PI_6.sin(), FRAC_PI_6.cos());
    let mut f = frame([0.0, 0.0, 20.0], n);
    f.origin -= f.x * 50.0 + f.y * 50.0;
    let cutter = primitives::block(f, 100.0, 100.0, 50.0, &tol()).unwrap();
    let c = cyl([0.0; 3], 10.0, 40.0);
    let cut = checked(subtract(&c, &cutter, &tol(), &BooleanOptions::default()));
    close("cut", &cut, PI * 100.0 * 20.0, None);
    let side = curved_faces(&cut)[0];
    let grown = checked(offset_faces(&cut, &[(side, 1.0)], &tol(), &options()));
    close("grown", &grown, PI * 121.0 * 20.0, None);
    let inner = 20.0 - 2.0 / FRAC_PI_6.cos() - 2.0;
    close(
        "shelled",
        &hollow(&cut, 2.0),
        PI * (100.0 * 20.0 - 64.0 * inner),
        None,
    );
}

#[test]
fn walls_crossing_inside_the_material_are_refused() {
    // A blind hole from the top and a cross hole 1 mm beside it.
    let tools = [
        cyl([20.0, 15.0, 5.0], 3.0, 20.0),
        primitives::cylinder(frame([26.0, -5.0, 10.0], DVec3::Y), 2.0, 40.0, &tol()).unwrap(),
    ];
    let mut part = box_body();
    for t in &tools {
        part = checked(subtract(&part, t, &tol(), &BooleanOptions::default()));
    }
    let blind = curved_at(&part, [17.0, 15.0, 10.0]);
    refused(
        offset_faces(&part, &[(blind, -1.5)], &tol(), &options()),
        "intersect itself",
    );
    checked(offset_faces(&part, &[(blind, -0.5)], &tol(), &options()));
}

#[test]
fn tangent_faces_must_move_together() {
    let b = box_body();
    let f = checked(fillet_edges(
        &b,
        &[edge_at(&b, [40.0, 30.0, 10.0])],
        6.0,
        &tol(),
        &BlendOptions::default(),
    ));
    let side = plane_face(&f, [1.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    refused(
        offset_faces(&f, &[(side, 2.0)], &tol(), &options()),
        "thickness",
    );
    let other = plane_face(&f, [0.0, 1.0, 0.0], [0.0, 30.0, 0.0]);
    let round: FaceId = curved_faces(&f)[0];
    let all = [(side, 2.0), (round, 2.0), (other, 2.0)];
    let grown = checked(offset_faces(&f, &all, &tol(), &options()));
    let area = 42.0 * 32.0 - (1.0 - PI / 4.0) * 64.0;
    close("grown together", &grown, 20.0 * area, None);
}
