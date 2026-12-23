//! Independent review cases for surface-surface intersection: answers derived
//! by hand and checked with implicit equations, separately from the
//! implementation's own tests and helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_geom::*;
use mf_math::{DVec3, Frame, Interval, Tol};

fn iv(a: f64, b: f64) -> Interval {
    Interval::new(a, b)
}

fn frame(origin: DVec3, z: DVec3, x: DVec3) -> Frame {
    Frame::from_origin_zx(origin, z, x, &Tol::default()).unwrap()
}

type Domain = (Interval, Interval);

fn both(a: &Surface, da: Domain, b: &Surface, db: Domain) -> [SurfaceSurface; 2] {
    let (t, o) = (Tol::default(), SolveOptions::default());
    [
        surface_surface(a, da, b, db, &t, &o).unwrap(),
        surface_surface_general(a, da, b, db, &t, &o).unwrap(),
    ]
}

/// Points along every curve, with the matching points through both pcurves.
fn sampled(r: &SurfaceSurface, a: &Surface, b: &Surface) -> Vec<DVec3> {
    let mut out = Vec::new();
    for c in &r.curves {
        for i in 0..=40 {
            let s = f64::from(i) / 40.0;
            let p = c.curve.eval(c.range.lo + s * (c.range.hi - c.range.lo));
            let ua = c
                .pcurve_a
                .eval(c.range_a.lo + s * (c.range_a.hi - c.range_a.lo));
            let ub = c
                .pcurve_b
                .eval(c.range_b.lo + s * (c.range_b.hi - c.range_b.lo));
            // The pcurves need not share the 3-D parametrisation point for
            // point, but they must lie on the same curve: both map onto it.
            assert!(a.eval(ua.x, ua.y).distance(b.eval(ub.x, ub.y)) < 1e-2 || s > 0.0);
            let on_a = a.eval(ua.x, ua.y);
            let on_b = b.eval(ub.x, ub.y);
            out.extend([p, on_a, on_b]);
        }
    }
    out
}

fn total_length(r: &SurfaceSurface) -> f64 {
    let mut sum = 0.0;
    for c in &r.curves {
        let n = 2000;
        let mut last = c.curve.eval(c.range.lo);
        for i in 1..=n {
            let p = c
                .curve
                .eval(c.range.lo + (c.range.hi - c.range.lo) * f64::from(i) / f64::from(n));
            sum += p.distance(last);
            last = p;
        }
    }
    sum
}

#[test]
fn plane_cuts_sphere_in_a_circle_of_radius_four() {
    let z = frame(DVec3::ZERO, DVec3::Z, DVec3::X);
    let sphere = Surface::Sphere(Sphere::new(z, 5.0).unwrap());
    let plane = Surface::Plane(Plane::new(frame(
        DVec3::new(0.0, 0.0, 3.0),
        DVec3::Z,
        DVec3::X,
    )));
    let ds = (iv(0.0, TAU), iv(-FRAC_PI_2, FRAC_PI_2));
    let dp = (iv(-20.0, 20.0), iv(-20.0, 20.0));
    for r in both(&sphere, ds, &plane, dp) {
        assert!(r.points.is_empty() && r.coincidence.is_none());
        for p in sampled(&r, &sphere, &plane) {
            assert!((p.z - 3.0).abs() < 2e-5, "{p:?}");
            assert!((p.truncate().length() - 4.0).abs() < 2e-5, "{p:?}");
        }
        // Circumference 8 pi, whatever number of pieces the seam makes.
        assert!((total_length(&r) - 8.0 * std::f64::consts::PI).abs() < 1e-3);
    }
}

#[test]
fn two_spheres_of_radius_five_six_apart() {
    let s = |x: f64| {
        Surface::Sphere(
            Sphere::new(frame(DVec3::new(x, 0.0, 0.0), DVec3::Z, DVec3::X), 5.0).unwrap(),
        )
    };
    let d = (iv(0.0, TAU), iv(-FRAC_PI_2, FRAC_PI_2));
    let (a, b) = (s(0.0), s(6.0));
    for r in both(&a, d, &b, d) {
        // Circle in the plane x = 3 of radius 4 about the x axis.
        for p in sampled(&r, &a, &b) {
            assert!((p.x - 3.0).abs() < 2e-5, "{p:?}");
            assert!(
                (DVec3::new(0.0, p.y, p.z).length() - 4.0).abs() < 2e-5,
                "{p:?}"
            );
        }
        assert!((total_length(&r) - 8.0 * std::f64::consts::PI).abs() < 1e-3);
    }
}

