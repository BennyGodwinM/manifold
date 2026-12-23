//! Offset and copies against hand-worked coordinates.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::{FRAC_PI_2, PI};

use common::*;
use mf_math::{DVec2, Tol};
use mf_sketch::{
    ConstraintKind as K, CornerJoin, EditOptions, EditReport, EntityId, Geometry, Side, Sketch,
    SketchError, Status,
};

fn tol() -> Tol {
    Tol::default()
}

fn opts() -> EditOptions {
    EditOptions::default()
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn has_point(s: &Sketch, ids: &[EntityId], x: f64, y: f64) -> bool {
    ids.iter()
        .any(|&i| s.point(i).is_ok_and(|p| p.distance(v(x, y)) < 1e-6))
}

fn square(s: &mut Sketch) -> [EntityId; 4] {
    let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| pt(s, x, y));
    [0, 1, 2, 3].map(|i| s.add_line(p[i], p[(i + 1) % 4]).unwrap())
}

fn offset(
    s: &mut Sketch,
    chain: &[EntityId],
    d: f64,
    side: Side,
    join: CornerJoin,
) -> Result<EditReport, SketchError> {
    s.offset(chain, d, side, join, &tol(), &opts())
}

/// Area of the largest region.
fn outer_area(s: &Sketch) -> f64 {
    let out = s.profiles(&tol()).unwrap();
    assert!(out.diagnostics.is_empty(), "{out:?}");
    out.profiles
        .iter()
        .map(|p| p.outer.area)
        .fold(0.0, f64::max)
}

#[test]
fn offset_square_out_and_in() {
    // Outward by 1: corners (-1, -1) and (11, 11).
    let mut s = Sketch::new();
    let l = square(&mut s);
    let r = offset(&mut s, &l, 1.0, Side::Outward, CornerJoin::Extend).unwrap();
    assert!(has_point(&s, &r.created, -1.0, -1.0) && has_point(&s, &r.created, 11.0, 11.0));
    assert_eq!(r.created.len(), 8);
    assert_eq!(r.created_constraints.len(), 4);
    assert!((outer_area(&s) - 144.0).abs() < 1e-8);

    // Inward by 1: 8 x 8 from (1, 1) to (9, 9).
    let mut s = Sketch::new();
    let l = square(&mut s);
    let r = offset(&mut s, &l, 1.0, Side::Inward, CornerJoin::Extend).unwrap();
    assert!(has_point(&s, &r.created, 1.0, 1.0) && has_point(&s, &r.created, 9.0, 9.0));
    assert_eq!(r.created.len(), 8);
    let out = s.profiles(&tol()).unwrap();
    assert!((out.profiles[0].holes[0].area + 64.0).abs() < 1e-8);

    // Inward by 6 (and by exactly half) there is nothing left.
    for d in [6.0, 5.0] {
        let mut s = Sketch::new();
        let l = square(&mut s);
        let was = s.clone();
        assert!(matches!(
            offset(&mut s, &l, d, Side::Inward, CornerJoin::Extend),
            Err(SketchError::Operation(_))
        ));
        assert_eq!(s, was);
    }
}

#[test]
fn offset_arcs_chains_and_circles() {
    // Arc joins outside the square: 100 + 40 + pi.
    let mut s = Sketch::new();
    let l = square(&mut s);
    offset(&mut s, &l, 1.0, Side::Outward, CornerJoin::Arc).unwrap();
    assert!((outer_area(&s) - (140.0 + PI)).abs() < 1e-8);

    // Slot of length 20 and radius 5 inward by 2: radius 3 about the same
    // centres.
    let mut s = Sketch::new();
    let k = slot(&mut s, 20.0, 5.0);
    let chain = [k.lines[0], k.arcs[0], k.lines[1], k.arcs[1]];
    let r = offset(&mut s, &chain, 2.0, Side::Inward, CornerJoin::Extend).unwrap();
    for &i in &r.created {
        if let Geometry::Arc { center, .. } = s.entity(i).unwrap().geometry {
            assert!(k.centres.contains(&center));
            assert!((s.radius(i).unwrap() - 3.0).abs() < 1e-8);
        }
    }
    assert!(has_point(&s, &r.created, 0.0, -3.0) && has_point(&s, &r.created, 20.0, 3.0));
    // Inward past the radius.
    assert!(offset(&mut s, &chain, 6.0, Side::Inward, CornerJoin::Extend).is_err());

    // Open L: (0, 0) - (10, 0) - (10, 10), to the left by 2.
    let mut s = Sketch::new();
    let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)].map(|(x, y)| pt(&mut s, x, y));
    let a = s.add_line(p[0], p[1]).unwrap();
    let b = s.add_line(p[1], p[2]).unwrap();
    let r = offset(&mut s, &[a, b], 2.0, Side::Left, CornerJoin::Extend).unwrap();
    for (x, y) in [(0.0, 2.0), (8.0, 2.0), (8.0, 10.0)] {
        assert!(has_point(&s, &r.created, x, y), "({x}, {y})");
    }
    assert!(offset(&mut s, &[a, b], 2.0, Side::Inward, CornerJoin::Extend).is_err());

    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let circle = s.add_circle(c, 5.0).unwrap();
    let r = offset(&mut s, &[circle], 2.0, Side::Outward, CornerJoin::Extend).unwrap();
    assert!((s.radius(r.created[0]).unwrap() - 7.0).abs() < 1e-12);
}

