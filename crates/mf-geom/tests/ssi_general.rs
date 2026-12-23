//! The marching method on answers known in closed form or by construction.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

#[path = "common/ssi.rs"]
mod ssi;

use mf_geom::*;
use mf_math::{DVec3, Interval};
use ssi::*;

const Z: [f64; 3] = [0.0, 0.0, 1.0];
const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const O: [f64; 3] = [0.0; 3];

fn tall() -> (Interval, Interval) {
    (full(), iv(-8.0, 8.0))
}

fn crossed(r1: f64, r2: f64) -> SurfaceSurface {
    run_in(&cylinder(O, X, r1), tall(), &cylinder(O, Y, r2), tall())
}

#[test]
fn equal_perpendicular_cylinders() {
    let r = crossed(1.0, 1.0);
    let mut worst = 0.0_f64;
    every_point(&r, |p| {
        worst = worst.max((p.x - p.y).abs().min((p.x + p.y).abs()) / 2f64.sqrt());
    });
    println!("largest distance from the planes x = +-y: {worst:e}");
    assert!(worst <= 1e-5);
    // Four half ellipses meet at each branch point (0, 0, +-1).
    for z in [1.0, -1.0] {
        assert_eq!(ends_at(&r, [0.0, 0.0, z]), 4, "{}", summary(&r));
    }
    for c in &r.curves {
        for t in [c.range.lo, c.range.hi] {
            let p = c.curve.eval(t);
            if p.z.abs() > 0.99 {
                println!("branch end {:?}", p.to_array());
            }
        }
    }
    assert!(r.points.is_empty());
    assert_eq!(components(&r), 1);
}

#[test]
fn unequal_perpendicular_cylinders() {
    let r = crossed(1.0, 2.0);
    assert_eq!(components(&r), 2, "{}", summary(&r));
    // x2 = 4 - z2 and y2 = 1 - z2: two loops, at x > 0 and x < 0.
    every_point(&r, |p| assert!(p.x.abs() >= 3f64.sqrt() - 1e-5));
}

fn ball(d: f64, radius: f64) -> SurfaceSurface {
    let s = sphere([d, 0.0, 0.0], radius);
    run_in(&s, s.domain(), &cylinder(O, Z, 1.0), tall())
}

#[test]
fn sphere_off_axis_cylinder() {
    // z2 = R2 - 1 - d2 + 2 d cos u.
    let one = ball(1.5, 1.0);
    assert_eq!(components(&one), 1, "{}", summary(&one));
    every_point(&one, |p| assert!(p.x >= 0.75 - 1e-5));
    let two = ball(0.5, 3.0);
    assert_eq!(components(&two), 2, "{}", summary(&two));
    assert!(two.curves.iter().all(|c| c.closed));
    // R = d + 1: a figure of eight crossing itself at (-1, 0, 0).
    let eight = ball(1.0, 2.0);
    assert_eq!(components(&eight), 1, "{}", summary(&eight));
    assert_eq!(ends_at(&eight, [-1.0, 0.0, 0.0]), 4, "{}", summary(&eight));
}

#[test]
fn oblique_plane_through_torus() {
    let t = torus(O, Z, 2.0, 1.0);
    let cut = |o: [f64; 3], tilt: f64| {
        let p = plane(o, [tilt.sin(), 0.0, tilt.cos()]);
        run_in(&t, t.domain(), &p, (iv(-9.0, 9.0), iv(-9.0, 9.0)))
    };
    // Nearly flat through the centre: an inner and an outer loop.
    let r = cut(O, 0.2);
    assert_eq!(components(&r), 2, "{}", summary(&r));
    // Upright past the hole: one loop.
    let r = run_in(
        &t,
        t.domain(),
        &plane([2.0, 0.0, 0.0], [1.0, 0.0, 0.2]),
        (iv(-9.0, 9.0), iv(-9.0, 9.0)),
    );
    assert_eq!(components(&r), 1, "{}", summary(&r));
    // Villarceau: sin(tilt) = 1/2 gives two circles of radius 2 centred at
    // (0, +-1, 0) that cross where the plane touches the torus.
    let r = cut(O, 30f64.to_radians());
    every_point(&r, |p| {
        let a = (p.distance(DVec3::new(0.0, 1.0, 0.0)) - 2.0).abs();
        let b = (p.distance(DVec3::new(0.0, -1.0, 0.0)) - 2.0).abs();
        assert!(a.min(b) < 2e-5, "{p:?} is on neither circle");
    });
    let c = 30f64.to_radians().cos();
    for sign in [1.0, -1.0] {
        let p = [sign * 1.5 * c / c, 0.0, -sign * 3f64.sqrt() / 2.0];
        assert_eq!(ends_at(&r, p), 4, "{}", summary(&r));
    }
}

#[test]
fn cone_and_cylinder() {
    // A cylinder of radius 0.3 about the line y = 0, z = 2 pierces the cone
    // x2 + y2 = z2 on both sides.
    let k = cone(O, Z, 0.0, std::f64::consts::FRAC_PI_4);
    let c = cylinder([0.0, 0.0, 2.0], X, 0.3);
    let r = run_in(&k, (full(), iv(0.0, 5.0)), &c, tall());
    assert_eq!(components(&r), 2, "{}", summary(&r));
    every_point(&r, |p| {
        assert!((p.x.hypot(p.y) - p.z).abs() < 2e-5);
        assert!((p.y.hypot(p.z - 2.0) - 0.3).abs() < 2e-5);
    });
}

