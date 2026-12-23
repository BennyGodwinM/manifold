//! Canonical pieces, lookup and serialisation of names on hand-built bodies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::{PI, TAU};

use common::*;
use mf_geom::{Circle2, Circle3, Curve2, Curve3, Cylinder, Line3, ParamCurve, Plane, Surface};
use mf_math::{DVec2, DVec3, Frame, Transform};
use mf_topo::*;
use proptest::prelude::*;

const R: f64 = 2.0;
const H: f64 = 5.0;

/// A cylinder whose side is two half faces of one origin, so that the halves
/// share two edges. `order` permutes the six edges and `faces` the four faces.
fn split_cylinder(f: Frame, order: [usize; 6], faces: [usize; 4]) -> Body {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let local = |x: f64, z: f64| f.point_to_world(DVec3::new(x, 0.0, z));
    let p = [local(R, 0.0), local(-R, 0.0), local(R, H), local(-R, H)];
    let v: Vec<VertexId> = p.iter().map(|&p| b.vertex(p)).collect();
    let top = Frame {
        origin: f.origin + f.z * H,
        ..f
    };
    // Bottom arcs 0, 1; top arcs 2, 3; lines 4, 5.
    let mut e = [EdgeId(0); 6];
    for i in order {
        e[i] = if i < 4 {
            let frame = if i < 2 { f } else { top };
            let (from, to) = [(0, 1), (1, 0), (2, 3), (3, 2)][i];
            let lo = PI * (i % 2) as f64;
            let circle = Curve3::Circle(Circle3::new(frame, R).unwrap());
            b.edge(circle, span(lo, lo + PI), v[from], v[to])
        } else {
            let (from, to) = [(0, 2), (1, 3)][i - 4];
            let line = Curve3::Line(Line3::through(p[from], p[to]).unwrap());
            b.edge(line, span(0.0, H), v[from], v[to])
        };
    }
    let uv = DVec2::new;
    let arc = |lo: f64| {
        let c = Circle2::new(DVec2::ZERO, DVec2::X, R, false).unwrap();
        (Curve2::Circle(c), span(lo, lo + PI))
    };
    let side = Surface::Cylinder(Cylinder::new(f, R).unwrap());
    let bottom = Frame {
        y: -f.y,
        z: -f.z,
        ..f
    };
    for which in faces {
        let (surface, name) = match which {
            0 | 1 => (side.clone(), FaceName::new(1, Role::Side, 0)),
            2 => (
                Surface::Plane(Plane::new(bottom)),
                FaceName::new(1, Role::StartCap, 0),
            ),
            _ => (
                Surface::Plane(Plane::new(top)),
                FaceName::new(1, Role::EndCap, 0),
            ),
        };
        let face = b.face(surface, false, Some(name));
        let loop_ = match which {
            0 => vec![
                use_edge(e[0], false, line2(uv(0.0, 0.0), uv(PI, 0.0))),
                use_edge(e[5], false, line2(uv(PI, 0.0), uv(PI, H))),
                use_edge(e[2], true, line2(uv(PI, H), uv(0.0, H))),
                use_edge(e[4], true, line2(uv(0.0, H), uv(0.0, 0.0))),
            ],
            1 => vec![
                use_edge(e[1], false, line2(uv(PI, 0.0), uv(TAU, 0.0))),
                use_edge(e[4], false, line2(uv(TAU, 0.0), uv(TAU, H))),
                use_edge(e[3], true, line2(uv(TAU, H), uv(PI, H))),
                use_edge(e[5], true, line2(uv(PI, H), uv(PI, 0.0))),
            ],
            2 => vec![
                use_edge(e[1], true, arc(0.0)),
                use_edge(e[0], true, arc(PI)),
            ],
            _ => vec![
                use_edge(e[2], false, arc(0.0)),
                use_edge(e[3], false, arc(PI)),
            ],
        };
        b.add_loop(face, loop_);
    }
    b.build(&tol()).unwrap()
}

