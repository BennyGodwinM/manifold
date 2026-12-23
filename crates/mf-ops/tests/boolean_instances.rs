//! Faces and edges that mirrored and patterned copies divide are one again
//! with `merge_instances`, under the name of the original.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::PI;

use boolean_common::*;
use mf_math::{DVec3, Transform};
use mf_ops::{BooleanOptions, mass_properties, subtract, union};
use mf_topo::name::instance_marker;
use mf_topo::{Body, FaceName, NameIndex, Resolution, Role, SubShapeName};

const MIRROR: u64 = 9;

fn healing() -> BooleanOptions {
    BooleanOptions {
        merge_faces: true,
        merge_instances: true,
        ..BooleanOptions::default()
    }
}

fn fuse(a: &Body, b: &Body) -> Body {
    let r = union(a, b, &tol(), &healing()).unwrap();
    assert!(r.check(&tol()).is_empty(), "{:?}", r.check(&tol()));
    r
}

/// `body` and its mirror image in the plane through the origin square to `n`.
fn mirrored(body: &Body, n: DVec3) -> Body {
    let image = body
        .with_instance(instance_marker(MIRROR, 0, 1))
        .mirrored(DVec3::ZERO, n, &tol())
        .unwrap();
    fuse(body, &image)
}

fn counts(body: &Body) -> (usize, usize, usize) {
    (
        body.face_ids().len(),
        body.edge_ids().len(),
        body.vertex_ids().len(),
    )
}

fn volume(what: &str, body: &Body, expected: f64) {
    let v = mass_properties(body, 1e-11).unwrap().volume;
    println!(
        "{what}: volume {v} (expected {expected}), {:?}",
        counts(body)
    );
    assert!((v - expected).abs() <= 1e-9 * expected, "{what}: {v}");
}

fn names(body: &Body) -> Vec<FaceName> {
    body.face_ids()
        .map(|f| body.face(f).unwrap().name.unwrap())
        .collect()
}

/// A plate with two holes, mirrored in its side plane x = 0.
fn plate(length: f64) -> (Body, Body) {
    let mut plate = block([0.0, 0.0, 0.0], [length, 60.0, 8.0]).with_feature(1);
    for (feature, y) in [(2, 15.0), (3, 45.0)] {
        let hole = cyl_z([30.0, y, -2.0], 5.0, 12.0).with_feature(feature);
        plate = run(subtract, &plate, &hole);
    }
    let both = mirrored(&plate, DVec3::X);
    (plate, both)
}

#[test]
fn mirrored_plate_has_whole_faces() {
    let (plate, both) = plate(100.0);
    // Top, bottom, two long sides, two ends and four holes; a box's 12 edges
    // and 3 per hole; 8 corners and 2 per hole.
    assert_eq!(counts(&both), (10, 24, 16));
    volume("mirrored plate", &both, 2.0 * (48_000.0 - 400.0 * PI));
    assert_eq!(both.shell_ids().len(), 1);
    // Every face of the original keeps its name on the joined face, also when
    // the plate grows.
    let longer = self::plate(130.0).1;
    // (Primitive face 0 lies in the mirror plane and is gone.)
    for name in names(&plate)
        .into_iter()
        .filter(|n| n.origin != (1, Role::Primitive, 0).into())
    {
        for body in [&both, &longer] {
            let found = NameIndex::new(body, &tol()).resolve(&SubShapeName::Face(name));
            assert!(matches!(found, Resolution::Exact(_)), "{name:?}: {found:?}");
        }
    }
    // Without the switch the halves stay apart.
    let image = plate
        .with_instance(instance_marker(MIRROR, 0, 1))
        .mirrored(DVec3::ZERO, DVec3::X, &tol())
        .unwrap();
    assert_eq!(run(union, &plate, &image).face_ids().len(), 14);
}

