//! Closed-form intersection cases checked by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{iv, tol};
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use HitKind::{Tangent, Transversal};

fn p2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}
fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}
fn seg(a: (f64, f64), b: (f64, f64)) -> (Curve2, Interval) {
    let (a, b) = (p2(a.0, a.1), p2(b.0, b.1));
    (
        Curve2::Line(Line2::through(a, b).unwrap()),
        iv(0.0, a.distance(b)),
    )
}
fn circle(c: (f64, f64), r: f64) -> (Curve2, Interval) {
    let c = Circle2::new(p2(c.0, c.1), DVec2::X, r, false).unwrap();
    (Curve2::Circle(c), iv(0.0, TAU))
}
fn ellipse(c: (f64, f64), a: f64, b: f64) -> (Curve2, Interval) {
    let e = Ellipse2::new(p2(c.0, c.1), DVec2::X, a, b, false).unwrap();
    (Curve2::Ellipse(e), iv(0.0, TAU))
}

/// Closed form and subdivision must both give the same answer.
fn both(a: &(Curve2, Interval), b: &(Curve2, Interval)) -> [CurveCurve<DVec2>; 2] {
    let o = SolveOptions::default();
    [
        curve_curve_2d(&a.0, a.1, &b.0, b.1, &tol(), &o).unwrap(),
        curve_curve_2d_general(&a.0, a.1, &b.0, b.1, &tol(), &o).unwrap(),
    ]
}

fn expect(a: (Curve2, Interval), b: (Curve2, Interval), want: &[(f64, f64, HitKind)]) {
    for r in both(&a, &b) {
        assert_eq!(r.points.len(), want.len(), "{r:?}");
        assert!(r.overlaps.is_empty(), "{r:?}");
        let mut want = want.to_vec();
        want.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut got = r.points.clone();
        got.sort_by(|x, y| x.point.x.total_cmp(&y.point.x));
        want.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
        got.sort_by(|x, y| {
            let key = |v: f64| (v * 1e3).round();
            key(x.point.x)
                .total_cmp(&key(y.point.x))
                .then(x.point.y.total_cmp(&y.point.y))
        });
        for (h, (x, y, kind)) in got.iter().zip(want) {
            assert!(h.point.distance(p2(x, y)) < 2e-5, "{h:?} want {x} {y}");
            assert_eq!(h.kind, kind, "{h:?}");
        }
    }
}

#[test]
fn line_line() {
    expect(
        seg((0.0, 0.0), (4.0, 4.0)),
        seg((0.0, 4.0), (4.0, 0.0)),
        &[(2.0, 2.0, Transversal)],
    );
    // Parallel and apart.
    expect(
        seg((0.0, 0.0), (4.0, 0.0)),
        seg((0.0, 1.0), (4.0, 1.0)),
        &[],
    );
    // Crossing exactly at a range end: reported once.
    expect(
        seg((0.0, 0.0), (4.0, 0.0)),
        seg((4.0, -1.0), (4.0, 1.0)),
        &[(4.0, 0.0, Transversal)],
    );
    // Collinear, end to end.
    expect(
        seg((0.0, 0.0), (1.0, 0.0)),
        seg((1.0, 0.0), (2.0, 0.0)),
        &[(1.0, 0.0, Tangent)],
    );
}

#[test]
fn line_overlaps() {
    let a = seg((0.0, 0.0), (10.0, 0.0));
    for (b, ib, same) in [
        (seg((0.0, 0.0), (10.0, 0.0)), iv(0.0, 10.0), true),
        (seg((4.0, 0.0), (14.0, 0.0)), iv(0.0, 6.0), true),
        (seg((14.0, 0.0), (4.0, 0.0)), iv(4.0, 10.0), false),
    ] {
        for r in both(&a, &b) {
            assert!(r.points.is_empty(), "{r:?}");
            assert_eq!(r.overlaps.len(), 1, "{r:?}");
            let o = r.overlaps[0];
            assert!((o.b.lo - ib.lo).abs() < 1e-9 && (o.b.hi - ib.hi).abs() < 1e-9);
            assert_eq!(o.same_direction, same);
            assert!((o.a.hi - 10.0).abs() < 1e-9);
        }
    }
}