/// Every sub-shape's name with a point that says where it is, sorted by name.
fn located(body: &Body) -> Vec<(SubShapeName, [f64; 3])> {
    let index = NameIndex::new(body, &tol());
    let mut out = Vec::new();
    for f in body.face_ids() {
        let points: Vec<DVec3> = body
            .edges_of_face(f)
            .iter()
            .map(|&e| {
                let e = body.edge(e).unwrap();
                e.curve.eval(e.range.mid())
            })
            .collect();
        let centre = points.iter().copied().sum::<DVec3>() / points.len() as f64;
        let name = *index.name_of_face(f).unwrap();
        assert_eq!(index.face_by_name(&name), Some(f));
        out.push((SubShapeName::Face(name), centre));
    }
    for e in body.edge_ids() {
        let name = index.name_of_edge(e).unwrap().clone();
        assert_eq!(index.edge_by_name(&name), Some(e));
        let edge = body.edge(e).unwrap();
        out.push((SubShapeName::Edge(name), edge.curve.eval(edge.range.mid())));
    }
    for v in body.vertex_ids() {
        let name = index.name_of_vertex(v).unwrap().clone();
        assert_eq!(index.vertex_by_name(&name), Some(v));
        out.push((SubShapeName::Vertex(name), body.vertex(v).unwrap().point));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.into_iter()
        .map(|(n, p)| (n, p.to_array().map(|x| (x * 1e6).round() / 1e6)))
        .collect()
}

#[test]
fn pieces_do_not_depend_on_construction_order() {
    let f = Frame::world();
    let want = located(&split_cylinder(f, [0, 1, 2, 3, 4, 5], [0, 1, 2, 3]));
    for (order, faces) in [
        ([5, 4, 3, 2, 1, 0], [3, 2, 1, 0]),
        ([2, 5, 0, 4, 1, 3], [1, 3, 0, 2]),
        ([1, 0, 3, 2, 5, 4], [1, 0, 3, 2]),
    ] {
        assert_eq!(located(&split_cylinder(f, order, faces)), want);
    }
    // All names differ, and the two half faces are pieces 1 and 2.
    assert!(want.windows(2).all(|w| w[0].0 != w[1].0));
    let halves: Vec<u32> = want
        .iter()
        .filter_map(|(n, _)| match n {
            SubShapeName::Face(n) if n.origin.role == Role::Side => Some(n.piece),
            _ => None,
        })
        .collect();
    assert_eq!(halves, [1, 2]);
}

#[test]
fn two_edges_between_the_same_faces_get_distinct_pieces() {
    let b = split_cylinder(Frame::world(), [0, 1, 2, 3, 4, 5], [0, 1, 2, 3]);
    let index = NameIndex::new(&b, &tol());
    // The two straight edges are between the two halves.
    let [a, c] = [EdgeId(4), EdgeId(5)].map(|e| index.name_of_edge(e).unwrap().clone());
    assert_eq!(a.faces, c.faces);
    assert_ne!(a.faces[0], a.faces[1]);
    let mut pieces = [a.piece, c.piece];
    pieces.sort_unstable();
    assert_eq!(pieces, [1, 2]);
}

/// The body with its faces, edges and vertices renumbered back to front.
fn backwards(b: &Body) -> Body {
    let mut d = b.data().clone();
    let [nf, ne, nv] = [d.faces.len(), d.edges.len(), d.vertices.len()].map(|n| n as u32 - 1);
    d.faces.reverse();
    d.edges.reverse();
    d.vertices.reverse();
    for l in &mut d.loops {
        l.face.0 = nf - l.face.0;
    }
    for f in d.shells.iter_mut().flat_map(|s| &mut s.faces) {
        f.0 = nf - f.0;
    }
    for e in &mut d.edges {
        (e.start.0, e.end.0) = (nv - e.start.0, nv - e.end.0);
    }
    for c in &mut d.coedges {
        c.edge = c.edge.map(|e| EdgeId(ne - e.0));
        c.vertex = c.vertex.map(|v| VertexId(nv - v.0));
    }
    Body::try_from(d).unwrap()
}

#[test]
fn a_cube_of_one_origin_numbers_its_faces_geometrically() {
    let mut d = cube().data().clone();
    for f in &mut d.faces {
        f.name = Some(FaceName::new(1, Role::Blend, 0));
    }
    let b = Body::try_from(d).unwrap();
    let a = b.with_canonical_pieces(&tol());
    assert_eq!(a.check(&tol()), vec![]);
    let other = backwards(&b).with_canonical_pieces(&tol());
    assert_eq!(located(&a), located(&other));
}

#[test]
fn equal_names_are_a_defect() {
    let mut d = cube().data().clone();
    d.faces[0].name = Some(FaceName::new(1, Role::Side, 0));
    d.faces[1].name = d.faces[0].name;
    assert_eq!(defects(d), [DefectKind::DuplicateName]);
}

#[test]
fn unnamed_faces_leave_their_edges_unnamed() {
    let b = cube();
    let index = NameIndex::new(&b, &tol());
    assert!(b.face_ids().all(|f| index.name_of_face(f).is_none()));
    assert!(b.edge_ids().all(|e| index.name_of_edge(e).is_none()));
    assert!(b.vertex_ids().all(|v| index.name_of_vertex(v).is_none()));
    assert!(index.name_of_face(FaceId(99)).is_none());
}

#[test]
fn rigid_motion_keeps_every_name_on_its_sub_shape() {
    let b = split_cylinder(Frame::world(), [0, 1, 2, 3, 4, 5], [0, 1, 2, 3]);
    let t = Transform::rotation(DVec3::new(1.0, 2.0, 3.0), 2.5)
        .unwrap()
        .then(&Transform::translation(DVec3::new(4.0, -5.0, 6.0)));
    let moved = b.transformed(&t, &tol()).unwrap();
    let (old, new) = (NameIndex::new(&b, &tol()), NameIndex::new(&moved, &tol()));
    for f in b.face_ids() {
        assert_eq!(old.name_of_face(f), new.name_of_face(f));
    }
    for e in b.edge_ids() {
        assert_eq!(old.name_of_edge(e), new.name_of_edge(e));
    }
    for v in b.vertex_ids() {
        assert_eq!(old.name_of_vertex(v), new.name_of_vertex(v));
    }
}

#[test]
fn resolve_reports_exact_moved_and_lost() {
    let b = split_cylinder(Frame::world(), [0, 1, 2, 3, 4, 5], [0, 1, 2, 3]);
    let index = NameIndex::new(&b, &tol());
    let face = *index.name_of_face(FaceId(0)).unwrap();
    let edge = index.name_of_edge(EdgeId(4)).unwrap().clone();
    let vertex = index.name_of_vertex(VertexId(0)).unwrap().clone();
    assert_eq!(
        index.resolve(&SubShapeName::Face(face)),
        Resolution::Exact(SubShapeId::Face(FaceId(0)))
    );
    assert_eq!(
        index.resolve(&SubShapeName::Edge(edge.clone())),
        Resolution::Exact(SubShapeId::Edge(EdgeId(4)))
    );
    assert_eq!(
        index.resolve(&SubShapeName::Vertex(vertex.clone())),
        Resolution::Exact(SubShapeId::Vertex(VertexId(0)))
    );

    let gone = FaceName { piece: 9, ..face };
    let Resolution::Moved(halves) = index.resolve(&SubShapeName::Face(gone)) else {
        panic!("expected a moved face");
    };
    assert_eq!(halves.len(), 2);
    let moved = EdgeName {
        piece: 9,
        ..edge.clone()
    };
    let Resolution::Moved(lines) = index.resolve(&SubShapeName::Edge(moved)) else {
        panic!("expected a moved edge");
    };
    assert_eq!(lines.len(), 2);
    let moved = VertexName { piece: 9, ..vertex };
    assert!(matches!(
        index.resolve(&SubShapeName::Vertex(moved)),
        Resolution::Moved(v) if !v.is_empty()
    ));

    let other = FaceName::new(2, Role::Side, 0);
    for name in [
        SubShapeName::Face(other),
        SubShapeName::Edge(EdgeName::new(other, face, 0)),
        SubShapeName::Vertex(VertexName::new(vec![other, face], 0)),
    ] {
        assert_eq!(index.resolve(&name), Resolution::Lost);
    }
}

#[test]
fn names_and_named_bodies_round_trip() {
    let b = split_cylinder(Frame::world(), [0, 1, 2, 3, 4, 5], [0, 1, 2, 3]);
    let text = serde_json::to_string(&b).unwrap();
    assert_eq!(serde_json::from_str::<Body>(&text).unwrap(), b);
    let mut names: Vec<SubShapeName> = located(&b).into_iter().map(|x| x.0).collect();
    names.push(SubShapeName::Face(FaceName::new(
        u64::MAX,
        Role::Other(u16::MAX),
        u64::MAX,
    )));
    for n in names {
        let text = serde_json::to_string(&n).unwrap();
        assert_eq!(serde_json::from_str::<SubShapeName>(&text).unwrap(), n);
    }
    let compact = serde_json::to_string(&FaceName::new(7, Role::Side, 3)).unwrap();
    assert_eq!(compact, "[7,3,3,0]");
}

#[test]
fn malformed_names_are_errors() {
    for text in [
        r#"{"Face":[1,9,0,0]}"#,
        r#"{"Face":[1,131072,0,0]}"#,
        r#"{"Face":[1,0,0]}"#,
        r#"{"Face":[-1,0,0,0]}"#,
        r#"{"Face":[1,0,0,4294967296]}"#,
        r#"{"Edge":[[[2,0,0,0],[1,0,0,0]],0]}"#,
        r#"{"Edge":[[[1,0,0,0]],0]}"#,
        r#"{"Vertex":[[],0]}"#,
        r#"{"Vertex":[[[1,0,0,0],[1,0,0,0]],0]}"#,
        r#"{"Vertex":[[[2,0,0,0],[1,0,0,0]],0]}"#,
        r#"{"Body":[]}"#,
        "null",
    ] {
        assert!(
            serde_json::from_str::<SubShapeName>(text).is_err(),
            "{text}"
        );
    }
}

#[test]
fn bodies_saved_with_the_old_tag_field_still_load() {
    let mut json = serde_json::to_value(cube()).unwrap();
    for list in ["faces", "edges"] {
        for item in json[list].as_array_mut().unwrap() {
            let item = item.as_object_mut().unwrap();
            item.remove("name");
            item.insert("tag".into(), serde_json::json!({"feature": 1, "index": 2}));
        }
    }
    assert_eq!(serde_json::from_value::<Body>(json).unwrap(), cube());
}

#[test]
fn merging_needs_bodies_of_one_kind() {
    let sheet = try_build(Frame::world(), DVec3::splat(1.0), None, BodyKind::Sheet).unwrap();
    assert_eq!(
        Body::merge(&[cube(), sheet.clone()], &tol()),
        Err(TopoError::MixedKinds)
    );
    assert_eq!(Body::merge(&[], &tol()), Err(TopoError::NothingToMerge));
    let two = Body::merge(&[sheet.clone(), sheet], &tol()).unwrap();
    assert_eq!(two.shell_ids().len(), 2);
}

#[test]
fn a_tiny_lump_far_from_a_large_one_keeps_its_orientation() {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let f = Frame::world();
    add_box(&mut b, f, DVec3::ZERO, DVec3::splat(1000.0), None, false);
    add_box(
        &mut b,
        f,
        DVec3::splat(1e5),
        DVec3::splat(0.01),
        Some(0.003),
        false,
    );
    let body = b.build(&tol()).unwrap();
    assert!(body.shell_ids().all(|s| !body.shell(s).unwrap().void));
}

/// A cylinder whose side is split at the angles `cuts` (the last one a full
/// turn after the first) into faces of one origin on one surface.
fn sectors(f: Frame, cuts: &[f64]) -> Body {
    let n = cuts.len() - 1;
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let top = Frame {
        origin: f.origin + f.z * H,
        ..f
    };
    let at = |a: f64, z: f64| f.point_to_world(DVec3::new(R * a.cos(), R * a.sin(), z));
    let low: Vec<VertexId> = cuts[..n].iter().map(|&a| b.vertex(at(a, 0.0))).collect();
    let high: Vec<VertexId> = cuts[..n].iter().map(|&a| b.vertex(at(a, H))).collect();
    let (mut bottom_arcs, mut top_arcs, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        let j = (i + 1) % n;
        let range = span(cuts[i], cuts[i + 1]);
        let circle = |frame| Curve3::Circle(Circle3::new(frame, R).unwrap());
        bottom_arcs.push(b.edge(circle(f), range, low[i], low[j]));
        top_arcs.push(b.edge(circle(top), range, high[i], high[j]));
        let line = Line3::through(at(cuts[i], 0.0), at(cuts[i], H)).unwrap();
        lines.push(b.edge(Curve3::Line(line), span(0.0, H), low[i], high[i]));
    }
    let arc = |lo: f64, hi: f64| {
        let c = Circle2::new(DVec2::ZERO, DVec2::X, R, false).unwrap();
        (Curve2::Circle(c), span(lo, hi))
    };
    let side = Surface::Cylinder(Cylinder::new(f, R).unwrap());
    let uv = DVec2::new;
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, z) = (cuts[i], cuts[i + 1]);
        let face = b.face(side.clone(), false, Some(FaceName::new(1, Role::Side, 0)));
        b.add_loop(
            face,
            vec![
                use_edge(bottom_arcs[i], false, line2(uv(a, 0.0), uv(z, 0.0))),
                use_edge(lines[j], false, line2(uv(z, 0.0), uv(z, H))),
                use_edge(top_arcs[i], true, line2(uv(z, H), uv(a, H))),
                use_edge(lines[i], true, line2(uv(a, H), uv(a, 0.0))),
            ],
        );
    }
    let under = Frame {
        y: -f.y,
        z: -f.z,
        ..f
    };
    let name = Some(FaceName::new(1, Role::StartCap, 0));
    let face = b.face(Surface::Plane(Plane::new(under)), false, name);
    let loop_ = (0..n)
        .rev()
        .map(|i| use_edge(bottom_arcs[i], true, arc(-cuts[i + 1], -cuts[i])))
        .collect();
    b.add_loop(face, loop_);
    let name = Some(FaceName::new(1, Role::EndCap, 0));
    let face = b.face(Surface::Plane(Plane::new(top)), false, name);
    let loop_ = (0..n)
        .map(|i| use_edge(top_arcs[i], false, arc(cuts[i], cuts[i + 1])))
        .collect();
    b.add_loop(face, loop_);
    b.build(&tol()).unwrap()
}

