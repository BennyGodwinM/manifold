//! Trim, extend, break, fillet and chamfer against hand-worked coordinates.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;

use common::*;
use mf_math::{DVec2, Tol};
use mf_sketch::{
    ConstraintKind as K, EditOptions, End, EntityId, Geometry, Sketch, SketchError, Status,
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

fn near(a: DVec2, x: f64, y: f64) {
    assert!(a.distance(v(x, y)) < 1e-6, "{a} != ({x}, {y})");
}

/// Start and end positions of a curve.
fn ends(s: &Sketch, id: EntityId) -> (DVec2, DVec2) {
    let [a, b] = s.entity(id).unwrap().geometry.end_points().unwrap();
    (s.point(a).unwrap(), s.point(b).unwrap())
}

fn center(s: &Sketch, id: EntityId) -> DVec2 {
    let p = s.entity(id).unwrap().geometry.points()[0];
    s.point(p).unwrap()
}

fn kinds(s: &Sketch, pick: impl Fn(&K) -> bool) -> usize {
    s.constraints().filter(|(_, c)| pick(&c.kind)).count()
}

fn is_line(s: &Sketch, id: EntityId) -> bool {
    matches!(s.entity(id).unwrap().geometry, Geometry::Line { .. })
}

fn is_arc(s: &Sketch, id: EntityId) -> bool {
    matches!(s.entity(id).unwrap().geometry, Geometry::Arc { .. })
}

#[test]
fn trim_the_middle_of_a_line() {
    // Line y = 0 from 0 to 10, crossed at x = 3 and x = 7.
    let mut s = Sketch::new();
    let (line, _) = segment(&mut s, (0.0, 0.0), (10.0, 0.0));
    let (c1, _) = segment(&mut s, (3.0, -1.0), (3.0, 1.0));
    let (c2, _) = segment(&mut s, (7.0, -1.0), (7.0, 1.0));
    let h = con(&mut s, K::Horizontal { line });
    let length = con(&mut s, K::Length { line, value: 10.0 });
    let r = s.trim(line, v(5.0, 0.0), &tol(), &opts()).unwrap();
    assert_eq!(r.solve.status, Status::Solved);
    let other = *r.created.iter().find(|&&i| is_line(&s, i)).unwrap();
    near(ends(&s, line).0, 0.0, 0.0);
    near(ends(&s, line).1, 3.0, 0.0);
    near(ends(&s, other).0, 7.0, 0.0);
    near(ends(&s, other).1, 10.0, 0.0);
    // Horizontal survives, the length does not.
    assert!(s.constraint(h).is_ok());
    assert_eq!(r.removed_constraints, vec![length]);
    for cutter in [c1, c2] {
        let tied = kinds(&s, |k| matches!(k, K::Coincident { b, .. } if *b == cutter));
        assert_eq!(tied, 1);
    }
    assert_eq!(kinds(&s, |k| matches!(k, K::Collinear { .. })), 1);
}

#[test]
fn trim_ends_circle_and_lonely_entity() {
    // Overhanging end: line 0..10 cut at x = 8, pick beyond.
    let mut s = Sketch::new();
    let (line, [_, far]) = segment(&mut s, (0.0, 0.0), (10.0, 0.0));
    segment(&mut s, (8.0, -1.0), (8.0, 1.0));
    let r = s.trim(line, v(9.0, 0.2), &tol(), &opts()).unwrap();
    near(ends(&s, line).1, 8.0, 0.0);
    assert!(r.removed.contains(&far) && r.created.len() == 1);

    // Circle of radius 5 cut by y = 3: picking the top leaves the arc from
    // (-4, 3) counter-clockwise to (4, 3).
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let circle = s.add_circle(c, 5.0).unwrap();
    segment(&mut s, (-10.0, 3.0), (10.0, 3.0));
    let radius = con(
        &mut s,
        K::Radius {
            curve: circle,
            value: 5.0,
        },
    );
    let fix = con(
        &mut s,
        K::Fix {
            entity: circle,
            values: vec![],
        },
    );
    let r = s.trim(circle, v(0.0, 5.0), &tol(), &opts()).unwrap();
    assert!(matches!(
        s.entity(circle).unwrap().geometry,
        Geometry::Arc { ccw: true, .. }
    ));
    near(ends(&s, circle).0, -4.0, 3.0);
    near(ends(&s, circle).1, 4.0, 3.0);
    assert!(s.constraint(radius).is_ok());
    assert_eq!(r.removed_constraints, vec![fix]);

    // Nothing cuts it: deleted with its points and constraints.
    let mut s = Sketch::new();
    let (line, p) = segment(&mut s, (0.0, 0.0), (1.0, 1.0));
    let length = con(
        &mut s,
        K::Length {
            line,
            value: 2f64.sqrt(),
        },
    );
    let r = s.trim(line, v(0.5, 0.5), &tol(), &opts()).unwrap();
    assert_eq!(r.removed, vec![p[0], p[1], line]);
    assert_eq!(r.removed_constraints, vec![length]);
}

fn spline(s: &mut Sketch) -> EntityId {
    let p: Vec<_> = [(0.0, 0.0), (3.0, 2.0), (6.0, -1.0), (9.0, 1.0)]
        .iter()
        .map(|&(x, y)| pt(s, x, y))
        .collect();
    s.add_spline(&p).unwrap()
}

#[test]
fn trim_ellipse_and_spline() {
    // Ellipse 4 x 2 cut by x = 0, right half picked: the left half remains,
    // from (0, 2) to (0, -2).
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let e = s.add_ellipse(c, 4.0, 2.0, 0.0).unwrap();
    segment(&mut s, (0.0, -3.0), (0.0, 3.0));
    s.trim(e, v(4.0, 0.0), &tol(), &opts()).unwrap();
    near(ends(&s, e).0, 0.0, 2.0);
    near(ends(&s, e).1, 0.0, -2.0);

    // Spline cut in the middle by two lines keeps its ends on both sides.
    let mut s = Sketch::new();
    let id = spline(&mut s);
    segment(&mut s, (3.0, -5.0), (3.0, 5.0));
    segment(&mut s, (6.0, -5.0), (6.0, 5.0));
    let r = s.trim(id, v(4.5, 0.5), &tol(), &opts()).unwrap();
    near(ends(&s, id).0, 0.0, 0.0);
    assert!((ends(&s, id).1.x - 3.0).abs() < 1e-6);
    let other = *r
        .created
        .iter()
        .find(|&&i| {
            matches!(
                s.entity(i).unwrap().geometry,
                Geometry::ControlSpline { .. }
            )
        })
        .unwrap();
    assert!((ends(&s, other).0.x - 6.0).abs() < 1e-6);
    near(ends(&s, other).1, 9.0, 1.0);
}

#[test]
fn extend_lines_and_arcs() {
    // Line to x = 10, then back to x = -5.
    let mut s = Sketch::new();
    let (line, _) = segment(&mut s, (0.0, 0.0), (4.0, 0.0));
    let (wall, _) = segment(&mut s, (10.0, -1.0), (10.0, 1.0));
    segment(&mut s, (20.0, -1.0), (20.0, 1.0));
    segment(&mut s, (-5.0, -1.0), (-5.0, 1.0));
    let h = con(&mut s, K::Horizontal { line });
    let length = con(&mut s, K::Length { line, value: 4.0 });
    let r = s.extend(line, End::End, &tol(), &opts()).unwrap();
    near(ends(&s, line).1, 10.0, 0.0);
    assert!(s.constraint(h).is_ok());
    assert_eq!(r.removed_constraints, vec![length]);
    let tied = kinds(&s, |k| matches!(k, K::Coincident { b, .. } if *b == wall));
    assert_eq!(tied, 1);
    s.extend(line, End::Start, &tol(), &opts()).unwrap();
    near(ends(&s, line).0, -5.0, 0.0);

    // Quarter arc of radius 5 from (5, 0) to (0, 5), extended to the line
    // y = -x, and backwards to y = -3.
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let (a, b) = (pt(&mut s, 5.0, 0.0), pt(&mut s, 0.0, 5.0));
    let arc = s.add_arc(c, a, b, true).unwrap();
    segment(&mut s, (-6.0, 6.0), (0.0, 0.0));
    segment(&mut s, (0.0, -3.0), (9.0, -3.0));
    s.extend(arc, End::End, &tol(), &opts()).unwrap();
    let h = 5.0 / 2f64.sqrt();
    near(ends(&s, arc).1, -h, h);
    s.extend(arc, End::Start, &tol(), &opts()).unwrap();
    near(ends(&s, arc).0, 4.0, -3.0);

    // Nothing ahead: an error that leaves the sketch alone.
    let (far, _) = segment(&mut s, (100.0, 100.0), (101.0, 100.0));
    let kept = s.clone();
    assert!(matches!(
        s.extend(far, End::End, &tol(), &opts()),
        Err(SketchError::Operation(_))
    ));
    assert_eq!(s, kept);
}

#[test]
fn break_line_arc_circle_and_spline() {
    let mut s = Sketch::new();
    let (line, _) = segment(&mut s, (0.0, 0.0), (10.0, 0.0));
    let h = con(&mut s, K::Horizontal { line });
    let r = s.break_at(line, v(4.0, 1.0), &tol(), &opts()).unwrap();
    let other = *r.created.iter().find(|&&i| is_line(&s, i)).unwrap();
    near(ends(&s, line).1, 4.0, 0.0);
    near(ends(&s, other).0, 4.0, 0.0);
    near(ends(&s, other).1, 10.0, 0.0);
    assert!(s.constraint(h).is_ok());
    assert_eq!(kinds(&s, |k| matches!(k, K::Collinear { .. })), 1);
    assert!(s.break_at(line, v(0.0, 0.0), &tol(), &opts()).is_err());

    // Circle split at (0, 5) and opposite.
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let circle = s.add_circle(c, 5.0).unwrap();
    let r = s.break_at(circle, v(0.0, 9.0), &tol(), &opts()).unwrap();
    near(ends(&s, circle).0, 0.0, 5.0);
    near(ends(&s, circle).1, 0.0, -5.0);
    let second = *r.created.iter().find(|&&i| is_arc(&s, i)).unwrap();
    near(ends(&s, second).0, 0.0, -5.0);
    near(ends(&s, second).1, 0.0, 5.0);
    // Break an arc: same centre, shared point.
    let r = s.break_at(circle, v(-5.0, 0.0), &tol(), &opts()).unwrap();
    near(ends(&s, circle).1, -5.0, 0.0);
    assert_eq!(r.solve.status, Status::Solved);

    // Spline: the halves share a point and a handle keeps them smooth.
    let mut s = Sketch::new();
    let id = spline(&mut s);
    let r = s.break_at(id, v(3.0, 2.0), &tol(), &opts()).unwrap();
    near(ends(&s, id).1, 3.0, 2.0);
    let handle = *r.created.iter().find(|&&i| is_line(&s, i)).unwrap();
    assert!(s.entity(handle).unwrap().construction);
    assert!(s.crossings(&tol()).unwrap().is_empty());
}

/// Square of side 10 with its corner at the origin, lines sharing points.
fn square(s: &mut Sketch) -> ([EntityId; 4], [EntityId; 4]) {
    let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| pt(s, x, y));
    let l = [0, 1, 2, 3].map(|i| s.add_line(p[i], p[(i + 1) % 4]).unwrap());
    for i in [0, 2] {
        con(s, K::Horizontal { line: l[i] });
        con(s, K::Vertical { line: l[i + 1] });
    }
    (l, p)
}

