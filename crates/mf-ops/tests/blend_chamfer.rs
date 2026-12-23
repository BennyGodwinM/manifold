//! Chamfers, error messages and sequences of operations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod blend_common;

use std::f64::consts::{PI, SQRT_2};

use blend_common::*;
use mf_math::{DVec2, DVec3, Frame};
use mf_ops::{
    BooleanOptions, ChamferSpec, OpsError, chamfer_edges, fillet_edges, primitives, subtract,
};
use mf_topo::{Body, EdgeId, Role};

#[test]
fn box_edge_with_one_distance() {
    let b = box_body();
    let out = chamfer(
        &b,
        &[edge_at(&b, [40.0, 30.0, 10.0])],
        ChamferSpec::Distance(4.0),
    );
    assert_eq!(out.face_ids().len(), 7);
    let volume = 24_000.0 - 8.0 * 20.0;
    let area = 5200.0 - 2.0 * 8.0 - 2.0 * 80.0 + 4.0 * SQRT_2 * 20.0;
    close("distance", &out, volume, area);
    let named = out
        .face_ids()
        .filter(|&f| out.face(f).unwrap().name.unwrap().origin.role == Role::CHAMFER)
        .count();
    assert_eq!(named, 1);
    all_named(&out);
}

#[test]
fn box_edge_with_two_distances() {
    let b = box_body();
    let edge = edge_at(&b, [40.0, 30.0, 10.0]);
    let out = chamfer(&b, &[edge], ChamferSpec::TwoDistances(3.0, 5.0));
    let area = 5200.0 - 2.0 * 7.5 - 8.0 * 20.0 + 34.0_f64.sqrt() * 20.0;
    close("two distances", &out, 24_000.0 - 7.5 * 20.0, area);
    // The faces at the edge are +x (element 1) and +y (element 3): the first
    // distance goes on +x, which loses 3 of its width 30.
    let width = |element: u64| {
        let f = out
            .face_ids()
            .find(|&f| {
                let n = out.face(f).unwrap().name.unwrap();
                n.origin.role == Role::Primitive && n.origin.element == element
            })
            .unwrap();
        mf_ops::face_area(&out, f, 1e-10).unwrap() / 20.0
    };
    assert!((width(1) - 27.0).abs() < 1e-9, "{}", width(1));
    assert!((width(3) - 35.0).abs() < 1e-9, "{}", width(3));
}

#[test]
fn box_edge_with_distance_and_angle() {
    let b = box_body();
    let angle = PI / 6.0;
    let out = chamfer(
        &b,
        &[edge_at(&b, [40.0, 30.0, 10.0])],
        ChamferSpec::DistanceAngle(4.0, angle),
    );
    let other = 4.0 * angle.tan();
    let volume = 24_000.0 - 0.5 * 4.0 * other * 20.0;
    let slant = 4.0_f64.hypot(other);
    let area = 5200.0 - 4.0 * other - (4.0 + other) * 20.0 + slant * 20.0;
    close("distance and angle", &out, volume, area);
}

#[test]
fn cylinder_top_rim() {
    let (r, h, d) = (10.0, 30.0, 3.0);
    let b = primitives::cylinder(at([0.0; 3]), r, h, &tol()).unwrap();
    let out = chamfer(
        &b,
        &[circle_at(&b, [0.0, 0.0, h], r)],
        ChamferSpec::Distance(d),
    );
    // Pappus: a right triangle of legs d, centroid d / 3 inside the rim.
    let volume = PI * r * r * h - 2.0 * PI * (r - d / 3.0) * d * d / 2.0;
    let area = 2.0 * PI * r * (h + r) - 2.0 * PI * r * d - PI * (r * r - (r - d) * (r - d))
        + PI * (2.0 * r - d) * d * SQRT_2;
    close("cone", &out, volume, area);
}