fn side(piece: u32) -> SubShapeName {
    SubShapeName::Face(FaceName {
        piece,
        ..FaceName::new(1, Role::Side, 0)
    })
}

/// Every name of a body.
fn names(b: &Body) -> Vec<SubShapeName> {
    located(b).into_iter().map(|x| x.0).collect()
}

fn touches_side(n: &SubShapeName) -> bool {
    let side = |f: &FaceName| f.origin.role == Role::Side;
    match n {
        SubShapeName::Face(f) => side(f),
        SubShapeName::Edge(e) => e.faces.iter().any(side),
        SubShapeName::Vertex(v) => v.faces.iter().any(side),
    }
}

#[test]
fn a_reference_never_resolves_silently_across_a_split_or_a_join() {
    let f = Frame::world();
    let one = sectors(f, &[0.0, TAU]);
    let two = sectors(f, &[0.0, PI, TAU]);
    let [i1, i2] = [&one, &two].map(|b| NameIndex::new(b, &tol()));

    // 1 -> 2: everything on the split face is reported as moved.
    let Resolution::Moved(both) = i2.resolve(&side(0)) else {
        panic!("a lone face must not resolve to one of two");
    };
    assert_eq!(both.len(), 2);
    for n in names(&one).iter().filter(|n| touches_side(n)) {
        assert!(matches!(i2.resolve(n), Resolution::Moved(_)), "{n:?}");
    }
    // 2 -> 1: likewise, with the one survivor as candidate.
    for piece in [1, 2] {
        let Resolution::Moved(survivor) = i1.resolve(&side(piece)) else {
            panic!("a piece must not resolve to the joined face");
        };
        assert_eq!(survivor.len(), 1);
    }
    for n in names(&two).iter().filter(|n| touches_side(n)) {
        assert!(matches!(i1.resolve(n), Resolution::Moved(_)), "{n:?}");
    }
    // The seam of the whole face finds the two lines that replace it.
    let seam = names(&one)
        .into_iter()
        .find(|n| matches!(n, SubShapeName::Edge(e) if e.faces[0] == e.faces[1]))
        .unwrap();
    assert!(matches!(i2.resolve(&seam), Resolution::Moved(e) if e.len() == 2));
}

