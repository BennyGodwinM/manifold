//! Profile extraction: loops, nesting, orientation, areas and diagnostics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;

use common::*;
use mf_geom::ParamCurve;
use mf_math::{DVec2, Tol};
use mf_sketch::{Diagnostic, Loop, Profiles, Sketch};

fn profiles(s: &Sketch) -> Profiles {
    s.profiles(&Tol::default()).unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8 * b.abs().max(1.0), "{a} != {b}");
}

/// Curves join head to tail all the way round.
fn assert_closed(l: &Loop) {
    let ends: Vec<(DVec2, DVec2)> = l
        .edges
        .iter()
        .map(|e| {
            let (a, b) = (e.curve.eval(e.range.lo), e.curve.eval(e.range.hi));
            if e.reversed { (b, a) } else { (a, b) }
        })
        .collect();
    for (i, e) in ends.iter().enumerate() {
        assert!(
            e.1.distance(ends[(i + 1) % ends.len()].0) < 1e-5,
            "{ends:?}"
        );
    }
}

fn circle(s: &mut Sketch, x: f64, y: f64, r: f64) -> mf_sketch::EntityId {
    let c = pt(s, x, y);
    s.add_circle(c, r).unwrap()
}

#[test]
fn rectangle_with_round_hole() {
    let mut s = Sketch::new();
    rectangle(&mut s, 0.0, 0.0, 10.0, 6.0);
    let hole = circle(&mut s, 4.0, 3.0, 2.0);
    let out = profiles(&s);
    assert!(out.diagnostics.is_empty(), "{out:?}");
    assert_eq!(out.profiles.len(), 1);
    let p = &out.profiles[0];
    close(p.outer.area, 60.0);
    assert_eq!(p.outer.edges.len(), 4);
    assert_eq!(p.holes.len(), 1);
    close(p.holes[0].area, -4.0 * PI);
    assert_eq!(p.holes[0].edges[0].source, hole);
    assert!(p.holes[0].edges[0].reversed);
    assert_closed(&p.outer);
}

#[test]
fn two_disjoint_rectangles() {
    let mut s = Sketch::new();
    rectangle(&mut s, 0.0, 0.0, 2.0, 3.0);
    rectangle(&mut s, 5.0, 0.0, 4.0, 1.0);
    let out = profiles(&s);
    assert_eq!(out.profiles.len(), 2);
    close(out.profiles[0].outer.area, 6.0);
    close(out.profiles[1].outer.area, 4.0);
    assert!(out.profiles.iter().all(|p| p.holes.is_empty()));
}

#[test]
fn island_in_a_hole() {
    let mut s = Sketch::new();
    // Island first, so that order does not decide the nesting.
    circle(&mut s, 0.0, 0.0, 1.0);
    circle(&mut s, 0.0, 0.0, 3.0);
    rectangle(&mut s, -5.0, -5.0, 10.0, 10.0);
    let out = profiles(&s);
    assert_eq!(out.profiles.len(), 2);
    close(out.profiles[0].outer.area, PI);
    assert!(out.profiles[0].holes.is_empty());
    close(out.profiles[1].outer.area, 100.0);
    close(out.profiles[1].holes[0].area, -9.0 * PI);
}

#[test]
fn slot_with_arcs() {
    let mut s = Sketch::new();
    slot(&mut s, 20.0, 5.0);
    let out = profiles(&s);
    assert!(out.diagnostics.is_empty(), "{out:?}");
    let outer = &out.profiles[0].outer;
    assert_eq!(outer.edges.len(), 4);
    close(outer.area, 200.0 + 25.0 * PI);
    assert_closed(outer);
}

#[test]
fn ellipse_and_closed_spline() {
    let mut s = Sketch::new();
    let c = pt(&mut s, 0.0, 0.0);
    // Second radius larger: the axes are swapped for the curve.
    s.add_ellipse(c, 2.0, 5.0, 0.3).unwrap();
    let out = profiles(&s);
    close(out.profiles[0].outer.area, 10.0 * PI);

    let mut s = Sketch::new();
    let p: Vec<_> = [(0.0, 0.0), (4.0, 0.0), (2.0, 3.0)]
        .iter()
        .map(|&(x, y)| pt(&mut s, x, y))
        .collect();
    s.add_spline(&[p[0], p[1], p[2], p[0]]).unwrap();
    let out = profiles(&s);
    let outer = &out.profiles[0].outer;
    assert!(outer.area > 0.0);
    // Against a fine polygon of the same curve.
    let e = &outer.edges[0];
    let n = 20000;
    let at = |i: usize| {
        e.curve
            .eval(e.range.lo + e.range.length() * i as f64 / n as f64)
    };
    let poly: f64 = (0..n).map(|i| at(i).perp_dot(at(i + 1))).sum::<f64>() * 0.5;
    assert!((outer.area - poly.abs()).abs() < 1e-4);
}

#[test]
fn open_chain_and_t_junction() {
    let mut s = Sketch::new();
    let (a, [_, end]) = segment(&mut s, (0.0, 0.0), (5.0, 0.0));
    let far = pt(&mut s, 5.0, 5.0);
    let b = s.add_line(end, far).unwrap();
    let out = profiles(&s);
    assert!(out.profiles.is_empty());
    assert_eq!(
        out.diagnostics,
        vec![Diagnostic::OpenChain {
            entities: vec![a, b]
        }]
    );

    let (c, _) = segment(&mut s, (5.0, 0.0), (9.0, 0.0));
    let out = profiles(&s);
    assert!(out.profiles.is_empty());
    assert!(out.diagnostics.contains(&Diagnostic::Branch {
        at: DVec2::new(5.0, 0.0),
        entities: vec![a, b, c],
    }));
    assert!(out.diagnostics.contains(&Diagnostic::OpenChain {
        entities: vec![a, b, c]
    }));
}

#[test]
fn zero_length_and_construction() {
    let mut s = Sketch::new();
    let (z, _) = segment(&mut s, (1.0, 1.0), (1.0, 1.0));
    let helper = circle(&mut s, 0.0, 0.0, 3.0);
    s.set_construction(helper, true).unwrap();
    let out = profiles(&s);
    assert!(out.profiles.is_empty());
    assert_eq!(out.diagnostics, vec![Diagnostic::ZeroLength { entity: z }]);
}
