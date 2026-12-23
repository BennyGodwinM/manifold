//! Independent review cases: answers derived by hand, separately from the
//! implementation's own tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{iv, tol};
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval};
use std::f64::consts::{FRAC_PI_2, TAU};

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

fn line2(a: (f64, f64), b: (f64, f64)) -> (Curve2, Interval) {
    let (a, b) = (p2(a.0, a.1), p2(b.0, b.1));
    (
        Curve2::Line(Line2::through(a, b).unwrap()),
        iv(0.0, a.distance(b)),
    )
}

/// Runs the default and the forced-subdivision method and checks both against
/// the expected points (any order).
fn check2(a: &(Curve2, Interval), b: &(Curve2, Interval), want: &[(f64, f64)], kind: HitKind) {
    let o = SolveOptions::default();
    let results = [
        curve_curve_2d(&a.0, a.1, &b.0, b.1, &tol(), &o).unwrap(),
        curve_curve_2d_general(&a.0, a.1, &b.0, b.1, &tol(), &o).unwrap(),
    ];
    for r in results {
        assert!(r.overlaps.is_empty(), "{r:?}");
        assert_eq!(r.points.len(), want.len(), "{r:?}");
        for &(x, y) in want {
            let hit = r
                .points
                .iter()
                .find(|h| h.point.distance(p2(x, y)) < 2e-5)
                .unwrap_or_else(|| panic!("no hit near ({x}, {y}) in {r:?}"));
            assert_eq!(hit.kind, kind, "{hit:?}");
            // Parameters must reproduce the point on both curves.
            assert!(a.0.eval(hit.t_a).distance(hit.point) < 2e-5);
            assert!(b.0.eval(hit.t_b).distance(hit.point) < 2e-5);
        }
    }
}

#[test]
fn two_circles_of_radius_five_six_apart() {
    // x = 3 by symmetry, y^2 = 25 - 9.
    let c = |x: f64| {
        (
            Curve2::Circle(Circle2::new(p2(x, 0.0), DVec2::X, 5.0, false).unwrap()),
            iv(0.0, TAU),
        )
    };
    check2(
        &c(0.0),
        &c(6.0),
        &[(3.0, 4.0), (3.0, -4.0)],
        HitKind::Transversal,
    );
}

#[test]
fn ellipse_and_circle() {
    // x^2/16 + y^2/4 = 1 and x^2 + y^2 = 9: x^2 = 20/3, y^2 = 7/3.
    let e = (
        Curve2::Ellipse(Ellipse2::new(DVec2::ZERO, DVec2::X, 4.0, 2.0, false).unwrap()),
        iv(0.0, TAU),
    );
    let c = (
        Curve2::Circle(Circle2::new(DVec2::ZERO, DVec2::X, 3.0, false).unwrap()),
        iv(0.0, TAU),
    );
    let (x, y) = ((20.0f64 / 3.0).sqrt(), (7.0f64 / 3.0).sqrt());
    check2(
        &e,
        &c,
        &[(x, y), (-x, y), (x, -y), (-x, -y)],
        HitKind::Transversal,
    );
}

#[test]
fn ellipse_and_itself_turned_a_quarter() {
    // x^2/16 + y^2/4 = 1 and x^2/4 + y^2/16 = 1 meet on |x| = |y|: x^2 = 16/5.
    let e = |dir: DVec2| {
        (
            Curve2::Ellipse(Ellipse2::new(DVec2::ZERO, dir, 4.0, 2.0, false).unwrap()),
            iv(0.0, TAU),
        )
    };
    let s = (16.0f64 / 5.0).sqrt();
    check2(
        &e(DVec2::X),
        &e(DVec2::Y),
        &[(s, s), (-s, s), (s, -s), (-s, -s)],
        HitKind::Transversal,
    );
}

#[test]
fn line_tangent_to_ellipse_at_the_minor_axis() {
    let e = (
        Curve2::Ellipse(Ellipse2::new(DVec2::ZERO, DVec2::X, 4.0, 2.0, false).unwrap()),
        iv(0.0, TAU),
    );
    check2(
        &line2((-6.0, 2.0), (6.0, 2.0)),
        &e,
        &[(0.0, 2.0)],
        HitKind::Tangent,
    );
}