#[test]
fn all_twelve_box_edges() {
    let b = box_body();
    let d = 2.0;
    let out = chamfer(&b, &box_edges(&b), ChamferSpec::Distance(d));
    assert_eq!(out.face_ids().len(), 26);
    // Each corner cube keeps what lies beyond x + y + z = 2d (d^3 / 6); each
    // edge loses a triangular prism between the corner cubes.
    let (x, y, z) = (40.0 - 2.0 * d, 30.0 - 2.0 * d, 20.0 - 2.0 * d);
    let volume = 24_000.0 - 8.0 * 5.0 / 6.0 * d.powi(3) - 4.0 * (x + y + z) * d * d / 2.0;
    let area = 2.0 * (x * y + y * z + x * z)
        + 4.0 * d * SQRT_2 * (x + y + z)
        + 8.0 * 3.0_f64.sqrt() / 2.0 * d * d;
    close("twelve chamfers", &out, volume, area);
    all_named(&out);
}

#[test]
fn chamfer_round_a_tangent_chain() {
    let b = rounded_prism(40.0, 30.0, 8.0, 10.0);
    let d = 2.0;
    let out = chamfer(
        &b,
        &[edge_at(&b, [20.0, 0.0, 10.0])],
        ChamferSpec::Distance(d),
    );
    let straight = 2.0 * 24.0 + 2.0 * 14.0;
    let section = 1200.0 - (4.0 - PI) * 64.0;
    let ring = 2.0 * PI * (8.0 - d / 3.0) * d * d / 2.0;
    close_to(
        "chamfer chain",
        &out,
        section * 10.0 - straight * d * d / 2.0 - ring,
        None,
        1e-9,
    );
}

fn message(r: Result<Body, OpsError>, wanted: &str) {
    let e = r.expect_err("should fail").to_string();
    println!("{e}");
    assert!(e.contains(wanted), "`{e}` does not mention `{wanted}`");
}

fn try_fillet(b: &Body, edges: &[EdgeId], r: f64) -> Result<Body, OpsError> {
    fillet_edges(b, edges, r, &tol(), &options())
}

#[test]
fn radius_too_large() {
    let b = box_body();
    let upright = edge_at(&b, [40.0, 30.0, 10.0]);
    message(try_fillet(&b, &[upright], 35.0), "too large");
    message(
        chamfer_edges(
            &b,
            &[upright],
            ChamferSpec::Distance(45.0),
            &tol(),
            &options(),
        ),
        "too large",
    );
    message(try_fillet(&b, &box_edges(&b), 12.0), "too large");
    // Across a hole near the edge.
    let hole = primitives::cylinder(at([37.0, 27.0, -1.0]), 1.0, 22.0, &tol()).unwrap();
    let holed = subtract(&b, &hole, &tol(), &BooleanOptions::default()).unwrap();
    let upright = edge_at(&holed, [40.0, 30.0, 10.0]);
    message(try_fillet(&holed, &[upright], 20.0), "too large");
    // A cavity that no face of the edge touches.
    let cavity = primitives::sphere(at([38.5, 28.5, 10.0]), 0.5, &tol()).unwrap();
    let hollow = subtract(&b, &cavity, &tol(), &BooleanOptions::default()).unwrap();
    let upright = edge_at(&hollow, [40.0, 30.0, 10.0]);
    message(try_fillet(&hollow, &[upright], 10.0), "cut through");
    // A concave face of smaller radius than the ball.
    let block = primitives::block(at([0.0; 3]), 40.0, 40.0, 20.0, &tol()).unwrap();
    let drill = primitives::cylinder(at([20.0, 20.0, 10.0]), 3.0, 20.0, &tol()).unwrap();
    let blind = subtract(&block, &drill, &tol(), &BooleanOptions::default()).unwrap();
    let floor = circle_at(&blind, [20.0, 20.0, 10.0], 3.0);
    message(try_fillet(&blind, &[floor], 4.0), "curvature radius 3");
}