#[test]
fn line_conics() {
    // x from -10 to 10 at y = 3 meets x² + y² = 25 at x = ±4.
    expect(
        seg((-10.0, 3.0), (10.0, 3.0)),
        circle((0.0, 0.0), 5.0),
        &[(-4.0, 3.0, Transversal), (4.0, 3.0, Transversal)],
    );
    expect(
        seg((-10.0, 5.0), (10.0, 5.0)),
        circle((0.0, 0.0), 5.0),
        &[(0.0, 5.0, Tangent)],
    );
    expect(seg((-10.0, 5.1), (10.0, 5.1)), circle((0.0, 0.0), 5.0), &[]);
    // x²/25 + y²/9 = 1 at y = 1.8: x = ±5·0.8.
    expect(
        seg((-10.0, 1.8), (10.0, 1.8)),
        ellipse((0.0, 0.0), 5.0, 3.0),
        &[(-4.0, 1.8, Transversal), (4.0, 1.8, Transversal)],
    );
    expect(
        seg((-10.0, 3.0), (10.0, 3.0)),
        ellipse((0.0, 0.0), 5.0, 3.0),
        &[(0.0, 3.0, Tangent)],
    );
}

#[test]
fn circle_circle() {
    // Radii 5, centres 8 apart: x = 4, y = ±3.
    expect(
        circle((0.0, 0.0), 5.0),
        circle((8.0, 0.0), 5.0),
        &[(4.0, -3.0, Transversal), (4.0, 3.0, Transversal)],
    );
    // External and internal tangency; the first touches at the seam of `a`.
    expect(
        circle((0.0, 0.0), 2.0),
        circle((5.0, 0.0), 3.0),
        &[(2.0, 0.0, Tangent)],
    );
    expect(
        circle((0.0, 0.0), 5.0),
        circle((0.0, 3.0), 2.0),
        &[(0.0, 5.0, Tangent)],
    );
    expect(circle((0.0, 0.0), 5.0), circle((0.0, 0.0), 4.0), &[]);
}

#[test]
fn coincident_conics_overlap() {
    for c in [circle((1.0, 2.0), 3.0), ellipse((1.0, 2.0), 5.0, 2.0)] {
        for r in both(&c, &c.clone()) {
            assert!(r.points.is_empty(), "{r:?}");
            assert_eq!(r.overlaps.len(), 1, "{r:?}");
            let o = r.overlaps[0];
            assert!(o.same_direction);
            assert!((o.a.length() - TAU).abs() < 1e-9 && (o.b.length() - TAU).abs() < 1e-9);
        }
    }
    // Two half circles sharing a quarter.
    let c = circle((0.0, 0.0), 5.0).0;
    for r in both(&(c.clone(), iv(0.0, PI)), &(c, iv(FRAC_PI_2, 1.5 * PI))) {
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        assert!(r.points.is_empty(), "{r:?}");
        let o = r.overlaps[0];
        assert!((o.a.lo - FRAC_PI_2).abs() < 1e-9 && (o.a.hi - PI).abs() < 1e-9);
    }
}

#[test]
fn conic_conic() {
    // x² + y²/4... circle r = 2 against ellipse 4 x 1: x² = 16(1 - y²),
    // 16 - 16y² + y² = 4, so y² = 0.8 and x² = 3.2.
    let (x, y) = (3.2_f64.sqrt(), 0.8_f64.sqrt());
    let four = [
        (-x, -y, Transversal),
        (-x, y, Transversal),
        (x, -y, Transversal),
        (x, y, Transversal),
    ];
    expect(
        circle((0.0, 0.0), 2.0),
        ellipse((0.0, 0.0), 4.0, 1.0),
        &four,
    );
    // Ellipses 4x1 and 1x4 cross where x² = y² = 16/17.
    let v = (16.0_f64 / 17.0).sqrt();
    let turned = Ellipse2::new(DVec2::ZERO, DVec2::Y, 4.0, 1.0, false).unwrap();
    expect(
        ellipse((0.0, 0.0), 4.0, 1.0),
        (Curve2::Ellipse(turned), iv(0.0, TAU)),
        &[
            (-v, -v, Transversal),
            (-v, v, Transversal),
            (v, -v, Transversal),
            (v, v, Transversal),
        ],
    );
    // Circle touching an ellipse from outside at the end of its major axis.
    expect(
        circle((7.0, 0.0), 3.0),
        ellipse((0.0, 0.0), 4.0, 1.0),
        &[(4.0, 0.0, Tangent)],
    );
}

