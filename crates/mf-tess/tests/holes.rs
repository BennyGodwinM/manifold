//! Faces with inner loops.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::{PI, TAU};

use common::*;
use mf_math::{DVec3, Frame, Transform};
use mf_tess::{TessOptions, mesh_stats};
use mf_topo::FaceId;

#[test]
fn square_hole_is_not_filled() {
    let body = square_holed(Frame::world());
    assert!(body.check(&tol()).is_empty());
    let m = mesh(&body, &TessOptions::default());
    assert_solid(&m, &body);
    let s = mesh_stats(&m);
    assert!(
        (s.volume - (10.0 * 8.0 - 4.0 * 2.0) * 3.0).abs() < 1e-3,
        "{s:?}"
    );
    assert!(
        (s.area - (2.0 * 72.0 + 36.0 * 3.0 + 12.0 * 3.0)).abs() < 1e-3,
        "{s:?}"
    );
    for t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = points(&m, t);
        let g = (a + b + c) / 3.0;
        assert!(!(g.x > 3.0 && g.x < 7.0 && g.y > 3.0 && g.y < 5.0), "{g}");
    }
}

#[test]
fn square_hole_placed_anywhere() {
    for q in [[0.3, -0.2, 0.9, 0.1], [0.7, 0.7, 0.0, 0.0]] {
        let body = square_holed(frame([50.0, -20.0, 7.0], q));
        assert_solid(&mesh(&body, &TessOptions::default()), &body);
    }
}

#[test]
fn square_hole_with_interior_points() {
    let body = square_holed(Frame::world());
    let o = TessOptions {
        max_edge_len: Some(0.6),
        ..TessOptions::default()
    };
    let m = mesh(&body, &o);
    assert_solid(&m, &body);
    assert!((mesh_stats(&m).volume - 216.0).abs() < 1e-3);
}

#[test]
fn round_hole_is_not_filled() {
    let body = round_holed(Frame::world(), DVec3::new(12.0, 9.0, 4.0), 3.0);
    let m = mesh(&body, &options(0.01));
    assert_solid(&m, &body);
    let exact = (12.0 * 9.0 - PI * 9.0) * 4.0;
    assert!((mesh_stats(&m).volume - exact).abs() / exact < 1e-3);
    for t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = points(&m, t);
        let g = (a + b + c) / 3.0;
        assert!((g.x - 6.0).hypot(g.y - 4.5) > 3.0 - 0.02, "{g}");
    }
}

#[test]
fn bore_normals_point_at_the_axis() {
    let body = round_holed(Frame::world(), DVec3::new(12.0, 9.0, 4.0), 3.0);
    let m = mesh(&body, &TessOptions::default());
    let (_, r) = m.face_ranges.iter().find(|f| f.0 == FaceId(6)).unwrap();
    for &i in &m.indices[r.start as usize..r.end as usize] {
        let (p, n) = (m.positions[i as usize], m.normals[i as usize]);
        assert!((p[0] - 6.0) * n[0] + (p[1] - 4.5) * n[1] < 0.0);
    }
}

#[test]
fn mirrored_bodies_keep_outward_triangles() {
    let mirror = Transform::scale(DVec3::new(-1.0, 1.0, 1.0)).unwrap();
    let mut bodies = vec![round_holed(Frame::world(), DVec3::new(12.0, 9.0, 4.0), 3.0)];
    bodies.extend((0..KINDS).map(|k| primitive(k, Frame::world(), 10.0, 0.4, 0.5)));
    for body in bodies {
        let body = body.transformed(&mirror, &tol()).unwrap();
        assert_solid(&mesh(&body, &TessOptions::default()), &body);
    }
}

/// A window in a cylinder, given a period away from the outer loop.
#[test]
fn hole_pcurves_a_period_away_are_shifted() {
    for start in [-1.3, 1.0, -TAU + 2.0] {
        let body = windowed_cylinder(start, 4.0);
        let m = mesh(&body, &options(0.01));
        let s = mesh_stats(&m);
        assert!(s.is_oriented() && s.degenerate_triangles == 0, "{s:?}");
        let exact = TAU * 5.0 * 10.0 - 0.8 * 5.0 * 3.0;
        assert!((s.area - exact).abs() / exact < 1e-2, "{} {exact}", s.area);
        // Only the two rims and the window are open.
        let rims = m.edge_ranges[..2].iter().map(|(_, r)| r.len() / 2);
        let window = m.edge_ranges[3..].iter().map(|(_, r)| r.len() / 2);
        assert_eq!(s.boundary_edges, rims.chain(window).sum::<usize>(), "{s:?}");
        assert!(deviation(&m, &body) <= 0.01 + 3e-5);
    }
}
