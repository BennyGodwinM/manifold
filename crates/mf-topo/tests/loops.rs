//! Loop placement, loop self-intersection and vertex manifoldness.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::{PI, TAU};
use std::time::Instant;

use common::*;
use mf_geom::{
    Circle2, Circle3, Curve2, Curve3, Cylinder, Line3, NurbsCurve2, ParamCurve, Plane, Surface,
};
use mf_math::{DVec2, DVec3, Frame};
use mf_topo::{
    Body, BodyBuilder, BodyKind, CoedgeSpec, DefectKind as K, EdgeId, FaceId, TopoError, VertexId,
};

/// Kinds found by the builder, empty when the body is accepted.
fn kinds(b: BodyBuilder) -> Vec<K> {
    match b.build(&tol()) {
        Ok(body) => {
            assert_eq!(body.check(&tol()), vec![]);
            Vec::new()
        }
        Err(TopoError::Invalid(d)) => d.into_iter().map(|d| d.kind).collect(),
        Err(e) => panic!("{e}"),
    }
}

fn world(p: DVec2) -> DVec3 {
    DVec3::new(p.x, p.y, 0.0)
}

fn sheet() -> (BodyBuilder, FaceId) {
    let mut b = BodyBuilder::new(BodyKind::Sheet);
    let f = b.face(Surface::Plane(Plane::new(Frame::world())), false, None);
    (b, f)
}

/// A straight-sided loop on the `z = 0` plane, on the vertices given.
fn polygon_on(b: &mut BodyBuilder, f: FaceId, v: &[(VertexId, DVec2)]) {
    let coedges = (0..v.len())
        .map(|i| {
            let (a, z) = (v[i], v[(i + 1) % v.len()]);
            let line = Line3::through(world(a.1), world(z.1)).unwrap();
            let e = b.edge(Curve3::Line(line), span(0.0, a.1.distance(z.1)), a.0, z.0);
            use_edge(e, false, line2(a.1, z.1))
        })
        .collect();
    b.add_loop(f, coedges);
}

fn polygon(b: &mut BodyBuilder, f: FaceId, p: &[[f64; 2]]) -> Vec<(VertexId, DVec2)> {
    let v: Vec<_> = p
        .iter()
        .map(|&p| {
            let p = DVec2::from_array(p);
            (b.vertex(world(p)), p)
        })
        .collect();
    polygon_on(b, f, &v);
    v
}