#[test]
fn space_curves() {
    let o = SolveOptions::default();
    let line = |p: DVec3, d: DVec3| Curve3::Line(Line3::new(p, d).unwrap());
    let a = line(DVec3::ZERO, DVec3::X);
    let b = line(p3(3.0, -5.0, 0.0), DVec3::Y);
    let r = curve_curve_3d(&a, iv(0.0, 10.0), &b, iv(0.0, 10.0), &tol(), &o).unwrap();
    assert_eq!(r.points.len(), 1);
    assert!((r.points[0].t_a - 3.0).abs() < 1e-12 && (r.points[0].t_b - 5.0).abs() < 1e-12);
    // Skew lines.
    let c = line(p3(3.0, -5.0, 1.0), DVec3::Y);
    let r = curve_curve_3d(&a, iv(0.0, 10.0), &c, iv(0.0, 10.0), &tol(), &o).unwrap();
    assert!(r.points.is_empty());
    // A line piercing a circle's plane on the circle (not coplanar).
    let frame = Frame::from_origin_zx(DVec3::ZERO, DVec3::Z, DVec3::X, &tol()).unwrap();
    let circle = Curve3::Circle(Circle3::new(frame, 2.0).unwrap());
    let l = line(p3(0.0, 2.0, -3.0), DVec3::Z);
    let r = curve_curve_3d(&circle, iv(0.0, TAU), &l, iv(0.0, 10.0), &tol(), &o).unwrap();
    assert_eq!(r.points.len(), 1, "{r:?}");
    assert!((r.points[0].t_a - FRAC_PI_2).abs() < 1e-9 && (r.points[0].t_b - 3.0).abs() < 1e-9);
    // Circles of radius 5 in perpendicular planes sharing two points.
    let xz = Frame::from_origin_zx(DVec3::ZERO, DVec3::Y, DVec3::X, &tol()).unwrap();
    let c1 = Curve3::Circle(Circle3::new(frame, 5.0).unwrap());
    let c2 = Curve3::Circle(Circle3::new(xz, 5.0).unwrap());
    let r = curve_curve_3d(&c1, iv(0.0, TAU), &c2, iv(0.0, TAU), &tol(), &o).unwrap();
    assert_eq!(r.points.len(), 2, "{r:?}");
    assert!(
        r.points
            .iter()
            .all(|h| (h.point.x.abs() - 5.0).abs() < 1e-6)
    );
}

fn zframe(o: DVec3) -> Frame {
    Frame::from_origin_zx(o, DVec3::Z, DVec3::X, &tol()).unwrap()
}

const WIDE: Interval = Interval {
    lo: -100.0,
    hi: 100.0,
};

fn surface_both(curve: &Curve3, range: Interval, s: &Surface) -> [CurveSurface; 2] {
    let (du, dv) = s.domain();
    let clip = |i: Interval| {
        if i.lo.is_finite() && i.hi.is_finite() {
            i
        } else {
            i.intersect(&WIDE)
        }
    };
    let uv = (clip(du), clip(dv));
    let o = SolveOptions::default();
    [
        curve_surface(curve, range, s, uv, &tol(), &o).unwrap(),
        curve_surface_general(curve, range, s, uv, &tol(), &o).unwrap(),
    ]
}

/// A line through `p` along `d` over `t` in [-20, 20].
fn line_hits(s: &Surface, p: DVec3, d: DVec3, want: &[(DVec3, HitKind)]) {
    let line = Curve3::Line(Line3::new(p, d).unwrap());
    for r in surface_both(&line, iv(-20.0, 20.0), s) {
        assert_eq!(r.points.len(), want.len(), "{r:?}");
        assert!(r.overlaps.is_empty(), "{r:?}");
        for (h, (q, kind)) in r.points.iter().zip(want) {
            assert!(h.point.distance(*q) < 2e-5, "{h:?} want {q}");
            assert_eq!(h.kind, *kind, "{h:?}");
            assert!(s.eval(h.u, h.v).distance(h.point) < 2e-5, "{h:?}");
        }
    }
}

