//! Integrity of the meshes of every primitive under random size and placement.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::Frame;
use mf_tess::{LodSet, TessOptions, mesh_stats, tessellate_lods};
use proptest::prelude::*;

fn placed() -> impl Strategy<Value = (Frame, f64, f64, f64)> {
    (
        prop::array::uniform3(-200.0f64..200.0),
        prop::array::uniform4(-1.0f64..1.0),
        0.5f64..50.0,
        0.02f64..0.98,
        0.02f64..0.98,
    )
        .prop_map(|(o, q, s, a, b)| (frame(o, q), s, a, b))
}

fn check(kind: usize, (f, s, a, b): (Frame, f64, f64, f64), o: &TessOptions) {
    let body = primitive(kind, f, s, a, b);
    let m = mesh(&body, o);
    assert_solid(&m, &body);
}

macro_rules! random {
    ($($name:ident => $kind:expr),*) => {
        proptest! {
            #![proptest_config(ProptestConfig::with_cases(24))]
            $(
                #[test]
                fn $name(p in placed()) {
                    check($kind, p, &TessOptions::default());
                }
            )*
        }
    };
}

random!(
    random_blocks => 0,
    random_cylinders => 1,
    random_frusta => 2,
    random_full_cones => 3,
    random_spheres => 4,
    random_tori => 5,
    random_convex_prisms => 6,
    random_l_prisms => 7,
    random_star_prisms => 8
);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn random_options(
        kind in 0..KINDS,
        p in placed(),
        chord in 0.02f64..5.0,
        angle in 0.1f64..3.1,
        segments in 3u32..40,
        max_len in prop::option::of(0.2f64..1.0),
    ) {
        let (_, s, ..) = p;
        let o = TessOptions {
            chord_tol: chord,
            angle_tol: angle,
            min_segments_per_circle: segments,
            max_edge_len: max_len.map(|l| l * s),
            ..TessOptions::default()
        };
        check(kind, p, &o);
    }
}

fn three_tolerances(kind: usize) {
    for chord in [1.0, 0.1, 0.01] {
        check(kind, (Frame::world(), 10.0, 0.4, 0.5), &options(chord));
    }
}

#[test]
fn sphere_watertight_at_three_tolerances() {
    three_tolerances(4);
}

#[test]
fn torus_watertight_at_three_tolerances() {
    three_tolerances(5);
}

#[test]
fn cone_watertight_at_three_tolerances() {
    three_tolerances(3);
}

#[test]
fn coarsest_settings_stay_closed() {
    let o = TessOptions {
        chord_tol: 1e6,
        angle_tol: std::f64::consts::PI,
        min_segments_per_circle: 3,
        ..TessOptions::default()
    };
    for kind in 0..KINDS {
        println!("kind {kind}");
        check(kind, (Frame::world(), 10.0, 0.3, 0.6), &o);
    }
}

#[test]
fn small_point_cap_stays_closed() {
    let o = TessOptions {
        chord_tol: 1e-4,
        max_points_per_face: 64,
        ..TessOptions::default()
    };
    for kind in 0..KINDS {
        println!("kind {kind}");
        check(kind, (Frame::world(), 10.0, 0.3, 0.6), &o);
    }
}

#[test]
fn max_edge_length_is_honoured_on_edges() {
    let o = TessOptions {
        max_edge_len: Some(1.0),
        ..TessOptions::default()
    };
    for kind in 0..KINDS {
        let body = primitive(kind, Frame::world(), 8.0, 0.5, 0.5);
        let m = mesh(&body, &o);
        assert_solid(&m, &body);
        for seg in m.edge_lines.as_chunks::<2>().0 {
            let d: f32 = (0..3).map(|k| (seg[0][k] - seg[1][k]).powi(2)).sum();
            assert!(d.sqrt() <= 1.0001, "edge segment {}", d.sqrt());
        }
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = points(&m, t);
            let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
            assert!(longest <= 1.6, "kind {kind}: side {longest}");
        }
    }
}