#[test]
fn a_third_piece_sorting_last_leaves_the_first_two_alone() {
    let f = Frame::world();
    let two = sectors(f, &[0.0, PI, TAU]);
    let three = sectors(f, &[0.0, PI, 1.5 * PI, TAU]);
    let [i2, i3] = [&two, &three].map(|b| NameIndex::new(b, &tol()));
    // Sector i of each body is face i and piece i + 1.
    for (index, count) in [(&i2, 2), (&i3, 3)] {
        for i in 0..count {
            assert_eq!(
                index.resolve(&side(i + 1)),
                Resolution::Exact(SubShapeId::Face(FaceId(i)))
            );
        }
    }
    assert!(matches!(i2.resolve(&side(3)), Resolution::Moved(all) if all.len() == 2));
    assert!(matches!(i3.resolve(&side(0)), Resolution::Moved(all) if all.len() == 3));
}

#[test]
fn with_feature_leaves_unique_names_and_renumbers_what_it_joins() {
    let split = sectors(Frame::world(), &[0.0, PI, TAU]);
    let pieces = |b: &Body| -> Vec<(u64, u32)> {
        b.face_ids()
            .map(|f| b.face(f).unwrap().name.unwrap())
            .map(|n| (n.origin.feature, n.piece))
            .collect()
    };
    // Nothing has feature 0, so nothing changes.
    assert_eq!(split.with_feature(8), split);
    let mut d = split.data().clone();
    for f in &mut d.faces {
        f.name.as_mut().unwrap().origin.feature = 0;
    }
    // Arbitrary unique pieces survive as long as no two origins are joined.
    d.faces[2].name.as_mut().unwrap().piece = 7;
    let loose = Body::try_from(d.clone()).unwrap().with_feature(8);
    assert_eq!(pieces(&loose), [(8, 1), (8, 2), (8, 7), (8, 0)]);
    // A side of feature 0 and one of feature 8 become one origin.
    d.faces[0].name = Some(FaceName::new(0, Role::Side, 0));
    d.faces[1].name = Some(FaceName::new(8, Role::Side, 0));
    let joined = Body::try_from(d).unwrap().with_feature(8);
    assert_eq!(pieces(&joined), [(8, 1), (8, 2), (8, 7), (8, 0)]);
    assert_eq!(joined.check(&tol()), vec![]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn pieces_of_a_split_face_follow_the_body(
        axis in prop::array::uniform3(-1.0f64..1.0),
        angle in -6.0f64..6.0,
        shift in prop::array::uniform3(-200.0f64..200.0),
        // Sometimes the first cut is such that a face is centred on the seam.
        start in prop_oneof![-3.0f64..3.0, Just(-0.8), Just(0.0)],
    ) {
        let cuts = [start, start + 1.6, start + 3.0, start + 4.1, start + TAU];
        let b = sectors(Frame::world(), &cuts);
        let t = Transform::rotation(DVec3::from_array(axis) + DVec3::new(0.0, 0.0, 1.5), angle)
            .unwrap()
            .then(&Transform::translation(DVec3::from_array(shift)));
        let moved = b.transformed(&t, &tol()).unwrap().with_canonical_pieces(&tol());
        let elsewhere = sectors(Frame::world().transformed(&t, &tol()).unwrap(), &cuts);
        for f in b.face_ids() {
            let name = b.face(f).unwrap().name;
            prop_assert_eq!(moved.face(f).unwrap().name, name);
            prop_assert_eq!(elsewhere.face(f).unwrap().name, name);
        }
    }
}
