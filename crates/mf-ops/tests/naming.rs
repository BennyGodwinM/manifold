//! Names of primitives, their stability, and merged bodies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use mf_geom::{ParamCurve, ParamSurface};
use mf_math::{DMat3, DVec2, DVec3, Frame};
use mf_ops::{mass_properties, primitives};
use mf_topo::*;
use proptest::prelude::*;

fn face_names(b: &Body) -> BTreeMap<FaceName, FaceId> {
    let index = NameIndex::new(b, &tol());
    b.face_ids()
        .map(|f| (*index.name_of_face(f).expect("unnamed face"), f))
        .collect()
}

fn all_names(b: &Body) -> BTreeSet<SubShapeName> {
    let index = NameIndex::new(b, &tol());
    let mut out = BTreeSet::new();
    for f in b.face_ids() {
        let n = *index.name_of_face(f).expect("unnamed face");
        assert_eq!(index.face_by_name(&n), Some(f));
        out.insert(SubShapeName::Face(n));
    }
    for e in b.edge_ids() {
        let n = index.name_of_edge(e).expect("unnamed edge").clone();
        assert_eq!(index.edge_by_name(&n), Some(e));
        out.insert(SubShapeName::Edge(n));
    }
    for v in b.vertex_ids() {
        let n = index.name_of_vertex(v).expect("unnamed vertex").clone();
        assert_eq!(index.vertex_by_name(&n), Some(v));
        out.insert(SubShapeName::Vertex(n));
    }
    let count = b.face_ids().len() + b.edge_ids().len() + b.vertex_ids().len();
    assert_eq!(out.len(), count, "names are not unique");
    out
}

/// Outward normal of a planar face, or of any face at its first coedge.
fn normal(b: &Body, f: FaceId) -> DVec3 {
    let face = b.face(f).unwrap();
    let c = b.coedges_of_loop(face.loops[0]).next().unwrap();
    let c = b.coedge(c).unwrap();
    let uv = c.pcurve.eval(c.pcurve_range.mid());
    let d = face.surface.derivs(uv.x, uv.y);
    d.du.cross(d.dv).normalize() * if face.reversed { -1.0 } else { 1.0 }
}

/// Where every named sub-shape sits relative to the frame: its points in frame
/// coordinates.
fn signs(b: &Body, f: Frame, middle: DVec3) -> Vec<(SubShapeName, [i8; 3])> {
    let index = NameIndex::new(b, &tol());
    let sign = |p: DVec3| {
        (f.point_to_local(p) - middle)
            .to_array()
            .map(|x| if x.abs() < 1e-6 { 0 } else { x.signum() as i8 })
    };
    let mut out = Vec::new();
    for e in b.edge_ids() {
        let edge = b.edge(e).unwrap();
        let n = index.name_of_edge(e).unwrap().clone();
        out.push((
            SubShapeName::Edge(n),
            sign(edge.curve.eval(edge.range.mid())),
        ));
    }
    for v in b.vertex_ids() {
        let n = index.name_of_vertex(v).unwrap().clone();
        out.push((SubShapeName::Vertex(n), sign(b.vertex(v).unwrap().point)));
    }
    out.sort();
    out
}

#[test]
fn every_primitive_names_everything_as_documented() {
    for (kind, b) in all(Frame::world()) {
        let names = face_names(&b);
        all_names(&b);
        assert!(
            names
                .keys()
                .all(|n| n.origin.feature == 0 && n.origin.role == Role::Primitive && n.piece == 0),
            "{kind}"
        );
        let elements: Vec<u64> = names.keys().map(|n| n.origin.element).collect();
        let want: Vec<u64> = match kind {
            "block" => (0..6).collect(),
            "cylinder" | "frustum" => vec![0, 1, 2],
            "cone" => vec![0, 1],
            "inverted cone" => vec![0, 2],
            "sphere" | "torus" => vec![0],
            _ => (0..8).collect(),
        };
        assert_eq!(elements, want, "{kind}");
    }
}