#[test]
fn inclined_plane_cuts_cylinder_in_an_ellipse() {
    // Cylinder of radius 2 about z; plane z = y (45 degrees): semi-axes 2 and
    // 2 sqrt 2, perimeter by the arithmetic-geometric mean.
    let cyl =
        Surface::Cylinder(Cylinder::new(frame(DVec3::ZERO, DVec3::Z, DVec3::X), 2.0).unwrap());
    let n = DVec3::new(0.0, -1.0, 1.0).normalize();
    let plane = Surface::Plane(Plane::new(frame(DVec3::ZERO, n, DVec3::X)));
    let dc = (iv(0.0, TAU), iv(-10.0, 10.0));
    let dp = (iv(-20.0, 20.0), iv(-20.0, 20.0));
    // Perimeter of an ellipse a, b: 4 a E(e); here by direct quadrature.
    let (a, b) = (2.0 * 2f64.sqrt(), 2.0);
    let steps = 200_000;
    let perimeter: f64 = (0..steps)
        .map(|i| {
            let t = (f64::from(i) + 0.5) * TAU / f64::from(steps);
            (a * a * t.sin().powi(2) + b * b * t.cos().powi(2)).sqrt() * TAU / f64::from(steps)
        })
        .sum();
    for r in both(&cyl, dc, &plane, dp) {
        for p in sampled(&r, &cyl, &plane) {
            assert!((p.truncate().length() - 2.0).abs() < 2e-5, "{p:?}");
            assert!((p.z - p.y).abs() < 3e-5, "{p:?}");
        }
        assert!(
            (total_length(&r) - perimeter).abs() < 1e-3,
            "{}",
            total_length(&r)
        );
    }
}

#[test]
fn small_cylinder_through_a_large_one_makes_two_loops() {
    // x2 + y2 = 4 (about z) and y2 + z2 = 1 (about x): two separate closed
    // curves, one at x > 0 and one at x < 0, each with |x| between sqrt 3 and 2.
    let big =
        Surface::Cylinder(Cylinder::new(frame(DVec3::ZERO, DVec3::Z, DVec3::X), 2.0).unwrap());
    let small =
        Surface::Cylinder(Cylinder::new(frame(DVec3::ZERO, DVec3::X, DVec3::Y), 1.0).unwrap());
    let d = (iv(0.0, TAU), iv(-10.0, 10.0));
    let (t, o) = (Tol::default(), SolveOptions::default());
    let r = surface_surface(&big, d, &small, d, &t, &o).unwrap();
    assert!(r.points.is_empty(), "no contact points expected");
    let (mut positive, mut negative) = (0, 0);
    for p in sampled(&r, &big, &small) {
        assert!(((p.x * p.x + p.y * p.y).sqrt() - 2.0).abs() < 3e-5, "{p:?}");
        assert!(((p.y * p.y + p.z * p.z).sqrt() - 1.0).abs() < 3e-5, "{p:?}");
        assert!(
            p.x.abs() > 3f64.sqrt() - 1e-4 && p.x.abs() < 2.0 + 1e-4,
            "{p:?}"
        );
        if p.x > 0.0 {
            positive += 1;
        } else {
            negative += 1;
        }
    }
    assert!(positive > 0 && negative > 0);
    // Both loops complete: the extreme points x = +-2 (y = 0, z = +-1) and
    // x = +-sqrt 3 (y = +-1, z = 0) are all reached.
    let reached = |want: DVec3| {
        sampled(&r, &big, &small)
            .iter()
            .any(|p| p.distance(want) < 0.2)
    };
    for sx in [1.0, -1.0] {
        for s in [1.0, -1.0] {
            assert!(reached(DVec3::new(2.0 * sx, 0.0, s)));
            assert!(reached(DVec3::new(3f64.sqrt() * sx, s, 0.0)));
        }
    }
    // Symmetry: the total length is four times one quarter of a loop pair;
    // compare with direct quadrature of the curve y = sin t, z = cos t,
    // x = sqrt(4 - sin2 t).
    let steps = 400_000;
    let mut length = 0.0;
    let point = |t: f64| DVec3::new((4.0 - t.sin().powi(2)).sqrt(), t.sin(), t.cos());
    let mut last = point(0.0);
    for i in 1..=steps {
        let p = point(TAU * f64::from(i) / f64::from(steps));
        length += p.distance(last);
        last = p;
    }
    assert!(
        (total_length(&r) - 2.0 * length).abs() < 2e-3,
        "{}",
        total_length(&r)
    );
}

#[test]
fn parallel_and_identical_planes() {
    let p = |z: f64, flip: bool| {
        let n = if flip { -DVec3::Z } else { DVec3::Z };
        Surface::Plane(Plane::new(frame(DVec3::new(0.0, 0.0, z), n, DVec3::X)))
    };
    let d = (iv(-5.0, 5.0), iv(-5.0, 5.0));
    let (t, o) = (Tol::default(), SolveOptions::default());
    let apart = surface_surface(&p(0.0, false), d, &p(1.0, false), d, &t, &o).unwrap();
    assert!(apart.curves.is_empty() && apart.points.is_empty() && apart.coincidence.is_none());
    let same = surface_surface(&p(0.0, false), d, &p(0.0, false), d, &t, &o).unwrap();
    assert!(
        same.coincidence
            .as_ref()
            .is_some_and(|c| c.same_orientation)
    );
    let facing = surface_surface(&p(0.0, false), d, &p(0.0, true), d, &t, &o).unwrap();
    assert!(
        facing
            .coincidence
            .as_ref()
            .is_some_and(|c| !c.same_orientation)
    );
}
