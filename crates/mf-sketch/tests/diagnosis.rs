//! Redundant and conflicting constraints, dragging and editing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintKind as K, EntityStatus, Sketch, SolverOptions, Status};

#[test]
fn consistent_extra_dimension_is_redundant_and_solves() {
    let mut s = Sketch::new();
    let r = rectangle(&mut s, 0.0, 0.0, 9.0, 5.0);
    con(
        &mut s,
        K::Length {
            line: r.lines[0],
            value: 10.0,
        },
    );
    let extra = con(
        &mut s,
        K::Length {
            line: r.lines[2],
            value: 10.0,
        },
    );
    let report = solved(&mut s);
    assert_eq!(report.redundant, vec![extra]);
    assert!(report.conflicting.is_empty());
    assert_eq!(report.degrees_of_freedom, 3);
    assert!((s.measure(extra).unwrap() - 10.0).abs() < 1e-5);
}

#[test]
fn two_lengths_on_one_segment_conflict() {
    let mut s = Sketch::new();
    let line = segment(&mut s, (0.0, 0.0), (12.0, 0.0)).0;
    let a = con(&mut s, K::Length { line, value: 10.0 });
    let b = con(&mut s, K::Length { line, value: 20.0 });
    let before = s.clone();
    let report = solve(&mut s);
    assert_eq!(report.status, Status::Conflicting, "{report:?}");
    assert_eq!(report.conflicting, vec![a, b]);
    assert!(report.redundant.is_empty());
    assert_eq!(s, before);
}

#[test]
fn contradictory_alignment_and_reference_conflict() {
    let mut s = Sketch::new();
    let line = segment(&mut s, (0.0, 0.0), (10.0, 3.0)).0;
    s.set_reference(line, true).unwrap();
    let h = con(&mut s, K::Horizontal { line });
    let before = s.clone();
    let report = solve(&mut s);
    assert_eq!(report.status, Status::Conflicting);
    assert_eq!(report.conflicting, vec![h]);
    assert_eq!(s, before);
}

#[test]
fn impossible_triangle_is_not_solved() {
    let mut s = Sketch::new();
    let p = [
        pt(&mut s, 0.0, 0.0),
        pt(&mut s, 9.0, 1.0),
        pt(&mut s, 3.0, 6.0),
    ];
    for (i, value) in [1.0, 1.0, 10.0].into_iter().enumerate() {
        let line = s.add_line(p[i], p[(i + 1) % 3]).unwrap();
        con(&mut s, K::Length { line, value });
    }
    let before = s.clone();
    let report = solve(&mut s);
    assert_ne!(report.status, Status::Solved);
    assert_eq!(s, before);
}

#[test]
fn reference_dimensions_measure_only() {
    let mut s = Sketch::new();
    let line = segment(&mut s, (0.0, 0.0), (12.0, 0.0)).0;
    con(&mut s, K::Length { line, value: 10.0 });
    let d = con(&mut s, K::Length { line, value: 20.0 });
    s.set_driving(d, false).unwrap();
    let r = solved(&mut s);
    assert!(r.redundant.is_empty());
    assert!((s.measure(d).unwrap() - 10.0).abs() < 1e-5);
}

#[test]
fn under_constrained_free_counts() {
    let mut s = Sketch::new();
    let (line, [a, b]) = segment(&mut s, (0.0, 0.0), (10.0, 1.0));
    con(
        &mut s,
        K::Fix {
            entity: a,
            values: vec![],
        },
    );
    con(&mut s, K::Horizontal { line });
    let c = pt(&mut s, 3.0, 3.0);
    let circle = s.add_circle(c, 2.0).unwrap();
    let r = solved(&mut s);
    assert_eq!(r.entities[&a], EntityStatus::Fixed);
    assert_eq!(r.entities[&b], EntityStatus::Under { free: 1 });
    assert_eq!(r.entities[&line], EntityStatus::Under { free: 1 });
    assert_eq!(r.entities[&circle], EntityStatus::Under { free: 3 });
    assert_eq!(r.degrees_of_freedom, 4);
}

#[test]
fn unrelated_geometry_stays_put() {
    let mut s = Sketch::new();
    let (line, [a, b]) = segment(&mut s, (0.0, 0.0), (10.0, 1.0));
    let lone = pt(&mut s, 7.0, 7.0);
    con(&mut s, K::Horizontal { line });
    solved(&mut s);
    assert_eq!(s.point(lone).unwrap(), DVec2::new(7.0, 7.0));
    // The correction is shared and x does not change.
    for (p, x) in [(a, 0.0), (b, 10.0)] {
        let q = s.point(p).unwrap();
        assert!((q.x - x).abs() < 1e-9 && (q.y - 0.5).abs() < 1e-6, "{q}");
    }
}

