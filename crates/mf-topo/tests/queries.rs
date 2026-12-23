//! Traversal, bounds, transforms and serialisation on hand-built bodies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_geom::{NurbsSurface, ParamSurface, Surface};
use mf_math::{DVec2, DVec3, Frame, Transform};
use mf_topo::integrate::{integrate_face, shell_volume};
use mf_topo::*;
use proptest::prelude::*;

fn volume(b: &Body) -> f64 {
    b.shell_ids().map(|s| shell_volume(b, s).unwrap()).sum()
}

#[test]
fn counts_and_traversal() {
    let b = cube();
    assert_eq!(b.kind(), BodyKind::Solid);
    assert_eq!(b.vertex_ids().len(), 8);
    assert_eq!(b.edge_ids().len(), 12);
    assert_eq!(b.coedge_ids().len(), 24);
    assert_eq!(b.face_ids().len(), 6);
    assert_eq!(b.faces_of_shell(ShellId(0)).len(), 6);
    assert_eq!(b.edges_of_face(FaceId(0)).len(), 4);
    assert_eq!(b.edges_at_vertex(VertexId(0)).len(), 3);
    assert_eq!(b.faces_at_vertex(VertexId(0)).len(), 3);
    for e in b.edge_ids() {
        assert_eq!(b.faces_of_edge(e).len(), 2);
    }
    for l in b.loop_ids() {
        assert_eq!(b.coedges_of_loop(l).count(), 4);
    }
}

#[test]
fn unknown_ids_are_harmless() {
    let b = cube();
    assert!(b.vertex(VertexId(99)).is_none());
    assert!(b.face(FaceId(99)).is_none());
    assert!(b.loops_of_face(FaceId(99)).is_empty());
    assert_eq!(b.coedges_of_loop(LoopId(99)).count(), 0);
    assert!(b.coedge_vertices(CoedgeId(99)).is_none());
    assert!(b.face_param_bounds(FaceId(99)).is_none());
}

#[test]
fn bounding_boxes() {
    let b = holed().bounding_box();
    assert!(b.min.abs_diff_eq(DVec3::ZERO, 1e-12));
    assert!(b.max.abs_diff_eq(DVec3::new(6.0, 5.0, 2.0), 1e-12));
}

#[test]
fn hole_face_bounds_cover_one_period() {
    let (u, v) = holed().face_param_bounds(FaceId(6)).unwrap();
    assert!((u.length() - std::f64::consts::TAU).abs() < 1e-12);
    assert_eq!((v.lo, v.hi), (0.0, 2.0));
}

#[test]
fn face_integrals_of_a_holed_slab() {
    let b = holed();
    let [top] = integrate_face(&b, FaceId(1), 1e-12, [30.0], &|d| {
        [d.du.cross(d.dv).length()]
    })
    .unwrap();
    let exact = 30.0 - std::f64::consts::PI * 2.25;
    assert!((top - exact).abs() < 1e-11);
    assert!((volume(&b) - exact * 2.0).abs() < 1e-9);
}

#[test]
fn serde_round_trip() {
    for b in [cube(), holed(), hollow()] {
        let text = serde_json::to_string(&b).unwrap();
        let back: Body = serde_json::from_str(&text).unwrap();
        assert_eq!(back, b);
        assert_eq!(back.check(&tol()), vec![]);
    }
}

