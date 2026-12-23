//! Names of shell walls and of blends after patterns: unique, stable and with
//! the instance marker of the copy they belong to.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::collections::BTreeSet;

use boolean_common::*;
use mf_geom::Surface;
use mf_math::{DVec3, Transform};
use mf_ops::blend::BlendOptions;
use mf_ops::{OffsetOptions, fillet_edges, shell, union};
use mf_topo::name::instance_marker;
use mf_topo::{Body, FaceId, FaceName, NameIndex, Resolution, Role, SubShapeName};

/// The face looking up at height `z`.
fn top(body: &Body, z: f64) -> FaceId {
    let found: Vec<FaceId> = body
        .face_ids()
        .filter(|&id| {
            let f = body.face(id).unwrap();
            let Surface::Plane(p) = &f.surface else {
                return false;
            };
            let n = if f.reversed {
                -p.frame().z
            } else {
                p.frame().z
            };
            n.distance(DVec3::Z) < 1e-9 && (p.frame().origin.z - z).abs() < 1e-9
        })
        .collect();
    assert_eq!(found.len(), 1);
    found[0]
}

fn hollow(body: &Body, open: &[FaceId], t: f64, feature: u64) -> Body {
    let options = OffsetOptions {
        feature,
        ..OffsetOptions::default()
    };
    let r = shell(body, open, t, &tol(), &options).unwrap();
    assert!(r.check(&tol()).is_empty());
    r
}

fn names(body: &Body) -> Vec<FaceName> {
    body.face_ids()
        .map(|f| body.face(f).unwrap().name.unwrap())
        .collect()
}

/// Every face, edge and vertex has a name of its own that finds it.
fn all_resolve(body: &Body) {
    let index = NameIndex::new(body, &tol());
    let mut seen = BTreeSet::new();
    let faces = body
        .face_ids()
        .map(|f| SubShapeName::Face(*index.name_of_face(f).unwrap()));
    let edges = body
        .edge_ids()
        .map(|e| SubShapeName::Edge(index.name_of_edge(e).unwrap().clone()));
    let vertices = body
        .vertex_ids()
        .map(|v| SubShapeName::Vertex(index.name_of_vertex(v).unwrap().clone()));
    for name in faces.chain(edges).chain(vertices) {
        assert!(
            matches!(index.resolve(&name), Resolution::Exact(_)),
            "{name:?}"
        );
        assert!(seen.insert(name.clone()), "twice: {name:?}");
    }
}

/// The wall names, which must differ in more than their piece.
fn walls(body: &Body, feature: u64) -> Vec<FaceName> {
    let mut walls: Vec<FaceName> = names(body)
        .into_iter()
        .filter(|n| n.origin.role == Role::SHELL && n.origin.feature == feature)
        .collect();
    walls.sort_unstable();
    assert!(walls.iter().all(|n| n.piece == 0), "{walls:?}");
    walls
}

#[test]
fn two_shells_in_sequence() {
    let base = block([0.0; 3], [40.0, 30.0, 20.0]).with_feature(1);
    let build = |t: f64| {
        let first = hollow(&base, &[top(&base, 20.0)], t, 2);
        // A closed shell of the tray: every face of it grows a wall.
        let second = hollow(&first, &[], t / 8.0, 3);
        (first, second)
    };
    let (first, second) = build(4.0);
    assert_eq!(walls(&second, 2).len(), 5);
    assert_eq!(walls(&second, 3).len(), first.face_ids().len());
    all_resolve(&second);
    let thinner = build(3.0).1;
    assert_eq!(walls(&second, 2), walls(&thinner, 2));
    assert_eq!(walls(&second, 3), walls(&thinner, 3));
}

#[test]
fn shell_after_a_boss() {
    let base = block([0.0; 3], [40.0, 30.0, 10.0]).with_feature(1);
    // The boss's faces have the same element numbers as the block's.
    let boss = block([10.0, 10.0, 10.0], [10.0, 10.0, 8.0]).with_feature(2);
    let both = run(union, &base, &boss);
    let build = |t: f64| hollow(&both, &[top(&both, 18.0)], t, 3);
    let body = build(1.0);
    all_resolve(&body);
    let found = walls(&body, 3);
    assert_eq!(found.len(), both.face_ids().len() - 1);
    assert_eq!(found, walls(&build(1.5), 3));
    // The block's walls are named as before the boss was there.
    let without = walls(&hollow(&base, &[], 1.0, 3), 3);
    assert!(without.iter().all(|n| found.contains(n)), "{found:?}");
    // A name stored with the plain element still finds its walls.
    let index = NameIndex::new(&body, &tol());
    let mut old = FaceName::new(3, Role::SHELL, 1);
    old.piece = 2;
    let Resolution::Moved(candidates) = index.resolve(&SubShapeName::Face(old)) else {
        panic!("not found");
    };
    assert_eq!(candidates.len(), 2);
}

/// A plate with a boss and a patterned copy of the boss.
fn bosses() -> Body {
    let plate = block([0.0; 3], [60.0, 20.0, 5.0]).with_feature(1);
    let boss = block([5.0, 5.0, 5.0], [10.0, 10.0, 6.0]).with_feature(2);
    let copy = boss
        .with_instance(instance_marker(7, 2, 1))
        .transformed(&Transform::translation(DVec3::X * 30.0), &tol())
        .unwrap();
    run(union, &run(union, &plate, &boss), &copy)
}

fn instances(body: &Body, role: Role) -> usize {
    names(body)
        .iter()
        .filter(|n| n.origin.instance == instance_marker(7, 2, 1) && n.origin.role == role)
        .count()
}

#[test]
fn shell_after_a_pattern_keeps_instances() {
    let body = bosses();
    let before = instances(&body, Role::Primitive);
    assert_eq!(before, 5);
    let hollowed = hollow(&body, &[], 1.0, 8);
    all_resolve(&hollowed);
    assert_eq!(instances(&hollowed, Role::Primitive), before);
    // Each wall of the copy is the copy's.
    assert_eq!(instances(&hollowed, Role::SHELL), before);
    assert_eq!(walls(&hollowed, 8).len(), body.face_ids().len());
}

#[test]
fn fillet_after_a_pattern_keeps_instances() {
    let body = bosses();
    // The four upright edges of each boss.
    let upright: Vec<_> = body
        .edge_ids()
        .filter(|&e| {
            let e = body.edge(e).unwrap();
            let (a, b) = (
                body.vertex(e.start).unwrap().point,
                body.vertex(e.end).unwrap().point,
            );
            (a.z - b.z).abs() > 5.5 && a.z.min(b.z) > 4.0
        })
        .collect();
    assert_eq!(upright.len(), 8);
    let r = fillet_edges(
        &body,
        &upright,
        1.0,
        &tol(),
        &BlendOptions {
            feature: 9,
            ..BlendOptions::default()
        },
    )
    .unwrap();
    assert!(r.check(&tol()).is_empty());
    all_resolve(&r);
    assert_eq!(instances(&r, Role::Primitive), 5);
    // Eight blends, told apart by their edges and not by piece numbers.
    let blends: Vec<FaceName> = names(&r)
        .into_iter()
        .filter(|n| n.origin.role == Role::FILLET)
        .collect();
    assert_eq!(blends.len(), 8);
    assert!(blends.iter().all(|n| n.piece == 0), "{blends:?}");
}
