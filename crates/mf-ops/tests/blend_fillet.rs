//! Constant-radius fillets against closed-form volumes and areas.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod blend_common;

use std::f64::consts::PI;
use std::time::Instant;

use blend_common::*;
use mf_math::DVec2;
use mf_ops::Cause;
use mf_ops::{BlendOptions, BooleanOptions, fillet_edges, primitives, tangent_chain, union};
use mf_topo::{NameIndex, Role};

/// Area lost by a square corner of side `r` rounded to a quarter disc.
fn spandrel(r: f64) -> f64 {
    (1.0 - PI / 4.0) * r * r
}

#[test]
fn one_vertical_box_edge() {
    let b = box_body();
    let out = fillet(&b, &[edge_at(&b, [40.0, 30.0, 10.0])], 5.0);
    assert_eq!(out.face_ids().len(), 7);
    let volume = 24_000.0 - spandrel(5.0) * 20.0;
    let area = 5200.0 - 2.0 * spandrel(5.0) - 2.0 * 100.0 + 50.0 * PI;
    close("one edge", &out, volume, area);
}

#[test]
fn four_vertical_box_edges() {
    let b = box_body();
    let edges = [
        [0.0, 0.0, 10.0],
        [40.0, 0.0, 10.0],
        [40.0, 30.0, 10.0],
        [0.0, 30.0, 10.0],
    ]
    .map(|p| edge_at(&b, p));
    let out = fillet(&b, &edges, 5.0);
    assert_eq!(out.face_ids().len(), 10);
    let volume = 24_000.0 - 4.0 * spandrel(5.0) * 20.0;
    let area = 5200.0 - 8.0 * spandrel(5.0) - 8.0 * 100.0 + 200.0 * PI;
    close("four edges", &out, volume, area);
}

#[test]
fn all_twelve_box_edges() {
    let b = box_body();
    let r = 3.0;
    let start = Instant::now();
    let out = fillet(&b, &box_edges(&b), r);
    println!(
        "criterion 2, twelve edges with check: {:?}",
        start.elapsed()
    );
    let (x, y, z) = (40.0 - 2.0 * r, 30.0 - 2.0 * r, 20.0 - 2.0 * r);
    let faces = x * y + y * z + x * z;
    let volume =
        x * y * z + 2.0 * r * faces + PI * r * r * (x + y + z) + 4.0 / 3.0 * PI * r.powi(3);
    let area = 2.0 * faces + 2.0 * PI * r * (x + y + z) + 4.0 * PI * r * r;
    close("twelve edges", &out, volume, area);
    assert_eq!(out.face_ids().len(), 26);
    let count = |f: fn(&mf_geom::Surface) -> bool| {
        out.face_ids()
            .filter(|&i| f(&out.face(i).unwrap().surface))
            .count()
    };
    assert_eq!(count(|s| matches!(s, mf_geom::Surface::Plane(_))), 6);
    assert_eq!(count(|s| matches!(s, mf_geom::Surface::Cylinder(_))), 12);
    assert_eq!(count(|s| matches!(s, mf_geom::Surface::Sphere(_))), 8);
    all_named(&out);
}

#[test]
fn two_adjacent_box_edges_mitre() {
    let b = box_body();
    let r = 3.0;
    let edges = [[20.0, 0.0, 20.0], [40.0, 15.0, 20.0]].map(|p| edge_at(&b, p));
    let out = fillet(&b, &edges, r);
    // Two prisms of the spandrel, less what both take at the corner: the part
    // of an r cube where x and y are both beyond the circle of the same height,
    // the integral of (r - sqrt(r^2 - w^2))^2 = r^3 (5/3 - pi/2).
    let volume = 24_000.0 - spandrel(r) * 70.0 + r.powi(3) * (5.0 / 3.0 - PI / 2.0);
    close_to("mitre", &out, volume, None, 1e-9);
    assert_eq!(out.face_ids().len(), 8);
}