#[test]
fn fillet_square_corner() {
    // Radius 2 at the origin: centre (2, 2), ends (2, 0) and (0, 2).
    let mut s = Sketch::new();
    let (l, p) = square(&mut s);
    let length = con(
        &mut s,
        K::Length {
            line: l[0],
            value: 10.0,
        },
    );
    let r = s.fillet_corner(l[0], l[3], 2.0, &tol(), &opts()).unwrap();
    let arc = *r.created.iter().find(|&&i| is_arc(&s, i)).unwrap();
    near(center(&s, arc), 2.0, 2.0);
    near(ends(&s, arc).0, 2.0, 0.0);
    near(ends(&s, arc).1, 0.0, 2.0);
    near(s.point(p[0]).unwrap(), 0.0, 0.0);
    assert!(s.entity(p[0]).unwrap().construction);
    // The length of the side became the distance to the virtual corner.
    assert!(r.modified_constraints.contains(&length));
    assert!(matches!(
        s.constraint(length).unwrap().kind,
        K::Distance { b, .. } if b == p[0]
    ));
    assert!(r.removed_constraints.is_empty());
    assert_eq!(kinds(&s, |k| matches!(k, K::Tangent { .. })), 2);
    assert_eq!(kinds(&s, |k| matches!(k, K::Radius { .. })), 1);
    let area = s.profiles(&tol()).unwrap().profiles[0].outer.area;
    assert!((area - (100.0 - 4.0 + PI)).abs() < 1e-8, "{area}");
}

