//! Intersections involving NURBS geometry.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{iv, tol};
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval};
use std::f64::consts::TAU;

fn p2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn bezier2(pts: &[(f64, f64)]) -> Curve2 {
    let p = pts.len() - 1;
    let mut k = vec![0.0; p + 1];
    k.extend(vec![1.0; p + 1]);
    let pts = pts.iter().map(|&(x, y)| p2(x, y)).collect();
    Curve2::Nurbs(NurbsCurve2::new(p, k, pts, None).unwrap())
}

fn run(a: &Curve2, ra: Interval, b: &Curve2, rb: Interval) -> CurveCurve<DVec2> {
    curve_curve_2d(a, ra, b, rb, &tol(), &SolveOptions::default()).unwrap()
}

fn on_curves(a: &Curve2, b: &Curve2, r: &CurveCurve<DVec2>) {
    for h in &r.points {
        assert!(a.eval(h.t_a).distance(h.point) <= 1e-5);
        assert!(b.eval(h.t_b).distance(h.point) <= 1e-5);
    }
}

#[test]
fn two_cubics_crossing_three_times() {
    let a = bezier2(&[(0.0, 0.0), (1.0, 3.0), (2.0, -3.0), (3.0, 0.0)]);
    let b = bezier2(&[(-0.5, 0.2), (1.0, 0.0), (2.0, 0.0), (3.5, -0.2)]);
    let u = iv(0.0, 1.0);
    let r = run(&a, u, &b, u);
    assert_eq!(r.points.len(), 3, "{r:?}");
    // Both are point-symmetric about (1.5, 0).
    assert!(r.points[1].point.distance(p2(1.5, 0.0)) < 1e-9);
    assert!((r.points[0].point + r.points[2].point).distance(p2(3.0, 0.0)) < 1e-9);
    assert!(r.points.iter().all(|h| h.kind == HitKind::Transversal));
    on_curves(&a, &b, &r);
}

#[test]
fn nurbs_tangent_to_a_line() {
    // y = (1 - 2t)², x = 2t: touches y = 0 at (1, 0).
    let a = bezier2(&[(0.0, 1.0), (1.0, -1.0), (2.0, 1.0)]);
    let line = Curve2::Line(Line2::new(p2(-1.0, 0.0), DVec2::X).unwrap());
    let r = run(&a, iv(0.0, 1.0), &line, iv(0.0, 5.0));
    assert_eq!(r.points.len(), 1, "{r:?}");
    assert_eq!(r.points[0].kind, HitKind::Tangent);
    assert!((r.points[0].t_a - 0.5).abs() < 1e-5 && (r.points[0].t_b - 2.0).abs() < 1e-5);
    assert!(r.overlaps.is_empty());
    // Lifted by less than the tolerance it still touches once; lowered, too.
    for dy in [4e-6, -4e-6] {
        let line = Curve2::Line(Line2::new(p2(-1.0, dy), DVec2::X).unwrap());
        let r = run(&a, iv(0.0, 1.0), &line, iv(0.0, 5.0));
        assert_eq!(r.points.len(), 1, "{dy} {r:?}");
        assert_eq!(r.points[0].kind, HitKind::Tangent);
    }
    let line = Curve2::Line(Line2::new(p2(-1.0, -5e-5), DVec2::X).unwrap());
    assert!(run(&a, iv(0.0, 1.0), &line, iv(0.0, 5.0)).points.is_empty());
}

#[test]
fn rational_circle_overlaps_exact_circle() {
    let c = Curve2::Circle(Circle2::new(p2(1.0, 2.0), DVec2::X, 5.0, false).unwrap());
    let n = Curve2::Nurbs(c.to_nurbs(iv(0.0, TAU)).unwrap());
    let r = run(&n, n.domain(), &c, iv(0.0, TAU));
    assert!(r.points.is_empty(), "{r:?}");
    let a: f64 = r.overlaps.iter().map(|o| o.a.length()).sum();
    let b: f64 = r.overlaps.iter().map(|o| o.b.length()).sum();
    assert!(
        (a - n.domain().length()).abs() < 1e-6 && (b - TAU).abs() < 1e-6,
        "{r:?}"
    );
    assert!(r.overlaps.iter().all(|o| o.same_direction));
    let back = run(&c.reversed(), iv(-TAU, 0.0), &n, n.domain());
    assert!(
        back.points.is_empty() && !back.overlaps.is_empty(),
        "{back:?}"
    );
    assert!(back.overlaps.iter().all(|o| !o.same_direction));
}

