//! Properties on random pairs: points on both surfaces (checked in every run),
//! the two methods agree, nothing is missed, operand order does not matter.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

mod common;
#[path = "common/ssi.rs"]
mod ssi;

use common::{nurbs_surface, v3};
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use proptest::prelude::*;
use ssi::*;

fn clip(s: &Surface) -> (Interval, Interval) {
    match s {
        Surface::Plane(_) => (iv(-12.0, 12.0), iv(-12.0, 12.0)),
        Surface::Cylinder(_) => (full(), iv(-10.0, 10.0)),
        Surface::Cone(c) => (full(), iv(c.apex_v(), c.apex_v() + 8.0)),
        _ => s.domain(),
    }
}

fn near_frame() -> impl Strategy<Value = Frame> {
    (v3(2.0), v3(1.0))
        .prop_filter("direction", |(_, z)| z.length() > 0.1)
        .prop_map(|(o, z)| Frame::from_origin_z(o, z).unwrap())
}

fn quadric() -> impl Strategy<Value = Surface> {
    (near_frame(), 0.5..3.0f64, 0.2..1.0f64, 0usize..5).prop_map(|(f, r, a, kind)| match kind {
        0 => Surface::Plane(Plane::new(f)),
        1 => Surface::Cylinder(Cylinder::new(f, r).unwrap()),
        2 => Surface::Cone(Cone::new(f, r, a).unwrap()),
        3 => Surface::Sphere(Sphere::new(f, r).unwrap()),
        _ => Surface::Torus(Torus::new(f, r + 1.0, 0.3 + 0.5 * a).unwrap()),
    })
}

/// Signed distance to an analytic surface; `None` where it says nothing.
fn signed(s: &Surface, p: DVec3) -> Option<f64> {
    let local = |f: Frame| f.point_to_local(p);
    Some(match s {
        Surface::Plane(s) => local(s.frame()).z,
        Surface::Sphere(s) => local(s.frame()).length() - s.radius(),
        Surface::Cylinder(s) => {
            let l = local(s.frame());
            l.x.hypot(l.y) - s.radius()
        }
        Surface::Cone(s) => {
            let l = local(s.frame());
            let (sin, cos) = s.half_angle().sin_cos();
            (l.x.hypot(l.y) - s.radius()) * cos - l.z * sin
        }
        Surface::Torus(s) => {
            let l = local(s.frame());
            (l.x.hypot(l.y) - s.major()).hypot(l.z) - s.minor()
        }
        Surface::Nurbs(_) => return None,
    })
}

/// Whether the foot of `p` on `s` lies well inside the clip.
fn within(s: &Surface, p: DVec3) -> bool {
    let q = s.closest_point(p, &Tol::default());
    let (u, v) = clip(s);
    let inside = |x: f64, r: Interval| x > r.lo + 0.05 && x < r.hi - 0.05;
    match s {
        Surface::Plane(_) => inside(q.u, u) && inside(q.v, v),
        Surface::Cylinder(_) | Surface::Cone(_) => inside(q.v, v),
        _ => true,
    }
}

/// Every cell of `a` where the distance to `b` changes sign holds a curve
/// within its diagonal, and every crossing curve has a sign change around it.
fn complete(r: &SurfaceSurface, a: &Surface, b: &Surface) {
    let (u, v) = clip(a);
    let n = 48;
    let samples_of_curves: Vec<DVec3> = r
        .curves
        .iter()
        .flat_map(|c| samples(c, 2000).into_iter().map(|t| c.curve.eval(t)))
        .collect();
    let at = |i: usize, j: usize| {
        a.eval(
            u.lo + u.length() * i as f64 / n as f64,
            v.lo + v.length() * j as f64 / n as f64,
        )
    };
    for i in 0..n {
        for j in 0..n {
            let corners = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
            let g: Vec<f64> = corners.iter().filter_map(|&p| signed(b, p)).collect();
            let change = g.iter().any(|&x| x > 1e-4) && g.iter().any(|&x| x < -1e-4);
            if !change || !corners.iter().all(|&p| within(b, p)) {
                continue;
            }
            let centre = corners.iter().sum::<DVec3>() / 4.0;
            let size = corners[0]
                .distance(corners[3])
                .max(corners[1].distance(corners[2]));
            let best = samples_of_curves
                .iter()
                .map(|p| p.distance(centre))
                .fold(f64::INFINITY, f64::min);
            assert!(
                best <= size + 0.02,
                "missed a crossing near {centre:?}: {best}"
            );
        }
    }
    for c in r.curves.iter().filter(|c| !c.tangent) {
        for t in [0.3, 0.5, 0.7] {
            let t = c.range.lerp(t);
            let p = c.curve.eval(t);
            let q = a.closest_point(p, &Tol::default());
            let h = 2e-3;
            let around: Vec<f64> = (0..16)
                .filter_map(|k| {
                    let w = DVec2::from_angle(k as f64 * std::f64::consts::FRAC_PI_8);
                    let d = a.derivs(q.u, q.v);
                    let (su, sv) = (d.du.length().max(0.1), d.dv.length().max(0.1));
                    signed(b, a.eval(q.u + h * w.x / su, q.v + h * w.y / sv))
                })
                .collect();
            // Skipped where the surfaces cross too gently to show it.
            let top = around.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            if top > 1e-4 {
                assert!(
                    around.iter().any(|&x| x > 0.0) && around.iter().any(|&x| x < 0.0),
                    "curve without a crossing at {p:?}"
                );
            }
        }
    }
}