#[test]
fn edge_lines_cover_each_edge_once_and_share_positions() {
    let body = primitive(1, Frame::world(), 10.0, 0.4, 0.5);
    let m = mesh(&body, &TessOptions::default());
    let mut at = 0;
    for ((id, r), edge) in m.edge_ranges.iter().zip(body.edge_ids()) {
        assert_eq!(*id, edge);
        assert_eq!(r.start, at);
        at = r.end;
        for p in &m.edge_lines[r.start as usize..r.end as usize] {
            // Both faces of every edge use exactly these positions.
            let uses = m.positions.iter().filter(|q| *q == p).count();
            assert!(uses >= 2, "{uses}");
        }
    }
    assert_eq!(at as usize, m.edge_lines.len());
}

#[test]
fn bounds_match_the_body() {
    let body = primitive(0, Frame::world(), 10.0, 0.4, 0.5);
    let m = mesh(&body, &TessOptions::default());
    let b = body.bounding_box();
    assert!(m.bounds.min.distance(b.min) < 1e-5 && m.bounds.max.distance(b.max) < 1e-5);
}

#[test]
fn planar_faces_need_no_interior_points() {
    let body = primitive(0, Frame::world(), 10.0, 0.4, 0.5);
    let m = mesh(&body, &TessOptions::default());
    assert_eq!(m.triangle_count(), 12);
    assert_eq!(m.positions.len(), 24);
}

#[test]
fn lods_get_coarser() {
    let lods = LodSet::default();
    for kind in 0..KINDS {
        let body = primitive(kind, Frame::world(), 10.0, 0.4, 0.5);
        let meshes = tessellate_lods(&body, &lods).unwrap();
        assert_eq!(meshes.len(), 3);
        for m in &meshes {
            assert_solid(m, &body);
        }
        assert!(meshes[0].triangle_count() >= meshes[1].triangle_count());
        assert!(meshes[1].triangle_count() >= meshes[2].triangle_count());
    }
}

#[test]
fn normals_of_a_sphere_point_out_of_the_centre() {
    let body = primitive(4, Frame::world(), 10.0, 0.4, 0.5);
    let m = mesh(&body, &TessOptions::default());
    for (p, n) in m.positions.iter().zip(&m.normals) {
        let len = p.iter().map(|x| x * x).sum::<f32>().sqrt();
        for k in 0..3 {
            assert!((p[k] / len - n[k]).abs() < 1e-4);
        }
    }
}

#[test]
fn apex_normal_is_the_axis() {
    let body = primitive(3, Frame::world(), 10.0, 0.4, 0.5);
    let m = mesh(&body, &TessOptions::default());
    let apex = m.positions.iter().position(|p| p[2] > 6.999).unwrap();
    let n = m.normals[apex];
    assert!(
        n[0].abs() < 1e-5 && n[1].abs() < 1e-5 && n[2] > 0.999,
        "{n:?}"
    );
}

#[test]
fn thin_and_tall_cylinders_have_no_slivers_around() {
    let body = mf_ops::primitives::cylinder(Frame::world(), 1.0, 1000.0, &tol()).unwrap();
    let m = mesh(&body, &TessOptions::default());
    assert_solid(&m, &body);
    assert!(mesh_stats(&m).triangles < 200);
}

#[test]
fn anisotropic_torus_stays_closed() {
    for (major, minor) in [(1000.0, 0.5), (10.0, 9.9)] {
        let body = mf_ops::primitives::torus(Frame::world(), major, minor, &tol()).unwrap();
        assert_solid(&mesh(&body, &options(0.05)), &body);
    }
}

#[test]
fn crude_tori_keep_their_facets_outward() {
    let o = TessOptions {
        chord_tol: 1e6,
        angle_tol: std::f64::consts::PI,
        min_segments_per_circle: 3,
        ..TessOptions::default()
    };
    for minor in [0.01, 1.0, 5.0, 9.0, 9.99] {
        let body = mf_ops::primitives::torus(Frame::world(), 10.0, minor, &tol()).unwrap();
        assert_solid(&mesh(&body, &o), &body);
    }
}
