//! Draft against closed-form answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod offset_common;

use std::f64::consts::{FRAC_PI_2, PI};

use mf_math::{DVec3, Frame};
use mf_ops::{
    BlendOptions, BooleanOptions, NeutralPlane, draft_faces, fillet_edges, primitives, subtract,
};
use mf_topo::{Body, FaceId};
use offset_common::*;

fn neutral(z: f64) -> NeutralPlane {
    NeutralPlane::new(at([0.0, 0.0, z]))
}

fn drafted(body: &Body, faces: &[FaceId], z: f64, degrees: f64) -> Body {
    let angle = degrees.to_radians();
    checked(draft_faces(
        body,
        faces,
        DVec3::Z,
        neutral(z),
        angle,
        &tol(),
        &options(),
    ))
}

/// Prismatoid formula: h / 6 (A0 + 4 Am + A1), exact for these solids.
fn prismatoid(h: f64, area: impl Fn(f64) -> f64) -> f64 {
    h / 6.0 * (area(0.0) + 4.0 * area(h / 2.0) + area(h))
}

#[test]
fn draft_box_sides() {
    let b = box_body();
    let sides = upright_planes(&b);
    assert_eq!(sides.len(), 4);
    for (degrees, neutral_z) in [(5.0, 0.0), (-5.0, 0.0), (5.0, 10.0)] {
        let r = drafted(&b, &sides, neutral_z, degrees);
        let t = f64::to_radians(degrees).tan();
        let size = |z: f64| {
            let cut = 2.0 * (z - neutral_z) * t;
            (40.0 - cut, 30.0 - cut)
        };
        let v = prismatoid(20.0, |z| size(z).0 * size(z).1);
        let slant = 20.0 / f64::to_radians(degrees).cos();
        let ((a, c), (d, e)) = (size(0.0), size(20.0));
        let area = a * c + d * e + slant * (a + d) + slant * (c + e);
        close(&format!("box {degrees} at {neutral_z}"), &r, v, Some(area));
        // Positive angle: the top is smaller than the neutral section.
        assert_eq!(size(20.0).0 < 40.0, degrees > 0.0);
        all_named(&r);
    }
}

#[test]
fn draft_cylinder() {
    let c = cyl([0.0; 3], 10.0, 30.0);
    let side = curved_faces(&c);
    for (degrees, neutral_z) in [(3.0, 0.0), (-3.0, 0.0), (3.0, 15.0)] {
        let r = drafted(&c, &side, neutral_z, degrees);
        let t = f64::to_radians(degrees).tan();
        let radius = |z: f64| 10.0 - (z - neutral_z) * t;
        let v = prismatoid(30.0, |z| PI * radius(z) * radius(z));
        let (a, b) = (radius(0.0), radius(30.0));
        let slant = 30.0 / f64::to_radians(degrees).cos();
        let area = PI * (a * a + b * b + (a + b) * slant);
        close(
            &format!("cylinder {degrees} at {neutral_z}"),
            &r,
            v,
            Some(area),
        );
    }
}

#[test]
fn draft_hole_widens_upwards() {
    let part = checked(subtract(
        &box_body(),
        &cyl([20.0, 15.0, -5.0], 5.0, 30.0),
        &tol(),
        &BooleanOptions::default(),
    ));
    let r = drafted(&part, &curved_faces(&part), 0.0, 3.0);
    let t = f64::to_radians(3.0).tan();
    let v = prismatoid(20.0, |z| 1200.0 - PI * (5.0 + z * t) * (5.0 + z * t));
    let (a, b) = (5.0, 5.0 + 20.0 * t);
    let slant = 20.0 / f64::to_radians(3.0).cos();
    let area = 5200.0 - PI * (a * a + b * b) + PI * (a + b) * slant;
    close("hole", &r, v, Some(area));
}

#[test]
fn draft_cylinder_on_a_flipped_axis() {
    // The cylinder's axis points against the pull.
    let f = Frame::from_origin_zx(DVec3::new(0.0, 0.0, 30.0), -DVec3::Z, DVec3::X, &tol()).unwrap();
    let c = primitives::cylinder(f, 10.0, 30.0, &tol()).unwrap();
    let r = drafted(&c, &curved_faces(&c), 0.0, 3.0);
    let t = f64::to_radians(3.0).tan();
    let v = prismatoid(30.0, |z| PI * (10.0 - z * t).powi(2));
    close("flipped", &r, v, None);
}

#[test]
fn draft_filleted_box_all_round() {
    let b = box_body();
    let edges: Vec<_> = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]]
        .iter()
        .map(|p| edge_at(&b, [p[0], p[1], 10.0]))
        .collect();
    let f = checked(fillet_edges(
        &b,
        &edges,
        6.0,
        &tol(),
        &BlendOptions::default(),
    ));
    let mut all = upright_planes(&f);
    all.extend(curved_faces(&f));
    let r = drafted(&f, &all, 0.0, 5.0);
    let t = f64::to_radians(5.0).tan();
    let v = prismatoid(20.0, |z| {
        let (w, d, rad) = (40.0 - 2.0 * z * t, 30.0 - 2.0 * z * t, 6.0 - z * t);
        w * d - (4.0 - PI) * rad * rad
    });
    let slant = 20.0 / f64::to_radians(5.0).cos();
    let flat = |z: f64| {
        let (w, d, rad) = (40.0 - 2.0 * z * t, 30.0 - 2.0 * z * t, 6.0 - z * t);
        w * d - (4.0 - PI) * rad * rad
    };
    // The flat parts of the sides keep their widths, 28 and 18.
    let area = flat(0.0) + flat(20.0) + slant * (92.0 + PI * (12.0 - 20.0 * t));
    close("filleted", &r, v, Some(area));
    // Drafting only part of a tangent chain is refused.
    let one = upright_planes(&f);
    refused(
        draft_faces(
            &f,
            &one[..1],
            DVec3::Z,
            neutral(0.0),
            0.05,
            &tol(),
            &options(),
        ),
        "tangent",
    );
}

#[test]
fn refused_drafts() {
    let b = box_body();
    let sides = upright_planes(&b);
    let top = plane_face(&b, [0.0, 0.0, 1.0], [0.0, 0.0, 20.0]);
    let go = |faces: &[FaceId], angle: f64| {
        draft_faces(&b, faces, DVec3::Z, neutral(0.0), angle, &tol(), &options())
    };
    refused(go(&[top], 0.1), "parallel to the neutral plane");
    refused(go(&sides, FRAC_PI_2), "right angle");
    refused(go(&sides, -2.0), "right angle");
    refused(go(&[FaceId(99)], 0.1), "99");
    // The sides would cross over below the top.
    refused(go(&sides, 1.0), "too large");
    let s = primitives::sphere(at([0.0; 3]), 5.0, &tol()).unwrap();
    refused(
        draft_faces(
            &s,
            &[FaceId(0)],
            DVec3::Z,
            neutral(0.0),
            0.1,
            &tol(),
            &options(),
        ),
        "neither planar nor cylindrical",
    );
}