fn square(x: f64, y: f64, s: f64, ccw: bool) -> [[f64; 2]; 4] {
    let mut p = [[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
    if !ccw {
        p.reverse();
    }
    p
}

fn circle(b: &mut BodyBuilder, f: FaceId, c: DVec2, r: f64, clockwise: bool, turn: f64) {
    let x = DVec3::new(turn.cos(), turn.sin(), 0.0);
    let z = if clockwise { -DVec3::Z } else { DVec3::Z };
    let frame = Frame {
        origin: world(c),
        x,
        y: z.cross(x),
        z,
    };
    let v = b.vertex(world(c) + x * r);
    let e = b.edge(
        Curve3::Circle(Circle3::new(frame, r).unwrap()),
        span(0.0, TAU),
        v,
        v,
    );
    let dir = DVec2::new(turn.cos(), turn.sin());
    let pc = Curve2::Circle(Circle2::new(c, dir, r, clockwise).unwrap());
    b.add_loop(f, vec![use_edge(e, false, (pc, span(0.0, TAU)))]);
}

#[test]
fn hole_inside_is_accepted() {
    let (mut b, f) = sheet();
    polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    polygon(&mut b, f, &square(2.0, 2.0, 2.0, false));
    circle(&mut b, f, DVec2::new(7.0, 7.0), 1.0, true, 0.3);
    assert_eq!(kinds(b), []);
}

#[test]
fn hole_outside_the_outer_loop() {
    let (mut b, f) = sheet();
    polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    polygon(&mut b, f, &square(12.0, 2.0, 2.0, false));
    assert_eq!(kinds(b), [K::InnerLoopOutside]);
}

#[test]
fn hole_crossing_the_outer_loop() {
    let (mut b, f) = sheet();
    polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    circle(&mut b, f, DVec2::new(10.0, 5.0), 1.0, true, 1.0);
    assert!(kinds(b).contains(&K::LoopCrossing));
}

#[test]
fn holes_crossing_each_other() {
    let (mut b, f) = sheet();
    polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    circle(&mut b, f, DVec2::new(4.0, 5.0), 1.5, true, 0.0);
    circle(&mut b, f, DVec2::new(6.0, 5.0), 1.5, true, 0.7);
    assert_eq!(kinds(b), [K::LoopCrossing]);
}

#[test]
fn hole_edge_lying_on_the_outer_edge() {
    let (mut b, f) = sheet();
    polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    polygon(&mut b, f, &square(0.0, 2.0, 2.0, false));
    assert!(kinds(b).contains(&K::LoopCrossing));
}

#[test]
fn touching_at_a_shared_vertex_is_allowed() {
    let (mut b, f) = sheet();
    let outer = polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    let corner = outer[0];
    let mut hole = vec![corner];
    for p in [DVec2::new(1.0, 3.0), DVec2::new(3.0, 1.0)] {
        hole.push((b.vertex(world(p)), p));
    }
    polygon_on(&mut b, f, &hole);
    assert_eq!(kinds(b), []);
}

#[test]
fn touching_without_a_shared_vertex_is_not() {
    let (mut b, f) = sheet();
    polygon(&mut b, f, &square(0.0, 0.0, 10.0, true));
    // Same place as the corner, but a vertex of its own.
    polygon(&mut b, f, &[[0.0, 0.0], [1.0, 3.0], [3.0, 1.0]]);
    assert!(kinds(b).contains(&K::LoopCrossing));
}

#[test]
fn close_concentric_circles_do_not_cross() {
    for gap in [1.0, 1e-3, 1e-4] {
        for turn in [0.0, 0.1, PI / 8.0, 2.0] {
            let (mut b, f) = sheet();
            circle(&mut b, f, DVec2::ZERO, 10.0, false, 0.0);
            circle(&mut b, f, DVec2::ZERO, 10.0 - gap, true, turn);
            assert_eq!(kinds(b), [], "gap {gap}, turn {turn}");
        }
    }
}

#[test]
fn circles_crossing_by_a_hair() {
    let (mut b, f) = sheet();
    circle(&mut b, f, DVec2::ZERO, 10.0, false, 0.0);
    circle(&mut b, f, DVec2::new(1e-3, 0.0), 9.9995, true, 1.0);
    let found = kinds(b);
    assert!(found.contains(&K::LoopCrossing), "{found:?}");
}

#[test]
fn self_intersecting_loop() {
    let (mut b, f) = sheet();
    // A lopsided bow tie with positive area.
    polygon(&mut b, f, &[[0.0, 0.0], [4.0, 3.0], [4.0, 0.0], [0.0, 1.0]]);
    let found = kinds(b);
    assert!(found.contains(&K::LoopSelfIntersection), "{found:?}");
    assert!(!found.contains(&K::LoopCrossing));
}

/// A sheet on a cylinder of radius 2 between `v = 0` and `v = 5`, with a round
/// hole (in parameter space the hole is a square) starting at angle `at`.
fn drum(at: f64, v: f64, shift: f64) -> Vec<K> {
    let r = 2.0;
    let frame = Frame::world();
    let mut b = BodyBuilder::new(BodyKind::Sheet);
    let f = b.face(
        Surface::Cylinder(Cylinder::new(frame, r).unwrap()),
        false,
        None,
    );
    let point = |u: f64, v: f64| DVec3::new(r * u.cos(), r * u.sin(), v);
    let ring = |b: &mut BodyBuilder, u: [f64; 2], h: [f64; 2], hole: bool, shift: f64| {
        let corners = [(u[0], h[0]), (u[1], h[0]), (u[1], h[1]), (u[0], h[1])];
        let ids: Vec<VertexId> = corners
            .iter()
            .map(|&(u, v)| b.vertex(point(u, v)))
            .collect();
        let arc = |b: &mut BodyBuilder, h: f64, from: usize, to: usize| {
            let circle = Circle3::new(
                Frame {
                    origin: DVec3::Z * h,
                    ..frame
                },
                r,
            )
            .unwrap();
            b.edge(Curve3::Circle(circle), span(u[0], u[1]), ids[from], ids[to])
        };
        let up = |b: &mut BodyBuilder, i: usize, from: usize, to: usize| {
            let line = Line3::through(point(u[i], h[0]), point(u[i], h[1])).unwrap();
            b.edge(
                Curve3::Line(line),
                span(0.0, h[1] - h[0]),
                ids[from],
                ids[to],
            )
        };
        let bottom: EdgeId = arc(b, h[0], 0, 1);
        let top = arc(b, h[1], 3, 2);
        let (left, right) = (up(b, 0, 0, 3), up(b, 1, 1, 2));
        let uv = |i: usize| DVec2::new(corners[i].0 + shift, corners[i].1);
        let side = |e, rev, a: usize, z: usize| use_edge(e, rev, line2(uv(a), uv(z)));
        let mut loop_: Vec<CoedgeSpec> = vec![
            side(bottom, false, 0, 1),
            side(right, false, 1, 2),
            side(top, true, 2, 3),
            side(left, true, 3, 0),
        ];
        if hole {
            loop_ = vec![
                side(left, false, 0, 3),
                side(top, false, 3, 2),
                side(right, true, 2, 1),
                side(bottom, true, 1, 0),
            ];
        }
        b.add_loop(f, loop_);
    };
    ring(&mut b, [0.0, 4.0], [0.0, 5.0], false, 0.0);
    ring(&mut b, [at, at + 1.0], [v, v + 1.0], true, shift);
    kinds(b)
}

#[test]
fn holes_on_a_periodic_surface() {
    assert_eq!(drum(1.0, 2.0, 0.0), []);
    // The same hole written one period away is the same hole.
    assert_eq!(drum(1.0, 2.0, TAU), []);
    assert_eq!(drum(1.0, 2.0, -TAU), []);
    assert_eq!(drum(4.5, 2.0, 0.0), [K::InnerLoopOutside]);
    assert_eq!(drum(1.0, 7.0, 0.0), [K::InnerLoopOutside]);
    assert!(drum(3.5, 2.0, 0.0).contains(&K::LoopCrossing));
}

/// Two unit boxes meeting only at the corner `(1, 1, 1)`, sharing that vertex.
#[test]
fn solids_pinched_at_a_vertex() {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let f = Frame::world();
    add_box(&mut b, f, DVec3::ZERO, DVec3::ONE, None, false);
    add_box(&mut b, f, DVec3::ONE, DVec3::ONE, None, false);
    let good = b.build(&tol()).unwrap();
    let mut d = good.data().clone();
    // Vertex 7 ends the first box and vertex 8 starts the second.
    let fix = |v: &mut VertexId| {
        if v.0 >= 8 {
            v.0 -= 1;
        }
    };
    d.vertices.remove(8);
    for e in &mut d.edges {
        fix(&mut e.start);
        fix(&mut e.end);
    }
    let found = Body::try_from(d).unwrap().check(&tol());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, K::NonManifoldVertex);
    assert_eq!(found[0].entity, mf_topo::Entity::Vertex(VertexId(7)));
}

#[test]
fn boxes_holes_and_cavities_anywhere_are_clean() {
    for q in [
        [0.3, -0.7, 0.2, 0.9],
        [0.9, 0.1, -0.4, 0.2],
        [0.0, 0.0, 0.0, 1.0],
    ] {
        for origin in [[0.0; 3], [412.5, -77.25, 1.0e3]] {
            let f = frame(origin, q);
            for hole in [None, Some(0.4), Some(1.49)] {
                let body = try_build(f, DVec3::new(3.0, 3.0, 7.0), hole, BodyKind::Solid);
                assert_eq!(body.unwrap().check(&tol()), vec![]);
            }
        }
    }
}

/// An extruded regular polygon with `n` sides.
fn prism(n: usize) -> Body {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let at = |i: usize, z: f64| {
        let a = TAU * (i % n) as f64 / n as f64;
        DVec3::new(100.0 * a.cos(), 100.0 * a.sin(), z)
    };
    let low: Vec<VertexId> = (0..n).map(|i| b.vertex(at(i, 0.0))).collect();
    let high: Vec<VertexId> = (0..n).map(|i| b.vertex(at(i, 10.0))).collect();
    let edge = |b: &mut BodyBuilder, v: [VertexId; 2], p: [DVec3; 2]| {
        let line = Line3::through(p[0], p[1]).unwrap();
        b.edge(
            Curve3::Line(line),
            span(0.0, p[0].distance(p[1])),
            v[0],
            v[1],
        )
    };
    let (mut bottom, mut top, mut up) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        let j = (i + 1) % n;
        bottom.push(edge(&mut b, [low[i], low[j]], [at(i, 0.0), at(j, 0.0)]));
        top.push(edge(&mut b, [high[i], high[j]], [at(i, 10.0), at(j, 10.0)]));
        up.push(edge(&mut b, [low[i], high[i]], [at(i, 0.0), at(i, 10.0)]));
    }
    for (z, edges, down) in [(0.0, &bottom, true), (10.0, &top, false)] {
        let y = if down { -DVec3::Y } else { DVec3::Y };
        let plane = Frame {
            origin: DVec3::Z * z,
            x: DVec3::X,
            y,
            z: DVec3::X.cross(y),
        };
        let uv = |p: DVec3| {
            let l = plane.point_to_local(p);
            DVec2::new(l.x, l.y)
        };
        let face = b.face(Surface::Plane(Plane::new(plane)), false, None);
        let loop_ = (0..n)
            .map(|k| {
                let i = if down { n - 1 - k } else { k };
                let (mut s, mut e) = (at(i, z), at(i + 1, z));
                if down {
                    std::mem::swap(&mut s, &mut e);
                }
                use_edge(edges[i], down, line2(uv(s), uv(e)))
            })
            .collect();
        b.add_loop(face, loop_);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let w = at(i, 0.0).distance(at(j, 0.0));
        let x = (at(j, 0.0) - at(i, 0.0)).normalize();
        let plane = Frame {
            origin: at(i, 0.0),
            x,
            y: DVec3::Z,
            z: x.cross(DVec3::Z),
        };
        let face = b.face(Surface::Plane(Plane::new(plane)), false, None);
        let c = [[0.0, 0.0], [w, 0.0], [w, 10.0], [0.0, 10.0]].map(DVec2::from_array);
        b.add_loop(
            face,
            vec![
                use_edge(bottom[i], false, line2(c[0], c[1])),
                use_edge(up[j], false, line2(c[1], c[2])),
                use_edge(top[i], true, line2(c[2], c[3])),
                use_edge(up[i], true, line2(c[3], c[0])),
            ],
        );
    }
    b.build(&tol()).unwrap()
}