#[test]
fn partial_overlap_of_split_nurbs() {
    let Curve2::Nurbs(n) = bezier2(&[(0.0, 0.0), (1.0, 3.0), (2.0, -3.0), (3.0, 0.0)]) else {
        unreachable!()
    };
    let n = n.insert_knot(0.3, 1).unwrap().insert_knot(0.7, 1).unwrap();
    let c = Curve2::Nurbs(n);
    let r = run(&c, iv(0.0, 0.6), &c, iv(0.4, 1.0));
    assert_eq!(r.overlaps.len(), 1, "{r:?}");
    assert!(r.points.is_empty(), "{r:?}");
    let o = r.overlaps[0];
    assert!(
        (o.a.lo - 0.4).abs() < 1e-6 && (o.a.hi - 0.6).abs() < 1e-6,
        "{o:?}"
    );
}

#[test]
fn self_crossing_curve_gives_both_branches() {
    // A loop crossing itself on the line x = 1.5.
    let a = bezier2(&[(0.0, 0.0), (5.0, 3.0), (-2.0, 3.0), (3.0, 0.0)]);
    let line = Curve2::Line(Line2::new(p2(1.5, -1.0), DVec2::Y).unwrap());
    let y = |t: f64| 9.0 * t * (1.0 - t);
    let r = run(&line, iv(0.0, 10.0), &a, iv(0.0, 1.0));
    // x(t) - 1.5 has three zeros: t = 1/2 and a symmetric pair at one height.
    assert_eq!(r.points.len(), 3, "{r:?}");
    assert!(r.points.iter().all(|h| (h.point.y - y(h.t_b)).abs() < 1e-9));
    on_curves(&line, &a, &r);
}

/// Bicubic patch over [-3, 3]² with a dome in the middle.
fn dome() -> NurbsSurface {
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let mut pts = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            let inner = |x: i32| x == 1 || x == 2;
            let z = if inner(i) && inner(j) { 2.0 } else { 0.0 };
            pts.push(DVec3::new(
                f64::from(i) * 2.0 - 3.0,
                f64::from(j) * 2.0 - 3.0,
                z,
            ));
        }
    }
    NurbsSurface::new((3, 3), k.clone(), k, pts, None).unwrap()
}

fn surf(curve: &Curve3, range: Interval, s: &Surface) -> CurveSurface {
    let o = SolveOptions::default();
    curve_surface(curve, range, s, s.domain(), &tol(), &o).unwrap()
}

#[test]
fn nurbs_curve_through_nurbs_surface_twice() {
    let k = vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0];
    let pts = vec![
        DVec3::new(-2.5, 0.1, -0.5),
        DVec3::new(-1.0, 0.1, 2.0),
        DVec3::new(1.0, 0.1, 2.0),
        DVec3::new(2.5, 0.1, -0.5),
    ];
    let c = Curve3::Nurbs(NurbsCurve3::new(2, k, pts, None).unwrap());
    let s = Surface::Nurbs(dome());
    let r = surf(&c, c.domain(), &s);
    assert_eq!(r.points.len(), 2, "{r:?}");
    assert!(r.overlaps.is_empty());
    for h in &r.points {
        assert!(c.eval(h.t).distance(s.eval(h.u, h.v)) <= 1e-5, "{h:?}");
        assert_eq!(h.kind, HitKind::Transversal);
    }
    assert!((r.points[0].t + r.points[1].t - 1.0).abs() < 1e-7);
}

#[test]
fn curves_lying_on_a_nurbs_surface_overlap() {
    let s = dome();
    for c in [s.iso_curve_u(0.3).unwrap(), s.iso_curve_v(0.5).unwrap()] {
        let r = surf(&c, c.domain(), &Surface::Nurbs(s.clone()));
        assert!(r.points.is_empty(), "{r:?}");
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        assert!((r.overlaps[0].length() - 1.0).abs() < 1e-6, "{r:?}");
    }
}

