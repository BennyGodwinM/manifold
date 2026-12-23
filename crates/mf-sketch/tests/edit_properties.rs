//! Property tests of the editing operations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::{PI, TAU};

use common::*;
use mf_math::{DVec2, Tol};
use mf_sketch::{
    ConstraintKind as K, CornerJoin, EditOptions, EditReport, End, EntityId, Geometry, Side,
    Sketch, SketchError, Status,
};
use proptest::prelude::*;

#[derive(Debug, Clone)]
struct Op {
    kind: usize,
    a: prop::sample::Index,
    b: prop::sample::Index,
    x: f64,
    y: f64,
    size: f64,
}

fn op() -> impl Strategy<Value = Op> {
    (
        0..11usize,
        any::<prop::sample::Index>(),
        any::<prop::sample::Index>(),
        -5.0f64..25.0,
        -5.0f64..25.0,
        0.2f64..4.0,
    )
        .prop_map(|(kind, a, b, x, y, size)| Op {
            kind,
            a,
            b,
            x,
            y,
            size,
        })
}

/// A dimensioned square, a circle and a line across it, an ellipse and a
/// spline.
fn start() -> Sketch {
    let mut s = Sketch::new();
    let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| pt(&mut s, x, y));
    let l = [0, 1, 2, 3].map(|i| s.add_line(p[i], p[(i + 1) % 4]).unwrap());
    con(&mut s, K::Horizontal { line: l[0] });
    con(&mut s, K::Vertical { line: l[1] });
    con(
        &mut s,
        K::Length {
            line: l[0],
            value: 10.0,
        },
    );
    let c = pt(&mut s, 10.0, 5.0);
    let circle = s.add_circle(c, 3.0).unwrap();
    con(
        &mut s,
        K::Radius {
            curve: circle,
            value: 3.0,
        },
    );
    segment(&mut s, (-3.0, 4.0), (16.0, 6.0));
    let e = pt(&mut s, 18.0, 15.0);
    s.add_ellipse(e, 4.0, 2.0, 0.4).unwrap();
    let q: Vec<_> = [(1.0, 13.0), (4.0, 17.0), (8.0, 12.0), (12.0, 16.0)]
        .iter()
        .map(|&(x, y)| pt(&mut s, x, y))
        .collect();
    s.add_spline(&q).unwrap();
    s
}

fn curves(s: &Sketch) -> Vec<EntityId> {
    s.entities()
        .filter(|(_, e)| !matches!(e.geometry, Geometry::Point { .. }))
        .map(|(i, _)| i)
        .collect()
}

fn apply(s: &mut Sketch, op: &Op) -> Option<Result<EditReport, SketchError>> {
    let (tol, o) = (Tol::default(), EditOptions::default());
    let all = curves(s);
    if all.is_empty() {
        return None;
    }
    let a = all[op.a.index(all.len())];
    // Another curve ending where `a` does, if there is one.
    let ends = |s: &Sketch, id| {
        s.entity(id)
            .unwrap()
            .geometry
            .end_points()
            .into_iter()
            .flatten()
            .map(|p| s.point(p).unwrap())
            .collect::<Vec<DVec2>>()
    };
    let mine = ends(s, a);
    let next: Vec<EntityId> = all
        .iter()
        .copied()
        .filter(|&i| {
            i != a
                && ends(s, i)
                    .iter()
                    .any(|p| mine.iter().any(|q| q.distance(*p) < 1e-6))
        })
        .collect();
    let b = if next.is_empty() {
        all[op.b.index(all.len())]
    } else {
        next[op.b.index(next.len())]
    };
    let at = DVec2::new(op.x, op.y);
    // Keep the sketch from growing without end.
    let small = all.len() < 30;
    Some(match op.kind {
        0 => s.trim(a, at, &tol, &o),
        1 => s.extend(a, if op.x > 10.0 { End::End } else { End::Start }, &tol, &o),
        2 => s.break_at(a, at, &tol, &o),
        3 => s.fillet_corner(a, b, op.size, &tol, &o),
        4 => s.chamfer_corner(a, b, op.size, op.size * 0.7, &tol, &o),
        5 if small => {
            let side = if op.x > 10.0 { Side::Left } else { Side::Right };
            let join = if op.y > 10.0 {
                CornerJoin::Arc
            } else {
                CornerJoin::Extend
            };
            s.offset(&[a, b], op.size, side, join, &tol, &o)
        }
        6 if small => {
            let axis = all
                .iter()
                .copied()
                .find(|&i| matches!(s.entity(i).unwrap().geometry, Geometry::Line { .. }))?;
            s.mirror(&[a], axis, op.x > 10.0, &tol, &o)
        }
        7 if small => s.translate_copy(&[a, b], at, &tol, &o),
        8 if small => s.rotate_copy(&[a], at, 2, op.size, &tol, &o),
        9 if small => s.scale_copy(&[a], at, op.size, &tol, &o),
        _ => s.trim(b, at, &tol, &o),
    })
}

fn text(s: &Sketch) -> String {
    serde_json::to_string(s).unwrap()
}

/// Corners of a convex polygon, counter-clockwise, on a circle of radius 10.
fn convex() -> impl Strategy<Value = Vec<DVec2>> {
    prop::collection::vec(0.3f64..1.0, 3..9).prop_map(|steps| {
        let total: f64 = steps.iter().sum();
        let mut at = 0.0;
        steps
            .iter()
            .map(|w| {
                at += w / total * TAU;
                DVec2::from_angle(at) * 10.0
            })
            .collect()
    })
}

fn polygon(p: &[DVec2]) -> (Sketch, Vec<EntityId>) {
    let mut s = Sketch::new();
    let ids: Vec<_> = p.iter().map(|v| pt(&mut s, v.x, v.y)).collect();
    let lines = (0..ids.len())
        .map(|i| s.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap())
        .collect();
    (s, lines)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn operations_keep_sketches_sound(ops in prop::collection::vec(op(), 1..10)) {
        let tol = Tol::default();
        let mut s = start();
        prop_assert_eq!(solve(&mut s).status, Status::Solved);
        for op in &ops {
            let before = text(&s);
            match apply(&mut s, op) {
                Some(Ok(report)) => {
                    prop_assert_eq!(report.solve.status, Status::Solved, "{:?}", op);
                    // Loading validates every entity and constraint.
                    let back: Sketch = serde_json::from_str(&text(&s)).unwrap();
                    prop_assert_eq!(&back, &s);
                    prop_assert_eq!(diagnose(&s).status, Status::Solved, "{:?}", op);
                    s.profiles(&tol).unwrap();
                }
                Some(Err(e)) => {
                    prop_assert_eq!(text(&s), before, "{:?} {:?}", op, e);
                }
                None => {}
            }
        }
    }

    #[test]
    fn convex_offset_area(p in convex(), d in 0.1f64..5.0) {
        let (mut s, lines) = polygon(&p);
        let n = p.len();
        let area: f64 = (0..n).map(|i| p[i].perp_dot(p[(i + 1) % n])).sum::<f64>() * 0.5;
        let perimeter: f64 = (0..n).map(|i| p[i].distance(p[(i + 1) % n])).sum();
        s.offset(&lines, d, Side::Outward, CornerJoin::Arc, &Tol::default(), &EditOptions::default())
            .unwrap();
        let out = s.profiles(&Tol::default()).unwrap();
        prop_assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let got = out.profiles[0].outer.area;
        let want = area + perimeter * d + PI * d * d;
        prop_assert!((got - want).abs() < 1e-7 * want, "{got} != {want}");
    }
}