#[test]
fn fillet_separate_points_and_arcs() {
    // Rectangle corner held by a coincidence: the two points become one.
    let mut s = Sketch::new();
    let rect = rectangle(&mut s, 0.0, 0.0, 10.0, 6.0);
    let dim = con(
        &mut s,
        K::HorizontalDistance {
            a: rect.ends[0][0],
            b: rect.ends[1][0],
            value: 10.0,
        },
    );
    let r = s
        .fillet_corner(rect.lines[0], rect.lines[1], 1.0, &tol(), &opts())
        .unwrap();
    assert!(s.constraint(dim).is_ok(), "{r:?}");
    assert!(r.removed.contains(&rect.ends[1][0]));
    near(ends(&s, rect.lines[0]).1, 9.0, 0.0);
    near(ends(&s, rect.lines[1]).0, 10.0, 1.0);

    // Corner between the line along y = 0 and the arc of radius 5 about the
    // origin at (5, 0). Radius 1 inside: centre (sqrt(15), 1).
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let (a, b) = (pt(&mut s, 5.0, 0.0), pt(&mut s, 0.0, 5.0));
    let arc = s.add_arc(c, a, b, true).unwrap();
    let far = pt(&mut s, 0.0, 0.0);
    let line = s.add_line(far, a).unwrap();
    let r = s.fillet_corner(line, arc, 1.0, &tol(), &opts()).unwrap();
    near(ends(&s, line).1, 15f64.sqrt(), 0.0);
    near(ends(&s, arc).0, 1.25 * 15f64.sqrt(), 1.25);
    assert_eq!(r.solve.status, Status::Solved);

    // Too large a radius, or no corner, changes nothing.
    let mut s = Sketch::new();
    let (l, _) = square(&mut s);
    let was = s.clone();
    assert!(s.fillet_corner(l[0], l[1], 20.0, &tol(), &opts()).is_err());
    assert!(s.fillet_corner(l[0], l[2], 1.0, &tol(), &opts()).is_err());
    assert_eq!(s, was);
}