#[test]
fn line_tangent_to_nurbs_sphere_and_plane_patch() {
    let frame = Frame::from_origin_zx(DVec3::ZERO, DVec3::Z, DVec3::X, &tol()).unwrap();
    let sphere = Sphere::new(frame, 5.0).unwrap();
    let (u, v) = sphere.domain();
    let n = Surface::Nurbs(sphere.to_nurbs(u, v).unwrap());
    let line = Curve3::Line(Line3::new(DVec3::new(-10.0, 3.0, 4.0), DVec3::X).unwrap());
    let r = surf(&line, iv(0.0, 20.0), &n);
    assert_eq!(r.points.len(), 1, "{r:?}");
    assert_eq!(r.points[0].kind, HitKind::Tangent);
    assert!((r.points[0].t - 10.0).abs() < 2e-2, "{r:?}");
    // Through both poles of the NURBS sphere.
    let axis = Curve3::Line(Line3::new(DVec3::new(0.0, 0.0, -10.0), DVec3::Z).unwrap());
    let r = surf(&axis, iv(0.0, 20.0), &n);
    assert_eq!(r.points.len(), 2, "{r:?}");

    let plane = Plane::new(frame);
    let patch = Surface::Nurbs(plane.to_nurbs(iv(-2.0, 2.0), iv(-2.0, 2.0)).unwrap());
    let flat = Curve3::Line(Line3::new(DVec3::new(-10.0, 1.0, 0.0), DVec3::X).unwrap());
    let r = surf(&flat, iv(0.0, 20.0), &patch);
    assert!(r.points.is_empty(), "{r:?}");
    assert_eq!(r.overlaps.len(), 1, "{r:?}");
    assert!((r.overlaps[0].lo - 8.0).abs() < 1e-4 && (r.overlaps[0].hi - 12.0).abs() < 1e-4);
}

#[test]
fn curve_on_analytic_surface_by_subdivision() {
    let frame = Frame::from_origin_zx(DVec3::ZERO, DVec3::Z, DVec3::X, &tol()).unwrap();
    let cyl = Surface::Cylinder(Cylinder::new(frame, 3.0).unwrap());
    let circle = Curve3::Circle(Circle3::new(frame, 3.0).unwrap());
    let n = Curve3::Nurbs(circle.to_nurbs(iv(0.0, TAU)).unwrap());
    let o = SolveOptions::default();
    let uv = (iv(0.0, TAU), iv(-1.0, 1.0));
    let r = curve_surface(&n, n.domain(), &cyl, uv, &tol(), &o).unwrap();
    assert!(r.points.is_empty(), "{r:?}");
    assert_eq!(r.overlaps.len(), 1, "{r:?}");
}

/// Regression: a crossing next to another one, on a long line cell, was lost
/// when the local solve started far from it.
#[test]
fn crossing_far_from_the_middle_of_the_line_is_found() {
    let pts = [
        (0.0, 0.0),
        (0.0, 0.0),
        (-0.763_258_977_258_164_4, -1.438_562_087_610_781_4),
        (5.297_250_612_598_549, -3.159_426_614_775_744_4),
        (-6.048_590_137_312_527, -0.116_000_395_204_470_27),
        (1.692_494_188_470_472, -1.533_549_480_494_814_7),
    ];
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let pts = pts.iter().map(|&(x, y)| p2(x, y)).collect();
    let c = Curve2::Nurbs(NurbsCurve2::new(3, k, pts, None).unwrap());
    let d = DVec2::from_angle(2.503_553_161_623_524);
    let o = p2(-1.460_229_705_762_391_6, -0.250_311_030_276_469_7);
    let line = Curve2::Line(Line2::new(o - d * 10.0, d).unwrap());
    let r = run(&line, iv(0.0, 20.0), &c, iv(0.0, 3.0));
    assert_eq!(r.points.len(), 2, "{r:?}");
}
