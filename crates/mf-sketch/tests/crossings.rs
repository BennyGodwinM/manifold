//! Crossing detection and its effect on profiles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::{DVec2, Tol};
use mf_sketch::{Crossing, CrossingKind, Diagnostic, Sketch};

fn found(s: &Sketch) -> Vec<Crossing> {
    s.crossings(&Tol::default()).unwrap()
}

fn at(c: &Crossing, x: f64, y: f64) {
    assert!(c.point.distance(DVec2::new(x, y)) < 1e-4, "{c:?}");
}

#[test]
fn two_crossing_lines() {
    let mut s = Sketch::new();
    let (a, _) = segment(&mut s, (0.0, 0.0), (4.0, 4.0));
    let (b, _) = segment(&mut s, (0.0, 4.0), (4.0, 0.0));
    let out = found(&s);
    assert_eq!(out.len(), 1);
    assert_eq!((out[0].a, out[0].b), (a, b));
    assert_eq!(out[0].kind, CrossingKind::Crossing);
    at(&out[0], 2.0, 2.0);
}

#[test]
fn line_through_and_tangent_to_a_circle() {
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    s.add_circle(c, 5.0).unwrap();
    let (through, _) = segment(&mut s, (-10.0, 3.0), (10.0, 3.0));
    let out = found(&s);
    assert_eq!(out.len(), 2);
    assert!(out.iter().any(|c| c.point.x > 3.9));
    assert!(out.iter().any(|c| c.point.x < -3.9));
    assert!(
        out.iter()
            .all(|x| x.kind == CrossingKind::Crossing && (x.point.y - 3.0).abs() < 1e-6)
    );
    s.remove_entity(through).unwrap();
    segment(&mut s, (-10.0, 5.0), (10.0, 5.0));
    let out = found(&s);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].kind, CrossingKind::Tangent);
    at(&out[0], 0.0, 5.0);
}

#[test]
fn overlap_and_joints() {
    let mut s = Sketch::new();
    segment(&mut s, (0.0, 0.0), (6.0, 0.0));
    segment(&mut s, (4.0, 0.0), (10.0, 0.0));
    let out = found(&s);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].kind, CrossingKind::Overlap);
    at(&out[0], 5.0, 0.0);
    // Corners, tangent joints and construction lines are not crossings.
    let mut s = Sketch::new();
    slot(&mut s, 20.0, 5.0);
    let (helper, _) = segment(&mut s, (10.0, -20.0), (10.0, 20.0));
    s.set_construction(helper, true).unwrap();
    assert!(found(&s).is_empty(), "{:?}", found(&s));
}

#[test]
fn figure_eight_profile_is_invalid() {
    let mut s = Sketch::new();
    let p: Vec<_> = [(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)]
        .iter()
        .map(|&(x, y)| pt(&mut s, x, y))
        .collect();
    for i in 0..4 {
        s.add_line(p[i], p[(i + 1) % 4]).unwrap();
    }
    // A sound region beside it is still returned.
    rectangle(&mut s, 5.0, 0.0, 2.0, 2.0);
    let out = s.profiles(&Tol::default()).unwrap();
    assert_eq!(out.profiles.len(), 1);
    assert_eq!(out.invalid.len(), 1);
    assert!(out.diagnostics.iter().any(|d| matches!(d,
        Diagnostic::Crossing(c) if c.point.distance(DVec2::ONE) < 1e-4)));
}

#[test]
fn rectangle_with_a_hole_stays_valid() {
    let mut s = Sketch::new();
    rectangle(&mut s, 0.0, 0.0, 10.0, 6.0);
    let c = pt(&mut s, 4.0, 3.0);
    s.add_circle(c, 2.0).unwrap();
    let out = s.profiles(&Tol::default()).unwrap();
    assert!(out.diagnostics.is_empty() && out.invalid.is_empty());
    assert_eq!(out.profiles[0].holes.len(), 1);
}

#[test]
fn self_crossing_spline() {
    let mut s = Sketch::new();
    let p: Vec<_> = [(0.0, 0.0), (4.0, 3.0), (3.0, 5.0), (2.0, 3.0), (6.0, 0.0)]
        .iter()
        .map(|&(x, y)| pt(&mut s, x, y))
        .collect();
    let id = s.add_spline(&p).unwrap();
    let out = found(&s);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!((out[0].a, out[0].b), (id, id));
    assert!((out[0].point.x - 3.0).abs() < 1e-3, "{out:?}");

    // A simple closed spline does not meet itself.
    let mut s = Sketch::new();
    let p: Vec<_> = [(0.0, 0.0), (4.0, 0.0), (2.0, 3.0)]
        .iter()
        .map(|&(x, y)| pt(&mut s, x, y))
        .collect();
    s.add_spline(&[p[0], p[1], p[2], p[0]]).unwrap();
    assert!(found(&s).is_empty(), "{:?}", found(&s));
}
