//! Degree-of-freedom counts derived by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_sketch::{ConstraintKind as K, EntityStatus, Sketch};

fn dof(s: &mut Sketch) -> usize {
    let r = solved(s);
    assert!(r.redundant.is_empty(), "{r:?}");
    r.degrees_of_freedom
}

#[test]
fn free_point_and_segment() {
    let mut s = Sketch::new();
    pt(&mut s, 1.0, 2.0);
    // x, y.
    assert_eq!(dof(&mut s), 2);
    let mut s = Sketch::new();
    segment(&mut s, (0.0, 0.0), (5.0, 1.0));
    // Two points of 2.
    assert_eq!(dof(&mut s), 4);
}

#[test]
fn rectangle_with_two_dimensions_and_a_fixed_corner() {
    let mut s = Sketch::new();
    let r = rectangle(&mut s, 1.0, 1.0, 10.0, 6.0);
    // 16 - 4 coincidences x 2 - 4 alignments = position and two sizes.
    assert_eq!(dof(&mut s), 4);
    con(
        &mut s,
        K::Length {
            line: r.lines[0],
            value: 12.0,
        },
    );
    con(
        &mut s,
        K::Length {
            line: r.lines[1],
            value: 7.0,
        },
    );
    assert_eq!(dof(&mut s), 2);
    con(
        &mut s,
        K::Fix {
            entity: r.ends[0][0],
            values: vec![],
        },
    );
    assert_eq!(dof(&mut s), 0);
    let report = solved(&mut s);
    assert!(report.entities.values().all(|&e| e == EntityStatus::Fixed));
}

#[test]
fn triangle_with_three_lengths() {
    let mut s = Sketch::new();
    let p = [
        pt(&mut s, 0.0, 0.0),
        pt(&mut s, 9.0, 1.0),
        pt(&mut s, 3.0, 6.0),
    ];
    for (i, value) in [10.0, 8.0, 7.0].into_iter().enumerate() {
        let line = s.add_line(p[i], p[(i + 1) % 3]).unwrap();
        con(&mut s, K::Length { line, value });
    }
    // 6 - 3: a rigid body in the plane.
    assert_eq!(dof(&mut s), 3);
}

#[test]
fn circle_with_radius() {
    let mut s = Sketch::new();
    let c = pt(&mut s, 1.0, 1.0);
    let curve = s.add_circle(c, 3.0).unwrap();
    con(&mut s, K::Radius { curve, value: 5.0 });
    // Centre only.
    assert_eq!(dof(&mut s), 2);
}

#[test]
fn slot_fully_dimensioned() {
    let mut s = Sketch::new();
    let k = slot(&mut s, 20.0, 5.0);
    // 6 points = 12, less 2 arc closures, less 4 tangencies: both centres and
    // both radii remain.
    assert_eq!(dof(&mut s), 6);
    con(
        &mut s,
        K::Radius {
            curve: k.arcs[0],
            value: 4.0,
        },
    );
    con(
        &mut s,
        K::EqualRadius {
            a: k.arcs[0],
            b: k.arcs[1],
        },
    );
    con(
        &mut s,
        K::Distance {
            a: k.centres[0],
            b: k.centres[1],
            value: 25.0,
        },
    );
    con(
        &mut s,
        K::Fix {
            entity: k.centres[0],
            values: vec![],
        },
    );
    // What is left is the rotation about the fixed centre.
    assert_eq!(dof(&mut s), 1);
    con(
        &mut s,
        K::VerticalDistance {
            a: k.centres[0],
            b: k.centres[1],
            value: 0.0,
        },
    );
    assert_eq!(dof(&mut s), 0);
}

#[test]
fn single_curves() {
    let mut s = Sketch::new();
    let (c, a, b) = (
        pt(&mut s, 0.0, 0.0),
        pt(&mut s, 4.0, 0.0),
        pt(&mut s, 0.0, 4.0),
    );
    s.add_arc(c, a, b, true).unwrap();
    // Three points = 6, ends on one circle = 1.
    assert_eq!(dof(&mut s), 5);

    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    s.add_ellipse(c, 5.0, 3.0, 0.2).unwrap();
    // Centre 2, radii 2, rotation 1.
    assert_eq!(dof(&mut s), 5);

    let mut s = Sketch::new();
    let p: Vec<_> = (0..5).map(|i| pt(&mut s, f64::from(i), 0.0)).collect();
    s.add_spline(&p).unwrap();
    // Five points.
    assert_eq!(dof(&mut s), 10);
}

