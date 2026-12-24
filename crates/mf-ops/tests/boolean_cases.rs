//! Sequences of operations, names, determinism and known-hard cases.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::PI;
use std::time::Instant;

use boolean_common::*;
use mf_math::DVec3;
use mf_ops::Cause;
use mf_ops::{BooleanOptions, OpsError, intersect, subtract, union};
use mf_topo::{Body, FaceName, NameIndex, Resolution, Role, SubShapeName};

#[test]
fn twenty_holes_in_a_plate() {
    let mut plate = block([0.0; 3], [100.0, 80.0, 4.0]);
    let start = Instant::now();
    for i in 0..20u32 {
        let x = 10.0 + 20.0 * f64::from(i % 5);
        let y = 10.0 + 20.0 * f64::from(i / 5);
        let tool = cyl_z([x, y, -1.0], 3.0, 6.0).with_feature(u64::from(i) + 2);
        plate = run(subtract, &plate, &tool);
    }
    println!("20 holes: {:?}", start.elapsed());
    let v = 32_000.0 - 20.0 * PI * 9.0 * 4.0;
    let area = 2.0 * 8000.0 + 360.0 * 4.0 - 40.0 * PI * 9.0 + 20.0 * 2.0 * PI * 3.0 * 4.0;
    close("plate", &plate, v, area);
    assert_eq!(plate.face_ids().len(), 26);
    let shell = plate.shell_ids().next().unwrap();
    assert_eq!(plate.shell_genus(shell), Some(20));
}

#[test]
fn chain_of_ten_blocks() {
    let mut body = block([0.0; 3], [4.0, 3.0, 2.0]);
    for i in 1..10 {
        let s = f64::from(i);
        body = run(
            union,
            &body,
            &block([3.0 * s, 0.5 * s, 0.25 * s], [4.0, 3.0, 2.0]),
        );
    }
    // Each block overlaps only the one before it, by 1 x 2.5 x 1.75.
    let v = 10.0 * 24.0 - 9.0 * 4.375;
    let one = 2.0 * (12.0 + 8.0 + 6.0);
    let shared = 2.0 * (2.5 + 1.75 + 2.5 * 1.75);
    close("chain", &body, v, 10.0 * one - 9.0 * shared);
    assert_eq!(body.shell_ids().len(), 1);
}

/// Every face, edge and vertex has a name that resolves to itself.
fn resolves(body: &Body) {
    let index = NameIndex::new(body, &tol());
    for f in body.face_ids() {
        let n = *index.name_of_face(f).unwrap();
        assert_eq!(index.face_by_name(&n), Some(f));
        assert!(matches!(
            index.resolve(&SubShapeName::Face(n)),
            Resolution::Exact(_)
        ));
    }
    for e in body.edge_ids() {
        let n = index.name_of_edge(e).unwrap().clone();
        assert_eq!(index.edge_by_name(&n), Some(e), "{n:?}");
    }
    for v in body.vertex_ids() {
        let n = index.name_of_vertex(v).unwrap().clone();
        assert_eq!(index.vertex_by_name(&n), Some(v), "{n:?}");
    }
}

fn names(body: &Body) -> Vec<FaceName> {
    let mut out: Vec<FaceName> = body
        .face_ids()
        .map(|f| body.face(f).unwrap().name.unwrap())
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn faces_keep_their_names() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]).with_feature(1);
    let b = cyl_z([5.0, 5.0, -1.0], 2.0, 7.0).with_feature(2);
    let r = run(subtract, &a, &b);
    let mut wanted = names(&a);
    wanted.push(FaceName::new(2, Role::Primitive, 0));
    assert_eq!(names(&r), wanted);
    resolves(&r);
}

#[test]
fn a_split_face_has_two_pieces() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]).with_feature(1);
    // A slot across the top.
    let b = block([4.0, -1.0, 3.0], [2.0, 12.0, 4.0]).with_feature(2);
    let r = run(subtract, &a, &b);
    let top = FaceName::new(1, Role::Primitive, 5);
    let pieces: Vec<u32> = names(&r)
        .iter()
        .filter(|n| n.origin == top.origin)
        .map(|n| n.piece)
        .collect();
    assert_eq!(pieces, [1, 2]);
    resolves(&r);
}