fn check_block(b: &Body, f: Frame) {
    let want = [-f.x, f.x, -f.y, f.y, -f.z, f.z];
    for (name, face) in face_names(b) {
        let n = want[name.origin.element as usize];
        assert!(normal(b, face).abs_diff_eq(n, 1e-9), "{name:?}");
    }
}

fn check_prism(b: &Body, f: Frame, polygon: &[DVec2], height: f64) {
    let names = face_names(b);
    let n = polygon.len();
    assert_eq!(names.len(), n + 2);
    for (name, face) in names {
        let element = name.origin.element as usize;
        let mut got: Vec<DVec3> = b
            .edges_of_face(face)
            .iter()
            .map(|&e| b.vertex(b.edge(e).unwrap().start).unwrap().point)
            .map(|p| f.point_to_local(p))
            .collect();
        if element < 2 {
            let z = if element == 0 { 0.0 } else { height };
            assert!(got.iter().all(|p| (p.z - z).abs() < 1e-6));
            continue;
        }
        // The side stands on its profile segment.
        let i = element - 2;
        let (a, c) = (polygon[i], polygon[(i + 1) % n]);
        got.retain(|p| p.z.abs() < 1e-6);
        for p in got {
            let p = DVec2::new(p.x, p.y);
            assert!(p.distance(a) < 1e-6 || p.distance(c) < 1e-6, "segment {i}");
        }
    }
}