fn total_length(r: &SurfaceSurface) -> f64 {
    r.curves
        .iter()
        .filter(|c| c.range.length().is_finite())
        .map(|c| c.curve.length(c.range, &Tol::default()).unwrap())
        .sum()
}

/// Largest distance from a curve of `a` to the curves of `b`.
fn hausdorff(a: &SurfaceSurface, b: &SurfaceSurface) -> f64 {
    let tol = Tol::default();
    let mut worst = 0.0_f64;
    for c in &a.curves {
        for t in samples(c, 40) {
            let p = c.curve.eval(t);
            let best = b
                .curves
                .iter()
                .map(|d| d.curve.closest_point(p, &tol).distance)
                .fold(f64::INFINITY, f64::min);
            worst = worst.max(best);
        }
    }
    worst
}

fn solve(a: &Surface, b: &Surface) -> SurfaceSurface {
    run_in(a, clip(a), b, clip(b))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn nothing_is_missed_and_order_does_not_matter(a in quadric(), b in quadric()) {
        let r = solve(&a, &b);
        if r.coincidence.is_none() {
            complete(&r, &a, &b);
            complete(&r, &b, &a);
        }
        let s = solve(&b, &a);
        prop_assert_eq!(r.curves.len(), s.curves.len());
        for (c, d) in r.curves.iter().zip(&s.curves) {
            prop_assert_eq!(&c.curve, &d.curve);
            prop_assert_eq!(c.range, d.range);
            prop_assert_eq!(&c.pcurve_a, &d.pcurve_b);
            prop_assert_eq!(&c.pcurve_b, &d.pcurve_a);
        }
    }

    #[test]
    fn the_two_methods_agree(a in quadric(), b in quadric()) {
        let exact = solve(&a, &b);
        // Only pairs with a closed form, whose answer is not itself marched.
        prop_assume!(!exact.curves.is_empty());
        prop_assume!(exact.curves.iter().all(|c| !matches!(&c.curve, Curve3::Nurbs(n) if n.degree() == 3)));
        let marched = general_in(&a, clip(&a), &b, clip(&b));
        let (l, m) = (total_length(&exact), total_length(&marched));
        prop_assert!((l - m).abs() <= 1e-3 * (1.0 + l), "lengths {} {}", l, m);
        prop_assert!(hausdorff(&marched, &exact) <= 1e-4);
        prop_assert!(hausdorff(&exact, &marched) <= 1e-4);
        prop_assert_eq!(components(&exact), components(&marched));
    }

    #[test]
    fn closed_form_pairs_agree(kind in 0usize..5, o in v3(1.5), z in v3(1.0), r in 0.5..2.0f64) {
        prop_assume!(z.length() > 0.2);
        let f = Frame::from_origin_z(o, z).unwrap();
        let plane = Surface::Plane(Plane::new(f));
        let (a, b) = match kind {
            0 => (Surface::Cylinder(Cylinder::new(Frame::world(), r).unwrap()), plane),
            1 => (Surface::Sphere(Sphere::new(Frame::world(), r + 1.5).unwrap()), plane),
            2 => (Surface::Cone(Cone::new(Frame::world(), r, 0.5).unwrap()), plane),
            3 => (
                Surface::Sphere(Sphere::new(Frame::world(), r + 1.0).unwrap()),
                Surface::Sphere(Sphere::new(f, r + 0.7).unwrap()),
            ),
            _ => (
                Surface::Cylinder(Cylinder::new(Frame::world(), r).unwrap()),
                Surface::Sphere(Sphere::new(
                    Frame::from_origin_z(DVec3::new(0.0, 0.0, o.z), z).unwrap(), r + 0.5).unwrap()),
            ),
        };
        let exact = solve(&a, &b);
        let marched = general_in(&a, clip(&a), &b, clip(&b));
        prop_assert_eq!(components(&exact), components(&marched));
        let (l, m) = (total_length(&exact), total_length(&marched));
        prop_assert!((l - m).abs() <= 1e-3 * (1.0 + l), "lengths {} {}", l, m);
        prop_assert!(hausdorff(&marched, &exact) <= 1e-4);
        // Parabola and hyperbola branches are longer than the clip.
        if exact.curves.iter().all(|c| !matches!(c.curve, Curve3::Nurbs(_))) {
            prop_assert!(hausdorff(&exact, &marched) <= 1e-4);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    #[test]
    fn nurbs_against_analytic(s in nurbs_surface(), f in near_frame(), r in 0.5..3.0f64, sphere in any::<bool>()) {
        let a = Surface::Nurbs(s);
        let b = if sphere {
            Surface::Sphere(Sphere::new(f, r).unwrap())
        } else {
            Surface::Plane(Plane::new(f))
        };
        let r = solve(&a, &b);
        complete(&r, &a, &b);
    }
}