#[test]
fn repeated_runs_are_identical() {
    let a = block([0.0; 3], [10.0, 10.0, 10.0]);
    let b = sphere([0.3, 9.0, 8.0], 4.0);
    for op in [union, subtract, intersect] {
        assert_eq!(run(op, &a, &b), run(op, &a, &b));
    }
}

fn outcome(r: Result<Body, OpsError>, volume: f64) -> Result<(), String> {
    match r {
        Ok(body) => {
            assert!(body.check(&tol()).is_empty());
            let got = mf_ops::mass_properties(&body, 1e-11).unwrap().volume;
            println!("volume {got} (expected {volume})");
            assert!((got - volume).abs() <= 1e-7 * volume);
            Ok(())
        }
        Err(e) => {
            println!("declined: {e}");
            Err(e.to_string())
        }
    }
}

#[test]
fn steinmetz_solid() {
    let r = 2.0;
    let a = cyl_z([0.0, 0.0, -4.0], r, 8.0);
    let b = cyl([-4.0, 0.0, 0.0], DVec3::X, r, 8.0);
    let got = intersect(&a, &b, &tol(), &BooleanOptions::default());
    outcome(got, 16.0 * r * r * r / 3.0).unwrap();
    let common = 16.0 * r * r * r / 3.0;
    let each = PI * r * r * 8.0;
    let opts = BooleanOptions::default();
    outcome(union(&a, &b, &tol(), &opts), 2.0 * each - common).unwrap();
    // A minus B falls into two parts meeting at two points: not manifold.
    let e = subtract(&a, &b, &tol(), &opts).unwrap_err();
    assert_eq!(Cause::ops(&e).code(), "topo.defect.corner_pinched", "{e}");
}

/// Touching cases may be declined, but must never give a wrong body.
#[test]
fn cylinder_tangent_to_a_face_from_inside() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let b = cyl_z([2.0, 5.0, -1.0], 2.0, 7.0);
    let opts = BooleanOptions::default();
    let v = 20.0 * PI;
    let _ = outcome(subtract(&a, &b, &tol(), &opts), 500.0 - v);
    let _ = outcome(union(&a, &b, &tol(), &opts), 500.0 + 8.0 * PI);
    let _ = outcome(intersect(&a, &b, &tol(), &opts), v);
}

#[test]
fn sphere_touching_a_face() {
    let a = block([0.0; 3], [10.0, 10.0, 5.0]);
    let b = sphere([5.0, 5.0, 7.0], 2.0);
    let opts = BooleanOptions::default();
    let ball = 32.0 / 3.0 * PI;
    let _ = outcome(union(&a, &b, &tol(), &opts), 500.0 + ball);
    let _ = outcome(subtract(&a, &b, &tol(), &opts), 500.0);
    assert!(intersect(&a, &b, &tol(), &opts).is_err());
}

#[test]
fn thousand_face_bodies() {
    let prism = |cx: f64, cy: f64| {
        let polygon: Vec<mf_math::DVec2> = (0..500)
            .map(|i| {
                let a = f64::from(i) * 2.0 * PI / 500.0;
                mf_math::DVec2::new(cx + 50.0 * a.cos(), cy + 50.0 * a.sin())
            })
            .collect();
        mf_ops::primitives::prism(at([0.0; 3]), &polygon, 10.0, &tol()).unwrap()
    };
    let (a, b) = (prism(0.0, 0.0), prism(31.0, 17.0));
    let start = Instant::now();
    let u = run(union, &a, &b);
    println!("union of 1004 faces: {:?}", start.elapsed());
    let i = run(intersect, &a, &b);
    let volume = |x: &Body| mf_ops::mass_properties(x, 1e-10).unwrap().volume;
    assert!((volume(&u) + volume(&i) - 2.0 * volume(&a)).abs() <= 1e-9 * volume(&a));
}
