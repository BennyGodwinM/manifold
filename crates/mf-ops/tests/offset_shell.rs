//! Thickness and shell against closed-form answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod offset_common;

use std::f64::consts::PI;

use mf_math::{DVec2, DVec3, Frame};
use mf_ops::{
    BlendOptions, BooleanOptions, OffsetOptions, ShellDirection, fillet_edges, offset_faces,
    primitives, shell, subtract, union,
};
use mf_topo::{Body, FaceId, Role};
use offset_common::*;

fn thick(body: &Body, faces: &[(FaceId, f64)]) -> Body {
    checked(offset_faces(body, faces, &tol(), &options()))
}

fn hollow(body: &Body, open: &[FaceId], t: f64) -> Body {
    checked(shell(body, open, t, &tol(), &options()))
}

fn top(body: &Body, z: f64) -> FaceId {
    plane_face(body, [0.0, 0.0, 1.0], [0.0, 0.0, z])
}

#[test]
fn thickness_of_box_faces() {
    let b = box_body();
    let up = top(&b, 20.0);
    let side = plane_face(&b, [1.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    let area = |x: f64, y: f64, z: f64| Some(2.0 * (x * y + y * z + x * z));
    close(
        "top +3",
        &thick(&b, &[(up, 3.0)]),
        40.0 * 30.0 * 23.0,
        area(40.0, 30.0, 23.0),
    );
    close(
        "side -2",
        &thick(&b, &[(side, -2.0)]),
        38.0 * 30.0 * 20.0,
        area(38.0, 30.0, 20.0),
    );
    let both = thick(&b, &[(up, 3.0), (side, -2.0)]);
    close("both", &both, 38.0 * 30.0 * 23.0, area(38.0, 30.0, 23.0));
    all_named(&both);
}

#[test]
fn thickness_of_cylinder_faces() {
    let c = cyl([0.0; 3], 10.0, 30.0);
    let side = curved_faces(&c)[0];
    let up = top(&c, 30.0);
    close(
        "side +1",
        &thick(&c, &[(side, 1.0)]),
        PI * 121.0 * 30.0,
        Some(2.0 * PI * 121.0 + 2.0 * PI * 11.0 * 30.0),
    );
    close(
        "top +2",
        &thick(&c, &[(up, 2.0)]),
        PI * 100.0 * 32.0,
        Some(840.0 * PI),
    );
    close(
        "both",
        &thick(&c, &[(side, 1.0), (up, 2.0)]),
        PI * 121.0 * 32.0,
        Some(946.0 * PI),
    );
}

#[test]
fn thickness_of_l_prism_inner_face() {
    let ell = [
        DVec2::ZERO,
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 10.0),
        DVec2::new(10.0, 10.0),
        DVec2::new(10.0, 30.0),
        DVec2::new(0.0, 30.0),
    ];
    let l = primitives::prism(at([0.0; 3]), &ell, 20.0, &tol()).unwrap();
    let inner = plane_face(&l, [1.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
    close(
        "inner +2",
        &thick(&l, &[(inner, 2.0)]),
        640.0 * 20.0,
        Some(4080.0),
    );
    close(
        "inner -3",
        &thick(&l, &[(inner, -3.0)]),
        540.0 * 20.0,
        Some(3880.0),
    );
}

#[test]
fn thickness_of_sphere_cone_torus_and_hole() {
    let s = primitives::sphere(at([1.0, 2.0, 3.0]), 5.0, &tol()).unwrap();
    let r = thick(&s, &[(FaceId(0), 1.0)]);
    close("sphere", &r, 4.0 / 3.0 * PI * 216.0, Some(4.0 * PI * 36.0));
    let t = primitives::torus(at([0.0; 3]), 10.0, 2.0, &tol()).unwrap();
    let r = thick(&t, &[(FaceId(0), 0.5)]);
    close("torus", &r, 2.0 * PI * PI * 10.0 * 6.25, None);
    // A cone moves its apex: the offset surface is d / sin(a) higher.
    let c = primitives::cone(at([0.0; 3]), 10.0, 0.0, 10.0, &tol()).unwrap();
    let side = curved_faces(&c)[0];
    let r = thick(&c, &[(side, 1.0)]);
    let new = 10.0 + 2.0_f64.sqrt();
    close("cone", &r, PI / 3.0 * new * new * new, None);
    // A hole: adding material narrows it.
    let h = checked(subtract(
        &box_body(),
        &cyl([20.0, 15.0, -5.0], 5.0, 30.0),
        &tol(),
        &BooleanOptions::default(),
    ));
    let wall = curved_faces(&h)[0];
    close(
        "hole +1",
        &thick(&h, &[(wall, 1.0)]),
        24000.0 - PI * 16.0 * 20.0,
        None,
    );
    refused(
        offset_faces(&h, &[(wall, 6.0)], &tol(), &options()),
        "radius",
    );
}

#[test]
fn shell_box_top_open() {
    let b = box_body();
    let s = hollow(&b, &[top(&b, 20.0)], 2.0);
    close("shell", &s, 24000.0 - 36.0 * 26.0 * 18.0, Some(7432.0));
    assert_eq!(s.face_ids().len(), 11);
    assert_eq!(s.shell_ids().len(), 1);
}

#[test]
fn shell_box_two_open() {
    let b = box_body();
    let side = plane_face(&b, [1.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    let s = hollow(&b, &[top(&b, 20.0), side], 2.0);
    close("two open", &s, 24000.0 - 38.0 * 26.0 * 18.0, Some(6568.0));
    assert_eq!(s.face_ids().len(), 10);
    all_named(&s);
}

#[test]
fn shell_box_closed() {
    let s = hollow(&box_body(), &[], 2.0);
    close("closed", &s, 24000.0 - 36.0 * 26.0 * 16.0, Some(9056.0));
    assert_eq!(s.shell_ids().len(), 2);
    assert_eq!(
        s.shell_ids().filter(|&i| s.shell(i).unwrap().void).count(),
        1
    );
    all_named(&s);
}

#[test]
fn shell_cylinder() {
    let c = cyl([0.0; 3], 10.0, 30.0);
    let s = hollow(&c, &[top(&c, 30.0)], 2.0);
    close(
        "cylinder",
        &s,
        PI * (100.0 * 30.0 - 64.0 * 28.0),
        Some(PI * (100.0 + 600.0 + 64.0 + 448.0 + 36.0)),
    );
    all_named(&s);
}

#[test]
fn shell_filleted_box() {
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
    let outer = 1200.0 - (4.0 - PI) * 36.0;
    let inner = 936.0 - (4.0 - PI) * 16.0;
    let round = |w: f64, d: f64, r: f64| 2.0 * (w + d) - (8.0 - 2.0 * PI) * r;
    let (po, pi) = (round(40.0, 30.0, 6.0), round(36.0, 26.0, 4.0));
    let s = hollow(&f, &[top(&f, 20.0)], 2.0);
    let area = 2.0 * outer + 20.0 * po + 18.0 * pi;
    close("filleted", &s, 20.0 * outer - 18.0 * inner, Some(area));
    all_named(&s);
    let s = hollow(&f, &[], 2.0);
    let area = 2.0 * outer + 20.0 * po + 2.0 * inner + 16.0 * pi;
    close(
        "filleted closed",
        &s,
        20.0 * outer - 16.0 * inner,
        Some(area),
    );
    // A radius below the thickness cannot be offset inwards.
    refused(shell(&f, &[], 7.0, &tol(), &options()), "radius");
}

#[test]
fn shell_stepped_union() {
    let part = checked(union(
        &box_body_low(),
        &block([10.0, 5.0, 10.0], [20.0, 20.0, 10.0]),
        &tol(),
        &BooleanOptions::default(),
    ));
    let s = hollow(&part, &[top(&part, 20.0)], 2.0);
    let low = 36.0 * 26.0 * 6.0;
    close(
        "stepped",
        &s,
        16000.0 - low - 16.0 * 16.0 * 12.0,
        Some(7472.0),
    );
    all_named(&s);
    let s = hollow(&part, &[], 2.0);
    close(
        "stepped closed",
        &s,
        16000.0 - low - 16.0 * 16.0 * 10.0,
        Some(7856.0),
    );
}

fn box_body_low() -> Body {
    block([0.0; 3], [40.0, 30.0, 10.0])
}

#[test]
fn shell_flush_stepped_union() {
    // The union leaves coplanar faces, which have to stay together.
    let part = checked(union(
        &box_body_low(),
        &block([0.0, 0.0, 10.0], [20.0, 30.0, 10.0]),
        &tol(),
        &BooleanOptions::default(),
    ));
    let s = hollow(&part, &[], 2.0);
    let inner = 36.0 * 26.0 * 6.0 + 16.0 * 26.0 * 10.0;
    close("flush", &s, 18000.0 - inner, Some(8256.0));
}

#[test]
fn shell_outward_and_per_face() {
    let b = box_body();
    let out = OffsetOptions {
        direction: ShellDirection::Outward,
        ..options()
    };
    let s = checked(shell(&b, &[top(&b, 20.0)], 2.0, &tol(), &out));
    close("outward", &s, 44.0 * 34.0 * 22.0 - 24000.0, Some(9224.0));
    all_named(&s);
    let s = checked(shell(&b, &[], 2.0, &tol(), &out));
    close(
        "outward closed",
        &s,
        44.0 * 34.0 * 24.0 - 24000.0,
        Some(11936.0),
    );
    let bottom = plane_face(&b, [0.0, 0.0, -1.0], [0.0; 3]);
    let thick_bottom = OffsetOptions {
        overrides: vec![(bottom, 4.0)],
        ..options()
    };
    let s = checked(shell(&b, &[top(&b, 20.0)], 2.0, &tol(), &thick_bottom));
    close("per face", &s, 24000.0 - 36.0 * 26.0 * 16.0, Some(7184.0));
}

#[test]
fn shell_keeps_outer_names_and_names_the_walls() {
    let b = box_body();
    let s = hollow(&b, &[top(&b, 20.0)], 2.0);
    let names: Vec<_> = s
        .face_ids()
        .map(|f| s.face(f).unwrap().name.unwrap())
        .collect();
    for f in b.face_ids() {
        assert!(names.contains(&b.face(f).unwrap().name.unwrap()));
    }
    let mut walls: Vec<u64> = names
        .iter()
        .filter(|n| n.origin.role == Role::SHELL)
        .map(|n| {
            assert_eq!(n.origin.feature, 9);
            n.origin.element
        })
        .collect();
    walls.sort_unstable();
    // Every face but the open +z one (element 5).
    assert_eq!(walls, [0, 1, 2, 3, 4]);
    all_named(&s);
}

#[test]
fn shell_then_hole_then_fillet() {
    let b = box_body();
    let s = hollow(&b, &[top(&b, 20.0)], 2.0);
    let axis =
        Frame::from_origin_zx(DVec3::new(-5.0, 15.0, 10.0), DVec3::X, DVec3::Y, &tol()).unwrap();
    let drill = primitives::cylinder(axis, 4.0, 10.0, &tol()).unwrap();
    let holed = checked(subtract(&s, &drill, &tol(), &BooleanOptions::default()));
    let v = 24000.0 - 36.0 * 26.0 * 18.0 - PI * 16.0 * 2.0;
    close("holed", &holed, v, None);
    let edge = edge_at(&holed, [40.0, 30.0, 10.0]);
    let done = checked(fillet_edges(
        &holed,
        &[edge],
        1.0,
        &tol(),
        &BlendOptions::default(),
    ));
    close("filleted", &done, v - (1.0 - PI / 4.0) * 20.0, None);
}

#[test]
fn refused_shells_and_thicknesses() {
    let b = box_body();
    let open = [top(&b, 20.0)];
    for t in [10.0, 11.0, 25.0] {
        refused(shell(&b, &[], t, &tol(), &options()), "too large");
    }
    refused(shell(&b, &open, 15.0, &tol(), &options()), "too large");
    refused(shell(&b, &open, 0.0, &tol(), &options()), "zero");
    refused(shell(&b, &open, -1.0, &tol(), &options()), "positive");
    refused(shell(&b, &[FaceId(99)], 2.0, &tol(), &options()), "99");
    refused(
        offset_faces(&b, &[(FaceId(99), 1.0)], &tol(), &options()),
        "99",
    );
    refused(
        offset_faces(&b, &[(open[0], 0.0)], &tol(), &options()),
        "zero",
    );
    refused(
        offset_faces(&b, &[(open[0], -20.0)], &tol(), &options()),
        "too large",
    );
    refused(
        offset_faces(&b, &[(open[0], -30.0)], &tol(), &options()),
        "too large",
    );
}

#[test]
fn self_intersecting_walls_are_refused() {
    // 3 mm between the hole and the side wall: walls of 2 mm cross.
    let drill = cyl([8.0, 15.0, -5.0], 5.0, 30.0);
    let part = checked(subtract(
        &box_body(),
        &drill,
        &tol(),
        &BooleanOptions::default(),
    ));
    refused(shell(&part, &[], 2.0, &tol(), &options()), "shell");
    let ok = hollow(&part, &[], 1.0);
    let outer = 24000.0 - PI * 25.0 * 20.0;
    let inner = (38.0 * 28.0 - PI * 36.0) * 18.0;
    close("near hole", &ok, outer - inner, None);
}