#[test]
fn concave_edge_of_an_l_prism() {
    let l = [
        DVec2::ZERO,
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 10.0),
        DVec2::new(10.0, 10.0),
        DVec2::new(10.0, 30.0),
        DVec2::new(0.0, 30.0),
    ];
    let b = primitives::prism(at([0.0; 3]), &l, 20.0, &tol()).unwrap();
    let out = fillet(&b, &[edge_at(&b, [10.0, 10.0, 10.0])], 4.0);
    let section = 40.0 * 10.0 + 10.0 * 20.0;
    let volume = section * 20.0 + spandrel(4.0) * 20.0;
    let area = 2.0 * (section + spandrel(4.0)) + (140.0 - 8.0) * 20.0 + 2.0 * PI * 20.0;
    close("concave", &out, volume, area);
}

#[test]
fn cylinder_rims() {
    let (rr, h, r) = (10.0, 30.0, 3.0);
    let b = primitives::cylinder(at([0.0; 3]), rr, h, &tol()).unwrap();
    let top = circle_at(&b, [0.0, 0.0, h], rr);
    let bottom = circle_at(&b, [0.0; 3], rr);
    // Pappus: the square [R - r, R] less the quarter disc about (R - r).
    let removed = ring_corner(rr, r, -1.0);
    let volume = PI * rr * rr * h;
    let area = 2.0 * PI * rr * (h + rr);
    let less = 2.0 * PI * rr * r + PI * (rr * rr - (rr - r) * (rr - r));
    let added = ring_arc(rr - r, r, 1.0);
    let one = fillet(&b, &[top], r);
    close("top rim", &one, volume - removed, area - less + added);
    all_named(&one);
    let two = fillet(&b, &[top, bottom], r);
    close(
        "both rims",
        &two,
        volume - 2.0 * removed,
        area - 2.0 * less + 2.0 * added,
    );
}

#[test]
fn boss_foot() {
    let (rr, h, r) = (8.0, 15.0, 2.0);
    let block = primitives::block(at([0.0; 3]), 40.0, 40.0, 10.0, &tol()).unwrap();
    let boss = primitives::cylinder(at([20.0, 20.0, 10.0]), rr, h, &tol()).unwrap();
    let b = union(&block, &boss, &tol(), &BooleanOptions::default()).unwrap();
    let out = fillet(&b, &[circle_at(&b, [20.0, 20.0, 10.0], rr)], r);
    let volume = 16_000.0 + PI * rr * rr * h + ring_corner(rr, r, 1.0);
    let base = 2.0 * 1600.0 + 4.0 * 400.0 + 2.0 * PI * rr * h;
    let less = 2.0 * PI * rr * r + PI * ((rr + r) * (rr + r) - rr * rr);
    let area = base - less + ring_arc(rr + r, r, -1.0);
    close("boss foot", &out, volume, area);
}

#[test]
fn tangent_chain_round_a_rounded_prism() {
    let (w, d, big, h, r) = (40.0, 30.0, 8.0, 10.0, 3.0);
    let b = rounded_prism(w, d, big, h);
    let one = edge_at(&b, [20.0, 0.0, h]);
    assert_eq!(tangent_chain(&b, one, &tol()).len(), 8);
    let out = fillet(&b, &[one], r);
    assert_eq!(out.face_ids().len(), b.face_ids().len() + 8);
    let straight = 2.0 * (w - 2.0 * big) + 2.0 * (d - 2.0 * big);
    let section = w * d - (4.0 - PI) * big * big;
    let volume = section * h - spandrel(r) * straight - ring_corner(big, r, -1.0);
    let perimeter = straight + 2.0 * PI * big;
    let top = (w - 2.0 * r) * (d - 2.0 * r) - (4.0 - PI) * (big - r) * (big - r);
    let area =
        section + top + perimeter * (h - r) + straight * PI * r / 2.0 + ring_arc(big - r, r, 1.0);
    close("tangent chain", &out, volume, area);
    all_named(&out);

    let alone = BlendOptions {
        propagate: false,
        ..options()
    };
    let error = fillet_edges(&b, &[one], r, &tol(), &alone).unwrap_err();
    println!("{error}");
    assert_eq!(
        Cause::ops(&error).code(),
        "ops.blend.chain_not_selected",
        "{error}"
    );
}