#[test]
fn cubic_polynomial_against_lines() {
    // y = x^3 - x on [-2, 2] as a Bezier curve (control ordinates from the
    // blossom u1 u2 u3 - (u1 + u2 + u3) / 3).
    let cubic = (
        bezier2(&[
            (-2.0, -6.0),
            (-2.0 / 3.0, 8.0 + 2.0 / 3.0),
            (2.0 / 3.0, -8.0 - 2.0 / 3.0),
            (2.0, 6.0),
        ]),
        iv(0.0, 1.0),
    );
    // Sanity of the construction itself.
    for t in [0.0, 0.25, 0.6, 1.0] {
        let p = cubic.0.eval(t);
        assert!((p.y - (p.x.powi(3) - p.x)).abs() < 1e-12);
    }
    check2(
        &cubic,
        &line2((-3.0, 0.0), (3.0, 0.0)),
        &[(-1.0, 0.0), (0.0, 0.0), (1.0, 0.0)],
        HitKind::Transversal,
    );
    // y = 0.1 x: x = 0 or x^2 = 1.1.
    let r = 1.1f64.sqrt();
    check2(
        &cubic,
        &line2((-3.0, -0.3), (3.0, 0.3)),
        &[(-r, -0.1 * r), (0.0, 0.0), (r, 0.1 * r)],
        HitKind::Transversal,
    );
}

#[test]
fn parabola_tangent_to_its_vertex_line() {
    // y = x^2 on [-1, 1] as a quadratic Bezier curve.
    let parabola = (
        bezier2(&[(-1.0, 1.0), (0.0, -1.0), (1.0, 1.0)]),
        iv(0.0, 1.0),
    );
    check2(
        &parabola,
        &line2((-2.0, 0.0), (2.0, 0.0)),
        &[(0.0, 0.0)],
        HitKind::Tangent,
    );
    // One hundredth above the vertex: two crossings at x = +-0.1.
    check2(
        &parabola,
        &line2((-2.0, 0.01), (2.0, 0.01)),
        &[(-0.1, 0.01), (0.1, 0.01)],
        HitKind::Transversal,
    );
    // One hundredth below: nothing.
    check2(
        &parabola,
        &line2((-2.0, -0.01), (2.0, -0.01)),
        &[],
        HitKind::Transversal,
    );
}

#[test]
fn line_through_sphere_and_cylinder() {
    let z = Frame::from_origin_zx(DVec3::ZERO, DVec3::Z, DVec3::X, &tol()).unwrap();
    let o = SolveOptions::default();
    // Sphere of radius 5, line y = 3, z = 0: x = +-4.
    let sphere = Surface::Sphere(Sphere::new(z, 5.0).unwrap());
    let line = Curve3::Line(Line3::new(DVec3::new(-10.0, 3.0, 0.0), DVec3::X).unwrap());
    let uv = (iv(0.0, TAU), iv(-FRAC_PI_2, FRAC_PI_2));
    for r in [
        curve_surface(&line, iv(0.0, 20.0), &sphere, uv, &tol(), &o).unwrap(),
        curve_surface_general(&line, iv(0.0, 20.0), &sphere, uv, &tol(), &o).unwrap(),
    ] {
        assert_eq!(r.points.len(), 2, "{r:?}");
        assert!((r.points[0].t - 6.0).abs() < 2e-5 && (r.points[1].t - 14.0).abs() < 2e-5);
        for h in &r.points {
            assert!(sphere.eval(h.u, h.v).distance(h.point) < 2e-5);
        }
    }
    // Cylinder of radius 2 about z, line y = 1, z = 3: x = +-sqrt(3).
    let cylinder = Surface::Cylinder(Cylinder::new(z, 2.0).unwrap());
    let line = Curve3::Line(Line3::new(DVec3::new(-5.0, 1.0, 3.0), DVec3::X).unwrap());
    let uv = (iv(0.0, TAU), iv(-10.0, 10.0));
    let s = 3.0f64.sqrt();
    for r in [
        curve_surface(&line, iv(0.0, 10.0), &cylinder, uv, &tol(), &o).unwrap(),
        curve_surface_general(&line, iv(0.0, 10.0), &cylinder, uv, &tol(), &o).unwrap(),
    ] {
        assert_eq!(r.points.len(), 2, "{r:?}");
        assert!((r.points[0].t - (5.0 - s)).abs() < 2e-5, "{r:?}");
        assert!((r.points[1].t - (5.0 + s)).abs() < 2e-5, "{r:?}");
        for h in &r.points {
            assert!((h.v - 3.0).abs() < 2e-5);
            assert!(cylinder.eval(h.u, h.v).distance(h.point) < 2e-5);
        }
    }
    // The same line shortened to stop inside the cylinder: one hit only.
    let r = curve_surface(&line, iv(0.0, 5.0), &cylinder, uv, &tol(), &o).unwrap();
    assert_eq!(r.points.len(), 1, "{r:?}");
}