/// Pads of 10 x 10 x 5 side by side, the first the original, joined at the
/// places given.
fn pads(places: &[u32]) -> Body {
    let pad = block([0.0, 0.0, 0.0], [10.0, 10.0, 5.0]).with_feature(1);
    places.iter().fold(pad.clone(), |all, &i| {
        let shift = Transform::translation(DVec3::X * (10.0 * f64::from(i - 1)));
        let copy = pad
            .with_instance(instance_marker(MIRROR, i, 1))
            .transformed(&shift, &tol())
            .unwrap();
        fuse(&all, &copy)
    })
}

#[test]
fn touching_pads_are_one_box() {
    let three = pads(&[2, 3]);
    assert_eq!(counts(&three), (6, 12, 8));
    // All but the far end, which only the last pad has.
    let copied = |b: &Body| names(b).iter().filter(|n| n.origin.instance != 0).count();
    assert_eq!(copied(&three), 1);
    volume("three pads", &three, 1500.0);
    // The names do not change with the number of instances, nor with the
    // order the copies are joined in.
    let sorted = |b: &Body| {
        let mut n: Vec<_> = names(b)
            .into_iter()
            .filter(|n| n.origin.instance == 0)
            .collect();
        n.sort_unstable();
        n
    };
    assert_eq!(sorted(&three), sorted(&pads(&[2, 3, 4])));
    assert_eq!(sorted(&three), sorted(&pads(&[3, 2])));
}

#[test]
fn copies_apart_from_the_original_take_the_lowest_place() {
    // Places 3 and 4 touch each other but not the original.
    let body = pads(&[4, 3]);
    assert_eq!(body.face_ids().len(), 12);
    // The joined faces are those of place 3; only the far end of place 4 stays.
    let of = |i| {
        let marker = instance_marker(MIRROR, i, 1);
        names(&body)
            .iter()
            .filter(|n| n.origin.instance == marker)
            .count()
    };
    assert_eq!((of(3), of(4)), (5, 1));
    volume("separate pads", &body, 1500.0);
}

#[test]
fn half_cylinder_mirrored_is_whole() {
    let tool = block([-10.0, -10.0, -1.0], [10.0, 20.0, 12.0]).with_feature(2);
    let cylinder = cyl_z([0.0; 3], 4.0, 10.0).with_feature(1);
    let half = run(subtract, &cylinder, &tool);
    let whole = mirrored(&half, DVec3::X);
    // The wall with its seam, and the two ends.
    assert_eq!(counts(&whole), (3, 3, 2));
    volume("half cylinder", &whole, 160.0 * PI);
}

#[test]
fn half_hole_mirrored_is_a_hole() {
    let plate = block([0.0, -10.0, 0.0], [20.0, 20.0, 5.0]).with_feature(1);
    let drill = cyl_z([0.0, 0.0, -1.0], 4.0, 7.0).with_feature(2);
    let holed = run(subtract, &plate, &drill);
    let both = mirrored(&holed, DVec3::X);
    assert_eq!(counts(&both), (7, 15, 10));
    volume("half hole", &both, 4000.0 - 80.0 * PI);
}

#[test]
fn cylinder_mirrored_through_its_axis_stays_a_cylinder() {
    let cylinder = cyl_z([0.0; 3], 4.0, 10.0).with_feature(1);
    let same = mirrored(&cylinder, DVec3::X);
    assert_eq!(counts(&same), (3, 3, 2));
    volume("cylinder", &same, 160.0 * PI);
}

#[test]
fn face_names_of_the_original_survive_a_side_mirror() {
    let plate = block([0.0, 0.0, 0.0], [100.0, 60.0, 8.0]).with_feature(1);
    let both = mirrored(&plate, DVec3::X);
    assert_eq!(counts(&both), (6, 12, 8));
    let index = NameIndex::new(&both, &tol());
    let top = FaceName::new(1, Role::Primitive, 5);
    assert!(matches!(
        index.resolve(&SubShapeName::Face(top)),
        Resolution::Exact(_)
    ));
}