#[test]
fn chain_on_both_caps() {
    let b = rounded_prism(40.0, 30.0, 8.0, 10.0);
    let edges = [[20.0, 0.0, 10.0], [20.0, 0.0, 0.0]].map(|p| edge_at(&b, p));
    let out = fillet(&b, &edges, 3.0);
    let straight = 2.0 * 24.0 + 2.0 * 14.0;
    let section = 1200.0 - (4.0 - PI) * 64.0;
    let volume = section * 10.0 - 2.0 * (spandrel(3.0) * straight + ring_corner(8.0, 3.0, -1.0));
    close_to("both caps", &out, volume, None, 1e-9);
}

#[test]
fn blend_running_into_an_inclined_face() {
    // A wedge: the top face slopes, so the end of the fillet is an ellipse.
    let section = [
        DVec2::ZERO,
        DVec2::new(30.0, 0.0),
        DVec2::new(30.0, 25.0),
        DVec2::new(0.0, 10.0),
    ];
    // The prism runs along y, so the slope is in the x-z plane.
    let frame = mf_math::Frame {
        origin: mf_math::DVec3::ZERO,
        x: mf_math::DVec3::X,
        y: mf_math::DVec3::Z,
        z: -mf_math::DVec3::Y,
    };
    let b = primitives::prism(frame, &section, 20.0, &tol()).unwrap();
    let r = 4.0;
    // The edge along x at the bottom front, x from 0 to 30 ends in square
    // faces; the vertical edge at x = 0 ends in the sloping face.
    let out = fillet(&b, &[edge_at(&b, [0.0, 0.0, 5.0])], r);
    // Height over the spandrel is 10 + x / 2; the spandrel centroid lies at
    // x = r (10 - 3 pi) / (12 - 3 pi) from the edge.
    let centroid = r * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
    let whole = 0.5 * (10.0 + 25.0) * 30.0 * 20.0;
    let volume = whole - spandrel(r) * (10.0 + centroid / 2.0);
    close_to("inclined end", &out, volume, None, 1e-6);
}

#[test]
fn six_names_stay_and_the_blend_is_named() {
    let b = box_body();
    let before = NameIndex::new(&b, &tol());
    let out = fillet(&b, &[edge_at(&b, [40.0, 30.0, 10.0])], 5.0);
    let after = NameIndex::new(&out, &tol());
    for f in b.face_ids() {
        let name = before.name_of_face(f).unwrap();
        assert!(after.face_by_name(name).is_some(), "{name:?} is gone");
    }
    let blends: Vec<_> = out
        .face_ids()
        .filter_map(|f| out.face(f).unwrap().name)
        .filter(|n| n.origin.role == Role::FILLET)
        .collect();
    assert_eq!(blends.len(), 1);
    assert_eq!(blends[0].origin.feature, 7);
    all_named(&out);
    // The same call gives the same body and names.
    assert_eq!(out, fillet(&b, &[edge_at(&b, [40.0, 30.0, 10.0])], 5.0));
}

#[test]
fn inner_corner_of_a_pocket_gets_a_hollow_corner_patch() {
    let block = primitives::block(at([0.0; 3]), 40.0, 40.0, 20.0, &tol()).unwrap();
    let tool = primitives::block(at([10.0, 10.0, 8.0]), 20.0, 20.0, 20.0, &tol()).unwrap();
    let b = mf_ops::subtract(&block, &tool, &tol(), &BooleanOptions::default()).unwrap();
    let r = 3.0;
    // The four floor edges and four upright edges of the pocket.
    let floor = [[20.0, 10.0], [30.0, 20.0], [20.0, 30.0], [10.0, 20.0]];
    let uprights = [[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]];
    let edges: Vec<_> = floor
        .iter()
        .map(|p| edge_at(&b, [p[0], p[1], 8.0]))
        .chain(uprights.iter().map(|p| edge_at(&b, [p[0], p[1], 14.0])))
        .collect();
    let out = fillet(&b, &edges, r);
    // A 20 x 20 x 12 pocket whose floor and uprights are rounded: by the
    // Minkowski formula for the lower part, open at the top.
    let (x, h) = (20.0 - 2.0 * r, 12.0 - r);
    let pocket = x * x * h
        + 4.0 * x * h * r
        + PI * r * r * h
        + x * x * r
        + 4.0 * x * PI * r * r / 4.0
        + 4.0 * PI * r.powi(3) / 6.0;
    close_to("pocket", &out, 32_000.0 - pocket, None, 1e-9);
}