#[test]
fn cone_apex_on_a_cylinder() {
    // The apex (1, 0, 0) lies on the cylinder; its tangent plane there, x = 1,
    // holds the axis of the cone and so two rulings.
    let k = cone(X, Z, 0.0, 0.5);
    let r = run_in(&k, (full(), iv(0.0, 2.0)), &cylinder(O, Z, 1.0), tall());
    assert_eq!(ends_at(&r, X), 2, "{}", summary(&r));
}

/// Bicubic sheet over `[-2.5, 2.5]` squared with the given heights.
fn sheet(f: impl Fn(f64, f64) -> f64) -> Surface {
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let mut net = Vec::new();
    for i in 0..6 {
        for j in 0..6 {
            let (x, y) = (i as f64 - 2.5, j as f64 - 2.5);
            net.push(DVec3::new(x, y, f(x, y)));
        }
    }
    Surface::Nurbs(NurbsSurface::new((3, 3), k.clone(), k, net, None).unwrap())
}

#[test]
fn nurbs_plane_section() {
    let s = sheet(|x, y| 0.8 * (0.9 * x).sin() * (0.7 * y).cos());
    let r = run_in(
        &s,
        s.domain(),
        &plane([0.0, 0.0, 0.1], Z),
        (iv(-8.0, 8.0), iv(-8.0, 8.0)),
    );
    assert!(!r.curves.is_empty());
    every_point(&r, |p| assert!((p.z - 0.1).abs() <= 1e-5));
    // Each end of each piece is on the border of the sheet.
    for c in &r.curves {
        for t in [c.range.lo, c.range.hi] {
            let p = c.curve.eval(t);
            assert!((p.x.abs().max(p.y.abs()) - 2.5).abs() < 1e-4, "{p:?}");
        }
    }
}

#[test]
fn small_loop_inside_a_nurbs_patch() {
    // A dome just reaching through a plane: a small closed loop away from
    // every boundary.
    let s = sheet(|x, y| -0.1 * (x * x + y * y));
    let top = s.eval(1.5, 1.5).z;
    let r = run_in(
        &s,
        s.domain(),
        &plane([0.0, 0.0, top - 1e-3], Z),
        (iv(-8.0, 8.0), iv(-8.0, 8.0)),
    );
    assert_eq!(r.curves.len(), 1, "{}", summary(&r));
    assert!(r.curves[0].closed);
    // Raised clear of the plane there is nothing.
    let r = run(&s, &plane([0.0, 0.0, top + 1e-3], Z));
    assert!(r.curves.is_empty() && r.points.is_empty());
}

#[test]
fn crossing_nurbs_surfaces() {
    let a = sheet(|x, y| 0.8 * (0.9 * x).sin() * (0.7 * y).cos());
    let b = sheet(|x, y| 0.15 * x * x + 0.1 * y - 0.4);
    let r = run(&a, &b);
    assert_eq!(components(&r), 3, "{}", summary(&r));
}

#[test]
fn touching_surfaces() {
    // Sphere resting on a tilted plane, by the marching method: one contact.
    let n = DVec3::new(1.0, 2.0, 2.0) / 3.0;
    let s = sphere((n * 2.0).to_array(), 2.0);
    let wide = (iv(-8.0, 8.0), iv(-8.0, 8.0));
    let r = general_in(&s, s.domain(), &plane(O, n.to_array()), wide);
    assert!(r.curves.is_empty(), "{}", summary(&r));
    assert_eq!(r.points.len(), 1);
    assert!(r.points[0].point.length() < 1e-4);
    // A cylinder touching a plane, a torus resting on one and a sphere inside
    // a cylinder: tangent curves.
    for (a, b, length) in [
        (cylinder(O, Z, 1.0), plane(X, X), 16.0),
        (
            torus(O, Z, 3.0, 1.0),
            plane(Z, Z),
            3.0 * std::f64::consts::TAU,
        ),
        (sphere(O, 1.0), cylinder(O, Y, 1.0), std::f64::consts::TAU),
    ] {
        let clip = |s: &Surface| match s {
            Surface::Plane(_) => wide,
            Surface::Cylinder(_) => tall(),
            _ => s.domain(),
        };
        let r = general_in(&a, clip(&a), &b, clip(&b));
        assert!(r.curves.iter().all(|c| c.tangent), "{}", summary(&r));
        let mut total = 0.0;
        for c in &r.curves {
            total += c.curve.length(c.range, &mf_math::Tol::default()).unwrap();
        }
        assert!((total - length).abs() < 1e-3, "{total} {}", summary(&r));
        assert_eq!(components(&r), 1, "{}", summary(&r));
    }
}

#[test]
fn limits_give_undecided() {
    let a = cylinder(O, X, 1.0);
    let b = cylinder(O, Y, 2.0);
    let opts = SolveOptions {
        max_cells: 4,
        ..Default::default()
    };
    let r = surface_surface(&a, tall(), &b, tall(), &mf_math::Tol::default(), &opts);
    assert!(matches!(r, Err(GeomError::Undecided(_))), "{r:?}");
}

#[test]
fn unbounded_pairs_are_refused() {
    let a = cone(O, Z, 1.0, 0.3);
    let b = cylinder(O, X, 1.0);
    let r = surface_surface(
        &a,
        a.domain(),
        &b,
        b.domain(),
        &mf_math::Tol::default(),
        &SolveOptions::default(),
    );
    assert_eq!(r, Err(GeomError::UnboundedRange));
    // Two crossing cylinders meet in a bounded set all the same.
    let r = run(&cylinder(O, X, 1.0), &cylinder(O, Y, 2.0));
    assert_eq!(components(&r), 2);
}