#[test]
fn drag_keeps_constraints() {
    let (tol, o) = (Tol::default(), SolverOptions::default());
    let mut s = Sketch::new();
    let r = rectangle(&mut s, 0.0, 0.0, 10.0, 5.0);
    con(
        &mut s,
        K::Fix {
            entity: r.ends[0][0],
            values: vec![],
        },
    );
    let target = DVec2::new(17.0, 8.0);
    let report = s.drag(r.ends[2][0], target, &tol, &o).unwrap();
    assert_eq!(report.status, Status::Solved, "{report:?}");
    assert!(s.point(r.ends[2][0]).unwrap().distance(target) < 1e-4);
    assert!(s.point(r.ends[0][0]).unwrap().length() < 1e-6);
    assert!((s.point(r.ends[1][0]).unwrap().x - 17.0).abs() < 1e-4);

    // A point on a circle goes to the closest point of the circle.
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let circle = s.add_circle(c, 5.0).unwrap();
    s.set_reference(circle, true).unwrap();
    let p = pt(&mut s, 5.0, 0.0);
    con(&mut s, K::Coincident { a: p, b: circle });
    let report = s.drag(p, DVec2::new(30.0, 40.0), &tol, &o).unwrap();
    assert_eq!(report.status, Status::Solved);
    let q = s.point(p).unwrap();
    assert!(q.distance(DVec2::new(3.0, 4.0)) < 1e-3, "{q}");

    // A free point lands on the target; a reference point does not move.
    let free = pt(&mut s, 1.0, 1.0);
    s.drag(free, DVec2::new(2.0, 3.0), &tol, &o).unwrap();
    assert_eq!(s.point(free).unwrap(), DVec2::new(2.0, 3.0));
    s.drag(c, DVec2::new(2.0, 3.0), &tol, &o).unwrap();
    assert_eq!(s.point(c).unwrap(), DVec2::ZERO);
    assert!(s.drag(circle, DVec2::ZERO, &tol, &o).is_err());
    assert!(s.drag(p, DVec2::new(f64::NAN, 0.0), &tol, &o).is_err());
}

#[test]
fn removal_cascades_and_ids_are_not_reused() {
    let mut s = Sketch::new();
    let r = rectangle(&mut s, 0.0, 0.0, 10.0, 5.0);
    let gone = s.remove_entity(r.ends[0][0]).unwrap();
    assert_eq!(gone.entities, vec![r.ends[0][0], r.lines[0]]);
    // The horizontal and the coincidence at that corner.
    assert_eq!(gone.constraints.len(), 2);
    assert!(s.entity(r.lines[0]).is_err());
    let next = pt(&mut s, 0.0, 0.0);
    assert!(next > r.lines[3]);
    assert!(s.add_line(next, r.ends[0][0]).is_err());
    assert!(s.add_constraint(K::Horizontal { line: next }).is_err());
}

#[test]
fn hostile_values_are_errors() {
    let mut s = Sketch::new();
    assert!(s.add_point(DVec2::new(f64::INFINITY, 0.0)).is_err());
    let p = pt(&mut s, 0.0, 0.0);
    assert!(s.add_circle(p, -1.0).is_err());
    assert!(s.add_line(p, p).is_err());
    assert!(s.add_spline(&[p]).is_err());
    let q = pt(&mut s, 1e300, -1e300);
    let line = s.add_line(p, q).unwrap();
    assert!(
        s.add_constraint(K::Length {
            line,
            value: f64::NAN
        })
        .is_err()
    );
    con(&mut s, K::Length { line, value: 1.0 });
    // Extreme coordinates must not panic, whatever the outcome.
    let _ = solve(&mut s);
    let _ = s.profiles(&Tol::default()).unwrap();
}

#[test]
fn zero_distance_is_coincidence_and_geometry_can_be_replaced() {
    let mut s = Sketch::new();
    let (a, b) = (pt(&mut s, 0.0, 0.0), pt(&mut s, 3.0, 4.0));
    con(&mut s, K::Distance { a, b, value: 0.0 });
    let r = solved(&mut s);
    assert_eq!(r.degrees_of_freedom, 2);
    assert!(s.point(a).unwrap().distance(s.point(b).unwrap()) < 1e-6);

    let c = pt(&mut s, 9.0, 9.0);
    let line = s.add_line(a, b).unwrap();
    con(&mut s, K::Horizontal { line });
    let circle = mf_sketch::Geometry::Circle {
        center: c,
        radius: 1.0,
    };
    // A constraint still needs a line, so nothing changes.
    assert!(s.set_geometry(line, circle).is_err());
    let longer = mf_sketch::Geometry::Line { start: a, end: c };
    s.set_geometry(line, longer.clone()).unwrap();
    assert_eq!(s.entity(line).unwrap().geometry, longer);
}