#[test]
fn offset_cuts_away_a_neck() {
    // Two 6 x 6 squares joined by a neck 2 high: inward by 2 leaves two 2 x 2
    // squares.
    let mut s = Sketch::new();
    let at = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 2.0),
        (10.0, 2.0),
        (10.0, 0.0),
        (16.0, 0.0),
        (16.0, 6.0),
        (10.0, 6.0),
        (10.0, 4.0),
        (6.0, 4.0),
        (6.0, 6.0),
        (0.0, 6.0),
    ];
    let p = at.map(|(x, y)| pt(&mut s, x, y));
    let l: Vec<_> = (0..12)
        .map(|i| s.add_line(p[i], p[(i + 1) % 12]).unwrap())
        .collect();
    offset(&mut s, &l, 2.0, Side::Inward, CornerJoin::Extend).unwrap();
    let out = s.profiles(&tol()).unwrap();
    let holes = &out.profiles[0].holes;
    assert_eq!(holes.len(), 2, "{out:?}");
    assert!(
        holes.iter().all(|h| (h.area + 4.0).abs() < 1e-8),
        "{holes:?}"
    );
}

/// Half profile right of the y axis, its ends on the axis.
fn half(s: &mut Sketch) -> (EntityId, [EntityId; 3]) {
    let (axis, _) = segment(s, (0.0, -5.0), (0.0, 15.0));
    s.set_construction(axis, true).unwrap();
    let p = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)].map(|(x, y)| pt(s, x, y));
    let l = [0, 1, 2].map(|i| s.add_line(p[i], p[i + 1]).unwrap());
    con(s, K::Horizontal { line: l[0] });
    con(s, K::Vertical { line: l[1] });
    (axis, l)
}

#[test]
fn mirror_with_and_without_symmetry() {
    let mut s = Sketch::new();
    let (axis, l) = half(&mut s);
    let r = s.mirror(&l, axis, false, &tol(), &opts()).unwrap();
    // Two new points (-4, 0), (-4, 3); the points on the axis are shared.
    assert_eq!(r.created.len(), 5);
    assert!(has_point(&s, &r.created, -4.0, 0.0) && has_point(&s, &r.created, -4.0, 3.0));
    assert_eq!(r.created_constraints.len(), 2);
    assert!((outer_area(&s) - 24.0).abs() < 1e-8);

    let mut s = Sketch::new();
    let (axis, l) = half(&mut s);
    let r = s.mirror(&l, axis, true, &tol(), &opts()).unwrap();
    assert_eq!(r.created_constraints.len(), 2);
    assert_eq!(r.skipped_constraints.len(), 2);
    let symmetric = s
        .constraints()
        .filter(|(_, c)| matches!(c.kind, K::Symmetric { .. }))
        .count();
    assert_eq!(symmetric, 2);
    assert_eq!(r.solve.status, Status::Solved);

    // About the diagonal a horizontal line becomes vertical: (2, 0)-(6, 0)
    // goes to (0, 2)-(0, 6).
    let mut s = Sketch::new();
    let (axis, _) = segment(&mut s, (0.0, 0.0), (5.0, 5.0));
    let (line, _) = segment(&mut s, (2.0, 0.0), (6.0, 0.0));
    con(&mut s, K::Horizontal { line });
    let r = s.mirror(&[line], axis, false, &tol(), &opts()).unwrap();
    assert!(has_point(&s, &r.created, 0.0, 2.0) && has_point(&s, &r.created, 0.0, 6.0));
    assert!(
        s.constraints()
            .any(|(_, c)| matches!(c.kind, K::Vertical { .. }))
    );
}