#[test]
fn chamfer_corners() {
    // Distances 2 along the bottom and 3 along the left side of the square.
    let mut s = Sketch::new();
    let (l, p) = square(&mut s);
    let r = s
        .chamfer_corner(l[0], l[3], 2.0, 3.0, &tol(), &opts())
        .unwrap();
    near(ends(&s, l[0]).0, 2.0, 0.0);
    near(ends(&s, l[3]).1, 0.0, 3.0);
    let dims = kinds(&s, |k| matches!(k, K::Distance { a, .. } if *a == p[0]));
    assert_eq!(dims, 2);
    assert!(r.removed_constraints.is_empty());
    let area = s.profiles(&tol()).unwrap().profiles[0].outer.area;
    assert!((area - 97.0).abs() < 1e-8);
    // The opposite corner, equal distances: from (10, 9) to (9, 10).
    let r = s
        .chamfer_corner(l[1], l[2], 1.0, 1.0, &tol(), &opts())
        .unwrap();
    near(ends(&s, l[1]).1, 10.0, 9.0);
    near(ends(&s, l[2]).0, 9.0, 10.0);
    assert_eq!(r.created_constraints.len(), 4);
    // Longer than a side.
    let was = s.clone();
    assert!(
        s.chamfer_corner(l[0], l[1], 20.0, 1.0, &tol(), &opts())
            .is_err()
    );
    assert_eq!(s, was);
}

#[test]
fn chamfer_line_and_arc() {
    // Straight distance 1 from (5, 0) along both the line to the origin and
    // the arc of radius 5: (4, 0) and (4.9, sqrt(0.99)).
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    let (a, b) = (pt(&mut s, 5.0, 0.0), pt(&mut s, 0.0, 5.0));
    let arc = s.add_arc(c, a, b, true).unwrap();
    let far = pt(&mut s, 0.0, 0.0);
    let line = s.add_line(far, a).unwrap();
    let r = s
        .chamfer_corner(line, arc, 1.0, 1.0, &tol(), &opts())
        .unwrap();
    near(ends(&s, line).1, 4.0, 0.0);
    near(ends(&s, arc).0, 4.9, 0.99f64.sqrt());
    assert_eq!(r.solve.status, Status::Solved);
}
