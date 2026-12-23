//! Independent review cases for the boolean operations: bodies built straight
//! from the primitives and compared with volumes, areas and centroids derived
//! by hand, separately from the implementation's own tests and helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_1_SQRT_2, PI, SQRT_2};

use mf_math::{DVec3, Frame, Tol};
use mf_ops::{BooleanOptions, OpsError, intersect, mass_properties, primitives, subtract, union};
use mf_topo::Body;

fn tol() -> Tol {
    Tol::default()
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

fn block(o: [f64; 3], s: [f64; 3]) -> Body {
    primitives::block(at(o[0], o[1], o[2]), s[0], s[1], s[2], &tol()).unwrap()
}

fn cylinder(o: [f64; 3], r: f64, h: f64) -> Body {
    primitives::cylinder(at(o[0], o[1], o[2]), r, h, &tol()).unwrap()
}

type Op = fn(&Body, &Body, &Tol, &BooleanOptions) -> Result<Body, OpsError>;

fn apply(op: Op, a: &Body, b: &Body) -> Body {
    let r = op(a, b, &tol(), &BooleanOptions::default()).unwrap_or_else(|e| panic!("{e}"));
    let defects = r.check(&tol());
    assert!(defects.is_empty(), "{defects:?}");
    r
}

fn expect(what: &str, body: &Body, volume: f64, area: Option<f64>) -> DVec3 {
    let p = mass_properties(body, 1e-11).unwrap();
    println!(
        "{what}: volume {} (hand {volume}), area {} (hand {area:?})",
        p.volume, p.area
    );
    assert!(
        (p.volume - volume).abs() <= 1e-8 * volume,
        "{what}: volume {}",
        p.volume
    );
    if let Some(area) = area {
        assert!(
            (p.area - area).abs() <= 1e-8 * area,
            "{what}: area {}",
            p.area
        );
    }
    p.centroid
}

#[test]
fn l_bracket_from_two_blocks_sharing_four_planes() {
    let slab = block([0.0; 3], [40.0, 40.0, 10.0]);
    let leg = block([0.0; 3], [10.0, 40.0, 40.0]);
    let l = apply(union, &slab, &leg);
    // L section 700 with perimeter 160, extruded 40.
    let c = expect("L", &l, 28_000.0, Some(2.0 * 700.0 + 160.0 * 40.0));
    let want = DVec3::new(380_000.0 / 28_000.0, 20.0, 380_000.0 / 28_000.0);
    assert!(c.distance(want) < 1e-8, "{c:?}");
    assert_eq!(l.shell_ids().len(), 1);
    // The same L by cutting the corner out of a 40 cube.
    let cube = block([0.0; 3], [40.0, 40.0, 40.0]);
    let cut = apply(
        subtract,
        &cube,
        &block([10.0, 0.0, 10.0], [30.0, 40.0, 30.0]),
    );
    let c2 = expect("L by cutting", &cut, 28_000.0, Some(7_800.0));
    assert!(c2.distance(want) < 1e-8, "{c2:?}");
    // And the overlap of the two blocks is the 10 x 40 x 10 bar.
    let bar = apply(intersect, &slab, &leg);
    expect("bar", &bar, 4_000.0, Some(2.0 * 100.0 + 40.0 * 40.0));
}

#[test]
fn sphere_with_its_cap_sliced_off() {
    let ball = primitives::sphere(at(0.0, 0.0, 0.0), 5.0, &tol()).unwrap();
    let cutter = block([-10.0, -10.0, 3.0], [20.0, 20.0, 10.0]);
    let rest = apply(subtract, &ball, &cutter);
    // Cap of height 2: pi h2 (3 r - h) / 3 = 52 pi / 3; its area 2 pi r h.
    let c = expect("sliced ball", &rest, 448.0 * PI / 3.0, Some(96.0 * PI));
    assert!(c.x.abs() < 1e-8 && c.y.abs() < 1e-8 && c.z < 0.0, "{c:?}");
    let cap = apply(intersect, &ball, &cutter);
    expect("cap", &cap, 52.0 * PI / 3.0, Some(20.0 * PI + 16.0 * PI));
}

#[test]
fn half_cylinder() {
    let rod = cylinder([0.0; 3], 3.0, 10.0);
    let half = apply(
        intersect,
        &rod,
        &block([-5.0, 0.0, -1.0], [10.0, 5.0, 12.0]),
    );
    let c = expect(
        "half rod",
        &half,
        45.0 * PI,
        Some(30.0 * PI + 9.0 * PI + 60.0),
    );
    // Centroid of a half disc: 4 r / (3 pi) from the diameter.
    assert!(c.distance(DVec3::new(0.0, 4.0 / PI, 5.0)) < 1e-8, "{c:?}");
}

#[test]
fn plate_with_holes_boss_and_pocket() {
    let mut part = block([0.0; 3], [100.0, 60.0, 10.0]);
    for (x, y) in [(10.0, 10.0), (90.0, 10.0), (10.0, 50.0), (90.0, 50.0)] {
        part = apply(subtract, &part, &cylinder([x, y, -1.0], 3.0, 12.0));
    }
    part = apply(union, &part, &cylinder([50.0, 30.0, 10.0], 10.0, 20.0));
    let c = expect(
        "plate, holes, boss",
        &part,
        60_000.0 - 360.0 * PI + 2_000.0 * PI,
        Some(15_200.0 + 168.0 * PI + 400.0 * PI),
    );
    assert!(
        (c.x - 50.0).abs() < 1e-8 && (c.y - 30.0).abs() < 1e-8,
        "{c:?}"
    );
    assert_eq!(part.shell_ids().len(), 1);
    let shell = part.shell_ids().next().unwrap();
    assert_eq!(part.shell_genus(shell), Some(4));
    // A square pocket down through the boss and 5 into the plate.
    let pocket = block([44.0, 24.0, 5.0], [12.0, 12.0, 30.0]);
    let part = apply(subtract, &part, &pocket);
    expect(
        "with pocket",
        &part,
        60_000.0 + 1_640.0 * PI - 3_600.0,
        None,
    );
    assert_eq!(part.shell_ids().len(), 1);
}

#[test]
fn turned_post_on_a_cube() {
    // A 4 x 4 post turned 45 degrees about z, centred on (5, 5), from z = 5 to 15.
    let cube = block([0.0; 3], [10.0; 3]);
    let frame = Frame {
        origin: DVec3::new(5.0, 5.0 - 2.0 * SQRT_2, 5.0),
        x: DVec3::new(FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0),
        y: DVec3::new(-FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0),
        z: DVec3::Z,
    };
    let post = primitives::block(frame, 4.0, 4.0, 10.0, &tol()).unwrap();
    let both = apply(union, &cube, &post);
    // Cube 600, minus the 16 footprint on top, plus post sides 16 x 5 and its top 16.
    expect("cube and post", &both, 1_080.0, Some(600.0 + 80.0));
    let holed = apply(subtract, &cube, &post);
    // A blind square hole 5 deep: adds its four walls, floor replaces the opening.
    expect("cube minus post", &holed, 920.0, Some(600.0 + 80.0));
    expect(
        "overlap",
        &apply(intersect, &cube, &post),
        80.0,
        Some(32.0 + 80.0),
    );
}

#[test]
fn empty_results_are_errors_and_runs_repeat_exactly() {
    let a = block([0.0; 3], [2.0; 3]);
    let far = block([10.0, 0.0, 0.0], [2.0; 3]);
    let big = block([-1.0; 3], [5.0; 3]);
    let o = BooleanOptions::default();
    assert!(intersect(&a, &far, &tol(), &o).is_err());
    assert!(subtract(&a, &big, &tol(), &o).is_err());
    let rod = cylinder([1.0, 1.0, -1.0], 0.5, 4.0);
    let (first, second) = (apply(subtract, &a, &rod), apply(subtract, &a, &rod));
    let (p, q) = (
        mass_properties(&first, 1e-11).unwrap(),
        mass_properties(&second, 1e-11).unwrap(),
    );
    assert_eq!(p.volume.to_bits(), q.volume.to_bits());
    assert_eq!(p.area.to_bits(), q.area.to_bits());
    assert_eq!(first.face_ids().len(), second.face_ids().len());
}

#[test]
fn shapes_touching_a_cube_from_inside() {
    let cube = block([0.0; 3], [6.0; 3]);
    // A ball touching all six walls at points.
    let ball = primitives::sphere(at(3.0, 3.0, 3.0), 3.0, &tol()).unwrap();
    expect(
        "cube with ball",
        &apply(union, &cube, &ball),
        216.0,
        Some(216.0),
    );
    expect(
        "ball in cube",
        &apply(intersect, &cube, &ball),
        36.0 * PI,
        Some(36.0 * PI),
    );
    assert!(subtract(&cube, &ball, &tol(), &BooleanOptions::default()).is_err());
    // A rod touching four walls along lines, flush at both ends.
    let rod = cylinder([3.0, 3.0, 0.0], 3.0, 6.0);
    expect(
        "cube with rod",
        &apply(union, &cube, &rod),
        216.0,
        Some(216.0),
    );
    let inner = apply(intersect, &cube, &rod);
    expect(
        "rod in cube",
        &inner,
        54.0 * PI,
        Some(36.0 * PI + 18.0 * PI),
    );
    // The same rod 10 long: 4 of it stands proud of the top.
    let long = cylinder([3.0, 3.0, 0.0], 3.0, 10.0);
    let both = apply(union, &cube, &long);
    expect(
        "cube with long rod",
        &both,
        216.0 + 36.0 * PI,
        Some(216.0 + 24.0 * PI),
    );
    assert_eq!(both.shell_ids().len(), 1);
    expect(
        "long rod in cube",
        &apply(intersect, &cube, &long),
        54.0 * PI,
        None,
    );
}

#[test]
fn kissing_spheres() {
    let a = primitives::sphere(at(0.0, 0.0, 0.0), 2.0, &tol()).unwrap();
    let b = primitives::sphere(at(5.0, 0.0, 0.0), 3.0, &tol()).unwrap();
    let pair = apply(union, &a, &b);
    expect(
        "two balls",
        &pair,
        4.0 / 3.0 * PI * 35.0,
        Some(4.0 * PI * 13.0),
    );
    assert_eq!(pair.shell_ids().len(), 2);
    assert!(intersect(&a, &b, &tol(), &BooleanOptions::default()).is_err());
    expect(
        "first ball",
        &apply(subtract, &a, &b),
        32.0 * PI / 3.0,
        Some(16.0 * PI),
    );
    // One inside the other, touching at a point.
    let inner = primitives::sphere(at(1.0, 0.0, 0.0), 2.0, &tol()).unwrap();
    expect(
        "outer",
        &apply(union, &b_at_origin(), &inner),
        36.0 * PI,
        Some(36.0 * PI),
    );
    expect(
        "inner",
        &apply(intersect, &b_at_origin(), &inner),
        32.0 * PI / 3.0,
        None,
    );
}

fn b_at_origin() -> Body {
    primitives::sphere(at(0.0, 0.0, 0.0), 3.0, &tol()).unwrap()
}

#[test]
fn swallowed_body_keeps_its_names_on_shared_faces() {
    // A 10 cube inside a 20 x 10 x 10 block, five faces shared.
    let small = block([0.0; 3], [10.0; 3]).with_feature(1);
    let large = block([0.0; 3], [20.0, 10.0, 10.0]).with_feature(2);
    let both = apply(union, &small, &large);
    expect("swallowed", &both, 2_000.0, Some(1_000.0));
    let features: std::collections::BTreeSet<u64> = both
        .face_ids()
        .filter_map(|f| both.face(f).unwrap().name.map(|n| n.origin.feature))
        .collect();
    assert_eq!(features, [1, 2].into());
    // With merging on, faces cut only by the other body's outline heal.
    let merged = BooleanOptions {
        merge_faces: true,
        ..BooleanOptions::default()
    };
    let cube = block([0.0; 3], [6.0; 3]);
    let rod = cylinder([3.0, 3.0, 0.0], 3.0, 6.0);
    let healed = union(&cube, &rod, &tol(), &merged).unwrap();
    assert!(healed.check(&tol()).is_empty());
    expect("healed cube", &healed, 216.0, Some(216.0));
    assert_eq!(healed.face_ids().len(), 6);
}