#[test]
fn bad_inputs() {
    let b = box_body();
    let edge = edge_at(&b, [40.0, 30.0, 10.0]);
    message(try_fillet(&b, &[edge], 0.0), "radius must be positive");
    message(try_fillet(&b, &[edge], -2.0), "radius must be positive");
    message(
        try_fillet(&b, &[EdgeId(99)], 2.0),
        "not an edge of the body",
    );
    message(try_fillet(&b, &[], 2.0), "no edge");
    let cyl = primitives::cylinder(at([0.0; 3]), 5.0, 10.0, &tol()).unwrap();
    let seam = edge_at(&cyl, [5.0, 0.0, 5.0]);
    message(try_fillet(&cyl, &[seam], 1.0), "seam");
}

#[test]
fn mixed_convexity_at_a_vertex() {
    let l = [
        DVec2::ZERO,
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 10.0),
        DVec2::new(10.0, 10.0),
        DVec2::new(10.0, 30.0),
        DVec2::new(0.0, 30.0),
    ];
    let b = primitives::prism(at([0.0; 3]), &l, 20.0, &tol()).unwrap();
    let edges = [[10.0, 10.0, 10.0], [25.0, 10.0, 20.0]].map(|p| edge_at(&b, p));
    message(try_fillet(&b, &edges, 2.0), "mixed convexity");
}

#[test]
fn unsupported_surface_pair() {
    // A cylinder cut off on the slant: the rim is an ellipse.
    let cyl = primitives::cylinder(at([0.0; 3]), 5.0, 20.0, &tol()).unwrap();
    let z = DVec3::new(0.3, 0.0, 1.0).normalize();
    let frame = Frame::from_origin_zx(DVec3::new(0.0, 0.0, 10.0), z, DVec3::Y, &tol()).unwrap();
    let frame = Frame {
        origin: frame.origin - frame.x * 20.0 - frame.y * 20.0,
        ..frame
    };
    let knife = primitives::block(frame, 40.0, 40.0, 40.0, &tol()).unwrap();
    let b = subtract(&cyl, &knife, &tol(), &BooleanOptions::default()).unwrap();
    let rim = b
        .edge_ids()
        .find(|&e| matches!(b.edge(e).unwrap().curve, mf_geom::Curve3::Ellipse(_)))
        .unwrap();
    message(try_fillet(&b, &[rim], 1.0), "not supported");
}

/// A radius above half the rim radius needs a self-intersecting torus.
#[test]
#[ignore = "not supported: end fillet with radius at least half the rim radius"]
fn large_radius_on_a_rim() {
    let b = primitives::cylinder(at([0.0; 3]), 5.0, 10.0, &tol()).unwrap();
    let out = fillet(&b, &[circle_at(&b, [0.0, 0.0, 10.0], 5.0)], 3.0);
    let volume = PI * 250.0 - ring_corner(5.0, 3.0, -1.0);
    close_to("large radius", &out, volume, None, 1e-9);
}

#[test]
fn fillet_chamfer_hole_and_rim() {
    let b = box_body();
    let first = fillet(&b, &[edge_at(&b, [40.0, 30.0, 10.0])], 5.0);
    let mut volume = 24_000.0 - (1.0 - PI / 4.0) * 25.0 * 20.0;
    close_to("step 1", &first, volume, None, 1e-9);

    let upright = edge_at(&first, [0.0, 0.0, 10.0]);
    let second = chamfer(&first, &[upright], ChamferSpec::Distance(4.0));
    volume -= 8.0 * 20.0;
    close_to("step 2", &second, volume, None, 1e-9);

    let hole = primitives::cylinder(at([20.0, 15.0, -5.0]), 5.0, 30.0, &tol()).unwrap();
    let third = subtract(&second, &hole, &tol(), &BooleanOptions::default()).unwrap();
    assert!(third.check(&tol()).is_empty());
    volume -= PI * 25.0 * 20.0;
    close_to("step 3", &third, volume, None, 1e-9);

    let rim = circle_at(&third, [20.0, 15.0, 20.0], 5.0);
    let fourth = fillet(&third, &[rim], 2.0);
    volume -= ring_corner(5.0, 2.0, 1.0);
    close_to("step 4", &fourth, volume, None, 1e-9);
    all_named(&fourth);
}