#[test]
fn translate_rotate_and_scale_copies() {
    let mut s = Sketch::new();
    let (line, p) = segment(&mut s, (1.0, 0.0), (3.0, 0.0));
    let h = con(&mut s, K::Horizontal { line });
    con(&mut s, K::Length { line, value: 2.0 });
    con(
        &mut s,
        K::Fix {
            entity: p[0],
            values: vec![],
        },
    );

    // (1, 5)-(3, 5), with all three constraints copied.
    let mut t = s.clone();
    let r = t
        .translate_copy(&[line], v(0.0, 5.0), &tol(), &opts())
        .unwrap();
    assert!(has_point(&t, &r.created, 1.0, 5.0) && has_point(&t, &r.created, 3.0, 5.0));
    assert_eq!(r.created_constraints.len(), 3);

    // Three quarter turns about the origin.
    let mut t = s.clone();
    let r = t
        .rotate_copy(&[line], v(0.0, 0.0), 3, FRAC_PI_2, &tol(), &opts())
        .unwrap();
    for (x, y) in [(0.0, 3.0), (-3.0, 0.0), (0.0, -3.0)] {
        assert!(has_point(&t, &r.created, x, y), "({x}, {y})");
    }
    // Horizontal turns into vertical and back.
    let count = |pick: fn(&K) -> bool| t.constraints().filter(|(_, c)| pick(&c.kind)).count();
    assert_eq!(count(|k| matches!(k, K::Vertical { .. })), 2);
    assert_eq!(count(|k| matches!(k, K::Horizontal { .. })), 2);

    // At 30 degrees neither holds: it is skipped and reported.
    let mut t = s.clone();
    let r = t
        .rotate_copy(&[line], v(0.0, 0.0), 1, PI / 6.0, &tol(), &opts())
        .unwrap();
    assert_eq!(r.skipped_constraints, vec![h]);

    // Doubled about (1, 0): that point is shared, the end goes to (5, 0).
    let mut t = s.clone();
    let r = t
        .scale_copy(&[line], v(1.0, 0.0), 2.0, &tol(), &opts())
        .unwrap();
    assert!(has_point(&t, &r.created, 5.0, 0.0));
    assert!(t.constraints().any(|(_, c)| c.kind.value() == Some(4.0)));
    assert!(
        t.rotate_copy(&[line], v(0.0, 0.0), 100_000, 0.1, &tol(), &opts())
            .is_err()
    );
    assert!(
        t.scale_copy(&[line], v(0.0, 0.0), -1.0, &tol(), &opts())
            .is_err()
    );
}

#[test]
fn copies_of_curves() {
    let mut s = Sketch::new();
    let c = pt(&mut s, 2.0, 1.0);
    let circle = s.add_circle(c, 1.0).unwrap();
    let (a, b) = (pt(&mut s, 5.0, 1.0), pt(&mut s, 2.0, 4.0));
    let arc = s.add_arc(c, a, b, true).unwrap();
    let (line, _) = segment(&mut s, (1.0, 0.0), (4.0, 2.0));
    let r = con(
        &mut s,
        K::Radius {
            curve: circle,
            value: 1.0,
        },
    );

    // Translate by (10, -1): circle centre (12, 0), arc ends (15, 0) and
    // (12, 3), line (11, -1)-(14, 1).
    let mut t = s.clone();
    let out = t
        .translate_copy(&[circle, arc, line], v(10.0, -1.0), &tol(), &opts())
        .unwrap();
    for (x, y) in [
        (12.0, 0.0),
        (15.0, 0.0),
        (12.0, 3.0),
        (11.0, -1.0),
        (14.0, 1.0),
    ] {
        assert!(has_point(&t, &out.created, x, y), "({x}, {y})");
    }
    assert_eq!(out.created_constraints.len(), 1);
    assert!(t.constraint(r).is_ok());

    // Quarter turn about the origin: (x, y) -> (-y, x).
    let mut t = s.clone();
    let out = t
        .rotate_copy(
            &[circle, arc, line],
            v(0.0, 0.0),
            1,
            FRAC_PI_2,
            &tol(),
            &opts(),
        )
        .unwrap();
    for (x, y) in [
        (-1.0, 2.0),
        (-1.0, 5.0),
        (-4.0, 2.0),
        (0.0, 1.0),
        (-2.0, 4.0),
    ] {
        assert!(has_point(&t, &out.created, x, y), "({x}, {y})");
    }

    // Three times about the circle centre: the centre stays shared.
    let mut t = s.clone();
    let out = t
        .scale_copy(&[circle, arc, line], v(2.0, 1.0), 3.0, &tol(), &opts())
        .unwrap();
    for (x, y) in [(11.0, 1.0), (2.0, 10.0), (-1.0, -2.0), (8.0, 4.0)] {
        assert!(has_point(&t, &out.created, x, y), "({x}, {y})");
    }
    assert!(!has_point(&t, &out.created, 2.0, 1.0));
    assert!(t.constraints().any(|(_, c)| c.kind.value() == Some(3.0)));
}
