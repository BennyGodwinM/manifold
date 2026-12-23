//! Surface-surface closed forms against hand-derived answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

#[path = "common/ssi.rs"]
mod ssi;

use std::f64::consts::{FRAC_PI_4, SQRT_2};

use mf_geom::*;
use mf_math::{DVec3, Interval, Tol};
use ssi::*;

const Z: [f64; 3] = [0.0, 0.0, 1.0];
const O: [f64; 3] = [0.0; 3];

fn near(a: DVec3, b: [f64; 3]) {
    assert!(a.distance(DVec3::from_array(b)) < 1e-9, "{a:?} != {b:?}");
}

fn wide() -> (Interval, Interval) {
    (iv(-20.0, 20.0), iv(-20.0, 20.0))
}

fn tall() -> (Interval, Interval) {
    (full(), iv(-10.0, 10.0))
}

/// Cone of half angle 45 degrees with its apex at the origin: `x2 + y2 = z2`,
/// `z >= 0`.
fn cone45() -> Surface {
    cone(O, Z, 0.0, FRAC_PI_4)
}

fn cone_range() -> (Interval, Interval) {
    (full(), iv(0.0, 10.0))
}

/// Circles of the result as (centre, radius, axis).
fn circles(r: &SurfaceSurface) -> Vec<(DVec3, f64, DVec3)> {
    let mut out: Vec<(DVec3, f64, DVec3)> = r
        .curves
        .iter()
        .map(|c| match &c.curve {
            Curve3::Circle(c) => (c.frame().origin, c.radius(), c.frame().z),
            other => panic!("not a circle: {other:?}"),
        })
        .collect();
    // A circle cut at seams appears in several pieces.
    out.dedup_by(|a, b| a.0.distance(b.0) < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    out
}

fn one_circle(r: &SurfaceSurface, centre: [f64; 3], radius: f64, axis: [f64; 3]) {
    let c = circles(r);
    assert_eq!(c.len(), 1, "{}", summary(r));
    near(c[0].0, centre);
    assert!((c[0].1 - radius).abs() < 1e-9, "radius {}", c[0].1);
    assert!(c[0].2.cross(DVec3::from_array(axis).normalize()).length() < 1e-9);
}

/// Lines as (a point, direction).
fn lines(r: &SurfaceSurface) -> Vec<(DVec3, DVec3)> {
    r.curves
        .iter()
        .map(|c| match &c.curve {
            Curve3::Line(l) => (l.origin(), l.direction()),
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

/// Whether some line passes through `p` along `d`.
fn has_line(r: &SurfaceSurface, p: [f64; 3], d: [f64; 3]) {
    let (p, d) = (DVec3::from_array(p), DVec3::from_array(d).normalize());
    assert!(
        lines(r)
            .iter()
            .any(|&(o, e)| e.cross(d).length() < 1e-9 && (p - o).cross(e).length() < 1e-9),
        "no line through {p:?} along {d:?}: {:?}",
        lines(r)
    );
}

fn nothing(r: &SurfaceSurface) {
    assert!(
        r.curves.is_empty() && r.points.is_empty() && r.coincidence.is_none(),
        "{}",
        summary(r)
    );
}

fn one_point(r: &SurfaceSurface, p: [f64; 3]) {
    assert!(
        r.curves.is_empty() && r.coincidence.is_none(),
        "{}",
        summary(r)
    );
    assert_eq!(r.points.len(), 1, "{}", summary(r));
    near(r.points[0].point, p);
}

fn coincide(r: &SurfaceSurface, same: bool) {
    assert!(r.curves.is_empty() && r.points.is_empty());
    assert_eq!(
        r.coincidence,
        Some(Coincidence {
            same_orientation: same
        })
    );
}

#[test]
fn plane_plane() {
    // z = 1 and x = 2 meet in the line through (2, 0, 1) along y.
    let r = run_in(
        &plane([0.0, 0.0, 1.0], Z),
        wide(),
        &plane([2.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        wide(),
    );
    assert_eq!(r.curves.len(), 1);
    has_line(&r, [2.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    nothing(&run(&plane(O, Z), &plane([0.0, 0.0, 1.0], Z)));
    coincide(&run(&plane(O, Z), &plane([3.0, 4.0, 0.0], Z)), true);
    coincide(&run(&plane(O, Z), &plane(O, [0.0, 0.0, -1.0])), false);
}

#[test]
fn unbounded_planes_give_an_unbounded_line() {
    let r = surface_surface(
        &plane(O, Z),
        plane(O, Z).domain(),
        &plane(O, [1.0, 0.0, 0.0]),
        plane(O, Z).domain(),
        &Tol::default(),
        &SolveOptions::default(),
    )
    .unwrap();
    assert_eq!(r.curves.len(), 1);
    assert_eq!(r.curves[0].range.length(), f64::INFINITY);
}

#[test]
fn plane_cylinder() {
    let c = cylinder(O, Z, 2.0);
    let cut = |o: [f64; 3], n: [f64; 3]| run_in(&c, tall(), &plane(o, n), wide());
    // Perpendicular to the axis: the circle itself.
    one_circle(&cut([0.0, 0.0, 3.0], Z), [0.0, 0.0, 3.0], 2.0, Z);
    // At 45 degrees: semi-axes r = 2 and r / cos 45 = 2 sqrt 2, major along
    // (1, 0, -1).
    let r = cut(O, [1.0, 0.0, 1.0]);
    let Curve3::Ellipse(e) = &r.curves[0].curve else {
        panic!("{}", summary(&r));
    };
    near(e.frame().origin, O);
    assert!((e.major() - 2.0 * SQRT_2).abs() < 1e-9 && (e.minor() - 2.0).abs() < 1e-9);
    assert!(
        e.frame()
            .x
            .cross(DVec3::new(1.0, 0.0, -1.0).normalize())
            .length()
            < 1e-9
    );
    // x = 1 cuts two rulings at y = +-sqrt(4 - 1).
    let r = cut([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    assert_eq!(r.curves.len(), 2);
    has_line(&r, [1.0, 3f64.sqrt(), 0.0], Z);
    has_line(&r, [1.0, -(3f64.sqrt()), 0.0], Z);
    // x = 2 touches along one ruling; x = 3 misses.
    let r = cut([2.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    assert_eq!(r.curves.len(), 1);
    assert!(r.curves[0].tangent);
    has_line(&r, [2.0, 0.0, 0.0], Z);
    nothing(&cut([3.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
}

#[test]
fn plane_sphere() {
    let s = sphere(O, 5.0);
    let cut = |z: f64| run_in(&s, s.domain(), &plane([0.0, 0.0, z], Z), wide());
    // Circle of radius sqrt(25 - 9).
    one_circle(&cut(3.0), [0.0, 0.0, 3.0], 4.0, Z);
    one_point(&cut(5.0), [0.0, 0.0, 5.0]);
    nothing(&cut(6.0));
}

#[test]
fn plane_cone_circle_and_ellipse() {
    let k = cone45();
    let cut = |o: [f64; 3], n: [f64; 3]| run_in(&k, cone_range(), &plane(o, n), wide());
    // z = 2: radius 2 tan 45.
    one_circle(&cut([0.0, 0.0, 2.0], Z), [0.0, 0.0, 2.0], 2.0, Z);
    // Tilted by b about y through (0, 0, 2). In the xz plane the cone is
    // x = +-z, so the ends of the major axis are at z1 = 2 cos b / (cos b +
    // sin b) on x = z and z2 = 2 cos b / (cos b - sin b) on x = -z.
    let b: f64 = 0.3;
    let r = cut([0.0, 0.0, 2.0], [b.sin(), 0.0, b.cos()]);
    let z1 = 2.0 * b.cos() / (b.cos() + b.sin());
    let z2 = 2.0 * b.cos() / (b.cos() - b.sin());
    let (p, q) = (DVec3::new(z1, 0.0, z1), DVec3::new(-z2, 0.0, z2));
    let Curve3::Ellipse(e) = &r.curves[0].curve else {
        panic!("{}", summary(&r));
    };
    near(e.frame().origin, ((p + q) * 0.5).to_array());
    assert!((e.major() - 0.5 * p.distance(q)).abs() < 1e-9);
    // Minor semi-axis: at the centre (cx, cz), y2 = cz2 - cx2.
    let c = (p + q) * 0.5;
    assert!((e.minor() - (c.z * c.z - c.x * c.x).sqrt()).abs() < 1e-9);
    // Below the apex the plane misses the single nappe.
    nothing(&cut([0.0, 0.0, -2.0], Z));
}

#[test]
fn plane_cone_parabola_and_hyperbola() {
    let k = cone45();
    let cut = |o: [f64; 3], n: [f64; 3]| run_in(&k, cone_range(), &plane(o, n), wide());
    // x + z = 2 is parallel to a ruling: y2 = z2 - (2 - z)2, so
    // z = 1 + y2 / 4 and x = 1 - y2 / 4, vertex (1, 0, 1).
    let r = cut([0.0, 0.0, 2.0], [1.0, 0.0, 1.0]);
    assert!(!r.curves.is_empty());
    every_point(&r, |p| {
        assert!((p.z - 1.0 - p.y * p.y / 4.0).abs() < 1e-9);
        assert!((p.x - 1.0 + p.y * p.y / 4.0).abs() < 1e-9);
    });
    assert!(matches!(&r.curves[0].curve, Curve3::Nurbs(n) if n.weights().is_none()));
    // x = 1: z2 - y2 = 1, one branch with vertex (1, 0, 1).
    let r = cut([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    assert!(!r.curves.is_empty());
    every_point(&r, |p| {
        assert!((p.x - 1.0).abs() < 1e-9 && p.z > 0.0);
        assert!((p.z * p.z - p.y * p.y - 1.0).abs() < 1e-8);
    });
    assert!(matches!(&r.curves[0].curve, Curve3::Nurbs(n) if n.weights().is_some()));
}

#[test]
fn plane_through_cone_apex() {
    let k = cone45();
    let cut = |n: [f64; 3]| run_in(&k, cone_range(), &plane(O, n), wide());
    // x = 0 holds the axis: rulings (0, +-1, 1).
    let r = cut([1.0, 0.0, 0.0]);
    assert_eq!(r.curves.len(), 2);
    has_line(&r, O, [0.0, 1.0, 1.0]);
    has_line(&r, O, [0.0, -1.0, 1.0]);
    // z = x touches along the ruling (1, 0, 1).
    let r = cut([1.0, 0.0, -1.0]);
    assert_eq!(r.curves.len(), 1);
    assert!(r.curves[0].tangent);
    has_line(&r, O, [1.0, 0.0, 1.0]);
    // z = 0 has only the apex.
    one_point(&cut(Z), O);
}

#[test]
fn plane_torus() {
    let t = torus(O, Z, 3.0, 1.0);
    let cut = |o: [f64; 3], n: [f64; 3]| run_in(&t, t.domain(), &plane(o, n), wide());
    // z = h gives radii 3 +- sqrt(1 - h2).
    for h in [0.0, 0.5] {
        let r = cut([0.0, 0.0, h], Z);
        let mut radii: Vec<f64> = circles(&r).iter().map(|c| c.1).collect();
        radii.sort_by(f64::total_cmp);
        radii.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let half = (1.0 - h * h).sqrt();
        assert_eq!(radii.len(), 2);
        assert!((radii[0] - 3.0 + half).abs() < 1e-9 && (radii[1] - 3.0 - half).abs() < 1e-9);
    }
    // z = 1 rests on the top circle; z = 1.5 misses.
    let r = cut([0.0, 0.0, 1.0], Z);
    one_circle(&r, [0.0, 0.0, 1.0], 3.0, Z);
    assert!(r.curves.iter().all(|c| c.tangent));
    nothing(&cut([0.0, 0.0, 1.5], Z));
    // The plane y = 0 holds the axis: tube circles at (+-3, 0, 0).
    let r = cut(O, [0.0, 1.0, 0.0]);
    let c = circles(&r);
    assert!(c.iter().all(|c| (c.1 - 1.0).abs() < 1e-9));
    assert!(
        c.iter()
            .all(|c| (c.0.x.abs() - 3.0).abs() < 1e-9 && c.0.y.abs() < 1e-9)
    );
    assert_eq!(components(&r), 2);
}

#[test]
fn sphere_sphere() {
    let a = sphere(O, 5.0);
    // Equal spheres 6 apart: circle of radius 4 half way.
    one_circle(
        &run(&a, &sphere([6.0, 0.0, 0.0], 5.0)),
        [3.0, 0.0, 0.0],
        4.0,
        [1.0, 0.0, 0.0],
    );
    nothing(&run(&a, &sphere(O, 2.0)));
    coincide(&run(&a, &sphere(O, 5.0)), true);
    // Touching outside at (2, 0, 0) and inside at (5, 0, 0).
    one_point(
        &run(&sphere(O, 2.0), &sphere([5.0, 0.0, 0.0], 3.0)),
        [2.0, 0.0, 0.0],
    );
    one_point(&run(&a, &sphere([3.0, 0.0, 0.0], 2.0)), [5.0, 0.0, 0.0]);
    nothing(&run(&a, &sphere([20.0, 0.0, 0.0], 2.0)));
}

#[test]
fn coaxial_revolved() {
    let c = cylinder(O, Z, 1.0);
    // Sphere of radius 2 about the axis: z = +-sqrt(4 - 1).
    let r = run_in(&c, tall(), &sphere(O, 2.0), sphere(O, 2.0).domain());
    let z: Vec<f64> = circles(&r).iter().map(|c| c.0.z).collect();
    assert!(z.iter().any(|z| (z - 3f64.sqrt()).abs() < 1e-9));
    assert!(z.iter().any(|z| (z + 3f64.sqrt()).abs() < 1e-9));
    assert_eq!(components(&r), 2);
    // Radius 1: touching along the equator.
    let r = run_in(&c, tall(), &sphere(O, 1.0), sphere(O, 1.0).domain());
    one_circle(&r, O, 1.0, Z);
    assert!(r.curves[0].tangent);
    // Cylinder r = 1 and the 45 degree cone: z = 1.
    one_circle(
        &run_in(&c, tall(), &cone45(), cone_range()),
        [0.0, 0.0, 1.0],
        1.0,
        Z,
    );
    // Cones rho = z and rho = (z + 1) / 2 meet at z = 1.
    let narrow = cone([0.0, 0.0, -1.0], Z, 0.0, 0.5f64.atan());
    one_circle(
        &run_in(&cone45(), cone_range(), &narrow, cone_range()),
        [0.0, 0.0, 1.0],
        1.0,
        Z,
    );
    // Cones sharing their apex meet only there.
    let other = cone(O, Z, 0.0, 0.3);
    one_point(&run_in(&cone45(), cone_range(), &other, cone_range()), O);
    // Torus: a cylinder of radius 4 touches the outer equator, one of radius 3
    // cuts it at z = +-1.
    let t = torus(O, Z, 3.0, 1.0);
    let r = run_in(&cylinder(O, Z, 4.0), tall(), &t, t.domain());
    one_circle(&r, O, 4.0, Z);
    assert!(r.curves[0].tangent);
    let r = run_in(&cylinder(O, Z, 3.0), tall(), &t, t.domain());
    assert_eq!(components(&r), 2);
    assert!(
        circles(&r)
            .iter()
            .all(|c| (c.1 - 3.0).abs() < 1e-9 && (c.0.z.abs() - 1.0).abs() < 1e-9)
    );
    // A sphere of radius 4 about the torus centre touches it outside.
    let r = run(&sphere(O, 4.0), &t);
    one_circle(&r, O, 4.0, Z);
    // Coaxial tori of the same size offset by a tube diameter touch.
    let r = run(&t, &torus([0.0, 0.0, 2.0], Z, 3.0, 1.0));
    one_circle(&r, [0.0, 0.0, 1.0], 3.0, Z);
}

#[test]
fn parallel_cylinders() {
    let meet = |r: f64, d: f64, s: f64| {
        run_in(
            &cylinder(O, Z, r),
            tall(),
            &cylinder([d, 0.0, 0.0], Z, s),
            tall(),
        )
    };
    // Radius 5, axes 6 apart: rulings at x = 3, y = +-4.
    let r = meet(5.0, 6.0, 5.0);
    assert_eq!(components(&r), 2);
    has_line(&r, [3.0, 4.0, 0.0], Z);
    has_line(&r, [3.0, -4.0, 0.0], Z);
    for (r1, d, r2, x) in [(1.0, 3.0, 2.0, 1.0), (3.0, 1.0, 2.0, 3.0)] {
        let r = meet(r1, d, r2);
        assert_eq!(r.curves.len(), 1, "{}", summary(&r));
        assert!(r.curves[0].tangent);
        has_line(&r, [x, 0.0, 0.0], Z);
    }
    nothing(&meet(3.0, 0.5, 2.0));
    nothing(&meet(1.0, 9.0, 2.0));
    coincide(&meet(2.0, 0.0, 2.0), true);
    nothing(&meet(1.0, 0.0, 2.0));
}

fn patch(flip: bool) -> Surface {
    let y = if flip { [2.0, 0.0] } else { [0.0, 2.0] };
    let k = vec![0.0, 0.0, 1.0, 1.0];
    let points =
        [(0.0, y[0]), (0.0, y[1]), (2.0, y[0]), (2.0, y[1])].map(|(x, y)| DVec3::new(x, y, 0.0));
    Surface::Nurbs(NurbsSurface::new((1, 1), k.clone(), k, points.to_vec(), None).unwrap())
}

#[test]
fn coincident_pairs() {
    // The same cone with another reference radius.
    let higher = cone([0.0, 0.0, 1.0], Z, 1.0, FRAC_PI_4);
    coincide(&run(&cone45(), &higher), true);
    let t = torus(O, Z, 3.0, 1.0);
    coincide(&run(&t, &torus(O, [0.0, 0.0, -1.0], 3.0, 1.0)), true);
    coincide(
        &run(
            &cylinder(O, Z, 2.0),
            &cylinder([0.0, 0.0, 7.0], [0.0, 0.0, -1.0], 2.0),
        ),
        true,
    );
    coincide(&run(&patch(false), &patch(false)), true);
    coincide(&run(&patch(false), &patch(true)), false);
    coincide(&run(&patch(false), &plane(O, Z)), true);
    coincide(&run(&plane(O, [0.0, 0.0, -1.0]), &patch(false)), false);
    coincide(&general(&sphere(O, 2.0), &sphere(O, 2.0)), true);
}

#[test]
fn partial_rectangles_clip() {
    // Only the quarter of the circle with x, y >= 0.
    let quarter = (iv(0.0, std::f64::consts::FRAC_PI_2), iv(-5.0, 5.0));
    let r = run_in(&cylinder(O, Z, 2.0), quarter, &plane(O, Z), wide());
    assert_eq!(r.curves.len(), 1);
    let c = &r.curves[0];
    assert!((c.range.length() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert!(!c.closed);
    // A square that the circle leaves through all four sides: four arcs.
    let square = (iv(-1.8, 1.8), iv(-1.8, 1.8));
    let r = run_in(&cylinder(O, Z, 2.0), tall(), &plane(O, Z), square);
    assert_eq!(r.curves.len(), 4, "{}", summary(&r));
}