fn line_lies(s: &Surface, p: DVec3, d: DVec3, want: Interval) {
    let line = Curve3::Line(Line3::new(p, d).unwrap());
    for r in surface_both(&line, iv(-20.0, 20.0), s) {
        assert!(r.points.is_empty(), "{r:?}");
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        let o = r.overlaps[0];
        assert!(
            (o.lo - want.lo).abs() < 1e-4 && (o.hi - want.hi).abs() < 1e-4,
            "{o:?}"
        );
    }
}

#[test]
fn line_plane() {
    let s = Surface::Plane(Plane::new(zframe(DVec3::ZERO)));
    line_hits(
        &s,
        p3(1.0, 2.0, 5.0),
        -DVec3::Z,
        &[(p3(1.0, 2.0, 0.0), Transversal)],
    );
    line_hits(&s, p3(0.0, 0.0, 1.0), DVec3::X, &[]);
    line_lies(&s, p3(1.0, 1.0, 0.0), DVec3::X, iv(-20.0, 20.0));
}

#[test]
fn line_cylinder_and_sphere() {
    let c = Surface::Cylinder(Cylinder::new(zframe(DVec3::ZERO), 5.0).unwrap());
    line_hits(
        &c,
        p3(0.0, 3.0, 1.0),
        DVec3::X,
        &[
            (p3(-4.0, 3.0, 1.0), Transversal),
            (p3(4.0, 3.0, 1.0), Transversal),
        ],
    );
    line_hits(
        &c,
        p3(0.0, 5.0, 1.0),
        DVec3::X,
        &[(p3(0.0, 5.0, 1.0), Tangent)],
    );
    line_hits(&c, p3(0.0, 0.0, 1.0), DVec3::Z, &[]);
    line_lies(&c, p3(5.0, 0.0, 0.0), DVec3::Z, iv(-20.0, 20.0));
    let s = Surface::Sphere(Sphere::new(zframe(DVec3::ZERO), 5.0).unwrap());
    line_hits(
        &s,
        p3(0.0, 3.0, 0.0),
        DVec3::X,
        &[
            (p3(-4.0, 3.0, 0.0), Transversal),
            (p3(4.0, 3.0, 0.0), Transversal),
        ],
    );
    line_hits(
        &s,
        p3(0.0, 5.0, 0.0),
        DVec3::X,
        &[(p3(0.0, 5.0, 0.0), Tangent)],
    );
    // Through both poles.
    line_hits(
        &s,
        DVec3::ZERO,
        DVec3::Z,
        &[
            (p3(0.0, 0.0, -5.0), Transversal),
            (p3(0.0, 0.0, 5.0), Transversal),
        ],
    );
}

#[test]
fn line_cone() {
    // Radius 2 at z = 0 and 45 degrees: apex at z = -2.
    let s = Surface::Cone(Cone::new(zframe(DVec3::ZERO), 2.0, FRAC_PI_4).unwrap());
    line_hits(
        &s,
        p3(0.0, 0.0, 1.0),
        DVec3::X,
        &[
            (p3(-3.0, 0.0, 1.0), Transversal),
            (p3(3.0, 0.0, 1.0), Transversal),
        ],
    );
    // Through the apex, leaving the nappe: a single contact.
    let apex = p3(0.0, 0.0, -2.0);
    let line = Curve3::Line(Line3::new(apex, DVec3::X).unwrap());
    for r in surface_both(&line, iv(-20.0, 20.0), &s) {
        assert_eq!(r.points.len(), 1, "{r:?}");
        assert!(r.points[0].point.distance(apex) < 2e-5);
    }
    // A ruling lies on the cone from the apex upwards only.
    let d = p3(1.0, 0.0, 1.0).normalize();
    line_lies(&s, apex, d, iv(0.0, 20.0));
}

#[test]
fn line_torus() {
    let s = Surface::Torus(Torus::new(zframe(DVec3::ZERO), 5.0, 1.0).unwrap());
    let at = |x: f64, k: HitKind| (p3(x, 0.0, 0.0), k);
    line_hits(
        &s,
        DVec3::ZERO,
        DVec3::X,
        &[
            at(-6.0, Transversal),
            at(-4.0, Transversal),
            at(4.0, Transversal),
            at(6.0, Transversal),
        ],
    );
    // Touching the outer equator, then the top of the tube twice.
    line_hits(
        &s,
        p3(0.0, 6.0, 0.0),
        DVec3::X,
        &[(p3(0.0, 6.0, 0.0), Tangent)],
    );
    line_hits(
        &s,
        p3(0.0, 0.0, 1.0),
        DVec3::X,
        &[(p3(-5.0, 0.0, 1.0), Tangent), (p3(5.0, 0.0, 1.0), Tangent)],
    );
    line_hits(&s, DVec3::ZERO, DVec3::Z, &[]);
}