#[test]
fn pairs_of_lines() {
    let two = |kind: fn(mf_sketch::EntityId, mf_sketch::EntityId) -> K| {
        let mut s = Sketch::new();
        let a = segment(&mut s, (0.0, 0.0), (8.0, 1.0)).0;
        let b = segment(&mut s, (1.0, 5.0), (7.0, 8.0)).0;
        con(&mut s, kind(a, b));
        dof(&mut s)
    };
    // 8 parameters less one equation, or two for collinear.
    assert_eq!(two(|a, b| K::Parallel { a, b }), 7);
    assert_eq!(two(|a, b| K::Perpendicular { a, b }), 7);
    assert_eq!(two(|a, b| K::EqualLength { a, b }), 7);
    assert_eq!(two(|a, b| K::Collinear { a, b }), 6);
}

#[test]
fn symmetric_and_midpoint() {
    let mut s = Sketch::new();
    let line = segment(&mut s, (0.0, 0.0), (0.5, 10.0)).0;
    let (a, b) = (pt(&mut s, -3.0, 2.0), pt(&mut s, 4.0, 3.0));
    con(&mut s, K::Symmetric { a, b, line });
    // Line 4 + points 4 - 2.
    assert_eq!(dof(&mut s), 6);
    let point = pt(&mut s, 1.0, 1.0);
    con(&mut s, K::Midpoint { point, line });
    // The midpoint adds 2 and takes 2.
    assert_eq!(dof(&mut s), 6);
}

#[test]
fn concentric_circles_and_tangent_circles() {
    let mut s = Sketch::new();
    let (c, d) = (pt(&mut s, 0.0, 0.0), pt(&mut s, 1.0, 1.0));
    let (a, b) = (s.add_circle(c, 2.0).unwrap(), s.add_circle(d, 6.0).unwrap());
    con(&mut s, K::Concentric { a, b });
    // 6 - 2.
    assert_eq!(dof(&mut s), 4);
    let e = pt(&mut s, 12.0, 0.0);
    let third = s.add_circle(e, 4.0).unwrap();
    con(&mut s, K::Tangent { a: b, b: third });
    // 4 + 3 - 1.
    assert_eq!(dof(&mut s), 6);
}

#[test]
fn point_on_curves_and_fixed_line() {
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let circle = s.add_circle(c, 5.0).unwrap();
    let p = pt(&mut s, 4.0, 4.0);
    con(&mut s, K::Coincident { a: p, b: circle });
    // Circle 3, point on it 1.
    assert_eq!(dof(&mut s), 4);
    let line = segment(&mut s, (0.0, 9.0), (9.0, 9.0)).0;
    con(
        &mut s,
        K::Fix {
            entity: line,
            values: vec![],
        },
    );
    assert_eq!(dof(&mut s), 4);
    con(&mut s, K::Tangent { a: line, b: circle });
    assert_eq!(dof(&mut s), 3);
}

#[test]
fn reference_geometry_does_not_count_or_move() {
    let mut s = Sketch::new();
    let (line, ends) = segment(&mut s, (0.0, 0.0), (10.0, 0.0));
    s.set_reference(line, true).unwrap();
    let p = pt(&mut s, 3.0, 2.0);
    con(&mut s, K::Coincident { a: p, b: line });
    let r = solved(&mut s);
    // The point can slide along the line.
    assert_eq!(r.degrees_of_freedom, 1);
    assert_eq!(r.entities[&line], EntityStatus::Reference);
    assert_eq!(r.entities[&p], EntityStatus::Under { free: 1 });
    assert_eq!(s.point(ends[0]).unwrap(), mf_math::DVec2::ZERO);
    assert!(s.point(p).unwrap().y.abs() < 1e-6);
}

#[test]
fn entity_free_counts() {
    let mut s = Sketch::new();
    let r = rectangle(&mut s, 0.0, 0.0, 10.0, 5.0);
    con(
        &mut s,
        K::Fix {
            entity: r.ends[0][0],
            values: vec![],
        },
    );
    con(
        &mut s,
        K::Length {
            line: r.lines[0],
            value: 10.0,
        },
    );
    let lone = pt(&mut s, 50.0, 50.0);
    let report = solved(&mut s);
    // Only the height is free.
    assert_eq!(report.degrees_of_freedom, 3);
    assert_eq!(report.entities[&r.lines[0]], EntityStatus::Fixed);
    assert_eq!(
        report.entities[&r.lines[1]],
        EntityStatus::Under { free: 1 }
    );
    assert_eq!(
        report.entities[&r.lines[2]],
        EntityStatus::Under { free: 1 }
    );
    assert_eq!(report.entities[&lone], EntityStatus::Under { free: 2 });
}