#[test]
fn building_is_deterministic() {
    let a = serde_json::to_string(&holed()).unwrap();
    let b = serde_json::to_string(&holed()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn tags_are_kept() {
    let mut d = cube().data().clone();
    let t = Tag {
        feature: 7,
        index: 3,
    };
    d.faces[0].tag = Some(t);
    d.edges[0].tag = Some(t);
    let b = Body::try_from(d)
        .unwrap()
        .transformed(
            &Transform::scale(DVec3::new(-1.0, 1.0, 1.0)).unwrap(),
            &tol(),
        )
        .unwrap();
    assert_eq!(b.face(FaceId(0)).unwrap().tag, Some(t));
    assert_eq!(b.edge(EdgeId(0)).unwrap().tag, Some(t));
}

#[test]
fn non_uniform_scale_is_refused() {
    let t = Transform::scale(DVec3::new(1.0, 2.0, 1.0)).unwrap();
    assert_eq!(
        cube().transformed(&t, &tol()),
        Err(TopoError::NotSimilarity)
    );
}

/// A rectangle on a NURBS surface as a one-face sheet.
fn nurbs_sheet(surface: NurbsSurface) -> Body {
    let (u, v) = surface.domain();
    let mut b = BodyBuilder::new(BodyKind::Sheet);
    let uv = [
        DVec2::new(u.lo, v.lo),
        DVec2::new(u.hi, v.lo),
        DVec2::new(u.hi, v.hi),
        DVec2::new(u.lo, v.hi),
    ];
    let p = uv.map(|q| surface.eval(q.x, q.y));
    let ids = p.map(|p| b.vertex(p));
    let curves = [
        surface.iso_curve_u(v.lo).unwrap(),
        surface.iso_curve_v(u.hi).unwrap(),
        surface.iso_curve_u(v.hi).unwrap(),
        surface.iso_curve_v(u.lo).unwrap(),
    ];
    let ranges = [u, v, u, v];
    let ends = [(0, 1), (1, 2), (3, 2), (0, 3)];
    let edges: Vec<EdgeId> = curves
        .into_iter()
        .zip(ranges)
        .zip(ends)
        .map(|((c, r), (s, e))| b.edge(c, r, ids[s], ids[e]))
        .collect();
    let face = b.face(Surface::Nurbs(surface), false, None);
    let coedges = (0..4)
        .map(|i| use_edge(edges[i], i >= 2, line2(uv[i], uv[(i + 1) % 4])))
        .collect();
    b.add_loop(face, coedges);
    b.build(&tol()).unwrap()
}

#[test]
fn nurbs_faces_are_integrated_across_knots() {
    let cylinder = mf_geom::Cylinder::new(Frame::world(), 2.0).unwrap();
    let s = cylinder.to_nurbs(span(0.0, 4.0), span(0.0, 3.0)).unwrap();
    let b = nurbs_sheet(s);
    assert_eq!(b.check(&tol()), vec![]);
    let [a] = integrate_face(&b, FaceId(0), 1e-11, [25.0], &|d| {
        [d.du.cross(d.dv).length()]
    })
    .unwrap();
    assert!((a - 2.0 * 4.0 * 3.0).abs() < 1e-8, "{a}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    #[test]
    fn similarity_transforms_keep_bodies_valid(
        axis in prop::array::uniform3(-1.0f64..1.0),
        angle in -6.0f64..6.0,
        shift in prop::array::uniform3(-100.0f64..100.0),
        k in 0.1f64..10.0,
        mirror in any::<bool>(),
    ) {
        let axis = DVec3::from_array(axis) + DVec3::new(0.0, 0.0, 1.5);
        let flip = if mirror { -1.0 } else { 1.0 };
        let t = Transform::scale(DVec3::new(k * flip, k, k)).unwrap()
            .then(&Transform::rotation(axis, angle).unwrap())
            .then(&Transform::translation(DVec3::from_array(shift)));
        for b in [holed(), hollow()] {
            let out = b.transformed(&t, &tol()).unwrap();
            prop_assert_eq!(out.check(&tol()), vec![]);
            let want = volume(&b) * k * k * k;
            prop_assert!((volume(&out) - want).abs() <= 1e-9 * want);
        }
    }

    #[test]
    fn placed_slabs_build(
        o in prop::array::uniform3(-500.0f64..500.0),
        q in prop::array::uniform4(-1.0f64..1.0),
        a in 1.0f64..50.0, b in 1.0f64..50.0, c in 0.1f64..50.0, r in 0.05f64..0.45,
    ) {
        let hole = r * a.min(b);
        let body = try_build(frame(o, q), DVec3::new(a, b, c), Some(hole), BodyKind::Solid);
        prop_assert!(body.is_ok(), "{:?}", body.err());
    }
}