#[test]
fn conics_on_surfaces() {
    let plane = Surface::Plane(Plane::new(zframe(DVec3::ZERO)));
    let flat = Curve3::Circle(Circle3::new(zframe(p3(1.0, 0.0, 0.0)), 2.0).unwrap());
    for r in surface_both(&flat, iv(0.0, TAU), &plane) {
        assert!(r.points.is_empty(), "{r:?}");
        assert_eq!(r.overlaps.len(), 1);
        assert!((r.overlaps[0].length() - TAU).abs() < 1e-9);
    }
    // Upright circle resting on the plane: it touches at (0, 0, 0), t = 3π/2.
    let upright = Frame::from_origin_zx(p3(0.0, 0.0, 2.0), DVec3::Y, DVec3::X, &tol()).unwrap();
    let c = Curve3::Circle(Circle3::new(upright, 2.0).unwrap());
    for r in surface_both(&c, iv(0.0, TAU), &plane) {
        assert_eq!(r.points.len(), 1, "{r:?}");
        assert_eq!(r.points[0].kind, Tangent);
        assert!(r.points[0].point.length() < 2e-5);
    }
    // Ellipse 4x2 about the origin meets the sphere of radius 3 where
    // 16cos²t + 4sin²t = 9, so cos²t = 5/12.
    let e = Curve3::Ellipse(Ellipse3::new(zframe(DVec3::ZERO), 4.0, 2.0).unwrap());
    let s = Surface::Sphere(Sphere::new(zframe(DVec3::ZERO), 3.0).unwrap());
    let t = (5.0_f64 / 12.0).sqrt().acos();
    for r in surface_both(&e, iv(0.0, TAU), &s) {
        let want = [t, PI - t, PI + t, TAU - t];
        assert_eq!(r.points.len(), 4, "{r:?}");
        for (h, w) in r.points.iter().zip(want) {
            assert!((h.t - w).abs() < 1e-8 && h.kind == Transversal, "{h:?} {w}");
        }
    }
}

#[test]
fn bounds_and_seams_limit_hits() {
    let s = Surface::Cylinder(Cylinder::new(zframe(DVec3::ZERO), 5.0).unwrap());
    let o = SolveOptions::default();
    let line = Curve3::Line(Line3::new(DVec3::ZERO, DVec3::X).unwrap());
    // Only the half facing +x, through its seam at u = 0.
    let uv = (iv(-FRAC_PI_2, FRAC_PI_2), iv(-1.0, 1.0));
    let r = curve_surface(&line, iv(-20.0, 20.0), &s, uv, &tol(), &o).unwrap();
    assert_eq!(r.points.len(), 1, "{r:?}");
    assert!((r.points[0].t - 5.0).abs() < 1e-9 && r.points[0].u.abs() < 1e-9);
    // A ruling is only in the surface between the height bounds.
    let ruling = Curve3::Line(Line3::new(p3(5.0, 0.0, 0.0), DVec3::Z).unwrap());
    let r = curve_surface(&ruling, iv(-20.0, 20.0), &s, uv, &tol(), &o).unwrap();
    assert_eq!(r.overlaps.len(), 1, "{r:?}");
    assert!((r.overlaps[0].lo + 1.0).abs() < 1e-4 && (r.overlaps[0].hi - 1.0).abs() < 1e-4);
    assert!(r.points.is_empty(), "{r:?}");
}

#[test]
fn limits_report_undecided() {
    let (a, ra) = circle((0.0, 0.0), 5.0);
    let (b, rb) = ellipse((1.0, 1.0), 6.0, 2.0);
    let short = SolveOptions {
        max_cells: 3,
        ..SolveOptions::default()
    };
    let r = curve_curve_2d_general(&a, ra, &b, rb, &tol(), &short);
    assert!(matches!(r, Err(GeomError::Undecided(_))), "{r:?}");
}