#[test]
fn checking_a_500_face_prism_is_quick() {
    let body = prism(498);
    assert_eq!(body.face_ids().len(), 500);
    let best = (0..5)
        .map(|_| {
            let start = Instant::now();
            assert_eq!(body.check(&tol()), vec![]);
            start.elapsed()
        })
        .min()
        .unwrap();
    println!("check of a 500-face prism: {best:?}");
    // The budget is 5 ms in release; leave room for debug and slow machines.
    let limit = if cfg!(debug_assertions) { 250 } else { 25 };
    assert!(best.as_millis() < limit, "{best:?}");
}

#[test]
fn spline_pcurve_that_loops_over_itself() {
    let mut d = cube().data().clone();
    let c = &mut d.coedges[0];
    let at = |s: f64| c.pcurve.eval(s);
    let (a, z) = (at(c.pcurve_range.lo), at(c.pcurve_range.hi));
    let (along, across) = (z - a, (z - a).perp());
    // A cubic whose control polygon crosses, so the curve makes a knot.
    let points = vec![a, a + along * 2.0 + across, a - along + across, z];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    c.pcurve = Curve2::Nurbs(NurbsCurve2::new(3, knots, points, None).unwrap());
    c.pcurve_range = span(0.0, 1.0);
    let found = Body::try_from(d).unwrap().check(&tol());
    assert!(
        found.iter().any(|d| d.kind == K::LoopSelfIntersection),
        "{found:?}"
    );
}

#[test]
fn coincident_loops_are_reported_and_terminate() {
    let (mut b, f) = sheet();
    circle(&mut b, f, DVec2::ZERO, 10.0, false, 0.0);
    circle(&mut b, f, DVec2::ZERO, 10.0, true, 1.0);
    let start = Instant::now();
    assert!(kinds(b).contains(&K::LoopCrossing));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