#[test]
fn prism_sides_are_keyed_by_the_segment_as_given() {
    let f = Frame::world();
    let ccw = ell(4.0, 5.0, 1.0);
    let mut cw = ccw;
    cw.reverse();
    for p in [ccw, cw] {
        let b = primitives::prism(f, &p, 2.0, &tol()).unwrap();
        check_prism(&b, f, &p, 2.0);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn names_are_stable_under_size_and_placement(
        f in frames(),
        a in sizes(), b in sizes(), c in sizes(),
    ) {
        let t = tol();
        let world = Frame::world();
        check_block(&primitives::block(f, a, b, c, &t).unwrap(), f);
        let p = ell(a + 2.0, b + 2.0, 1.0);
        check_prism(&primitives::prism(f, &p, c, &t).unwrap(), f, &p, c);
        for ((kind, x), (_, y)) in all(world).into_iter().zip(all(f)) {
            prop_assert_eq!(all_names(&x), all_names(&y), "{}", kind);
        }
        // Edges and vertices too sit where their names say.
        let pairs = [
            (
                primitives::cone(world, 3.0, 1.0, 4.0, &t).unwrap(),
                primitives::cone(f, a + 1.0, a / 2.0, c, &t).unwrap(),
                DVec3::new(0.0, 0.0, 2.0),
                DVec3::new(0.0, 0.0, c / 2.0),
            ),
            (
                primitives::prism(world, &ell(4.0, 5.0, 1.0), 2.0, &t).unwrap(),
                primitives::prism(f, &ell(4.0, 5.0, 1.0), c, &t).unwrap(),
                DVec3::new(0.5, 0.5, 1.0),
                DVec3::new(0.5, 0.5, c / 2.0),
            ),
            (
                primitives::block(world, 2.0, 3.0, 4.0, &t).unwrap(),
                primitives::block(f, a, b, c, &t).unwrap(),
                DVec3::new(1.0, 1.5, 2.0),
                DVec3::new(a, b, c) / 2.0,
            ),
            (
                primitives::cylinder(world, 2.0, 5.0, &t).unwrap(),
                primitives::cylinder(f, a, c, &t).unwrap(),
                DVec3::new(0.0, 0.0, 2.5),
                DVec3::new(0.0, 0.0, c / 2.0),
            ),
            (
                primitives::sphere(world, 2.0, &t).unwrap(),
                primitives::sphere(f, a, &t).unwrap(),
                DVec3::ZERO,
                DVec3::ZERO,
            ),
            (
                primitives::torus(world, 5.0, 1.0, &t).unwrap(),
                primitives::torus(f, a + b + 1.0, a, &t).unwrap(),
                DVec3::ZERO,
                DVec3::ZERO,
            ),
        ];
        for (x, y, mx, my) in pairs {
            prop_assert_eq!(signs(&x, world, mx), signs(&y, f, my));
        }
    }

    #[test]
    fn merged_blocks_add_up(f in frames(), g in sizes(), a in sizes(), b in sizes(), c in sizes()) {
        let t = tol();
        let one = primitives::block(f, a, b, c, &t).unwrap().with_feature(1);
        let away = Frame { origin: f.origin + f.x * (a + g + 100.0), ..f };
        let two = primitives::block(away, c, a, b, &t).unwrap().with_feature(2);
        let both = Body::merge(&[one.clone(), two.clone()], &t).unwrap();
        prop_assert_eq!(both.check(&t), vec![]);
        prop_assert_eq!(both.shell_ids().len(), 2);
        prop_assert!(both.shell_ids().all(|s| !both.shell(s).unwrap().void));

        let mut names = all_names(&one);
        names.extend(all_names(&two));
        prop_assert_eq!(all_names(&both), names);

        let [p, q, m] = [&one, &two, &both].map(|x| mass_properties(x, 1e-12).unwrap());
        let near = |x: f64, y: f64| (x - y).abs() <= 1e-12 * y.abs();
        prop_assert!(near(m.volume, p.volume + q.volume), "{} {}", m.volume, p.volume + q.volume);
        prop_assert!(near(m.area, p.area + q.area), "{} {}", m.area, p.area + q.area);
        let centre = (p.centroid * p.volume + q.centroid * q.volume) / m.volume;
        prop_assert!(m.centroid.distance(centre) <= 1e-9);
        let shifted = |x: &mf_ops::MassProps| {
            let d = x.centroid - m.centroid;
            let outer = DMat3::from_cols(d * d.x, d * d.y, d * d.z);
            x.inertia + (DMat3::from_diagonal(DVec3::splat(d.length_squared())) - outer) * x.volume
        };
        let want = shifted(&p) + shifted(&q);
        let size = want.x_axis.length() + want.y_axis.length() + want.z_axis.length();
        prop_assert!(m.inertia.abs_diff_eq(want, 1e-10 * size));

        let lumps = both.bounding_box();
        prop_assert_eq!(lumps, one.bounding_box().union(&two.bounding_box()));
    }
}

#[test]
fn merging_copies_of_one_feature_renumbers_independently_of_order() {
    let t = tol();
    let at = |x: f64| {
        let mut f = Frame::world();
        f.origin.x = x;
        primitives::block(f, 1.0, 1.0, 1.0, &t)
            .unwrap()
            .with_feature(4)
    };
    let a = Body::merge(&[at(0.0), at(5.0)], &t).unwrap();
    let b = Body::merge(&[at(5.0), at(0.0)], &t).unwrap();
    assert_eq!(a.check(&t), vec![]);
    let places = |body: &Body| -> Vec<(FaceName, i64)> {
        face_names(body)
            .into_iter()
            .map(|(n, f)| {
                let v = body.edge(body.edges_of_face(f)[0]).unwrap().start;
                (n, (body.vertex(v).unwrap().point.x / 4.0).round() as i64)
            })
            .collect()
    };
    assert_eq!(places(&a), places(&b));
    assert_eq!(all_names(&a), all_names(&b));
    assert_eq!(all_names(&a).len(), 2 * all_names(&at(0.0)).len());
}

#[test]
fn features_are_set_once_and_names_survive_serialisation() {
    for (kind, b) in all(Frame::world()) {
        let tagged = b.with_feature(9);
        assert_eq!(tagged.check(&tol()), vec![], "{kind}");
        assert!(face_names(&tagged).keys().all(|n| n.origin.feature == 9));
        assert_eq!(tagged.with_feature(10), tagged);
        let text = serde_json::to_string(&tagged).unwrap();
        assert_eq!(serde_json::from_str::<Body>(&text).unwrap(), tagged);
    }
}
