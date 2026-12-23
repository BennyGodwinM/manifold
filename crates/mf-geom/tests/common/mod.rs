//! Shared strategies and helpers.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use proptest::prelude::*;
use std::f64::consts::TAU;

pub fn tol() -> Tol {
    Tol::default()
}

pub fn iv(a: f64, b: f64) -> Interval {
    Interval::new(a, b)
}

pub fn v3(r: f64) -> impl Strategy<Value = DVec3> {
    prop::array::uniform3(-r..r).prop_map(DVec3::from_array)
}

pub fn v2(r: f64) -> impl Strategy<Value = DVec2> {
    prop::array::uniform2(-r..r).prop_map(DVec2::from_array)
}

pub fn frame() -> impl Strategy<Value = Frame> {
    (v3(10.0), v3(1.0))
        .prop_filter("direction", |(_, z)| z.length() > 0.1)
        .prop_map(|(o, z)| Frame::from_origin_z(o, z).unwrap())
}

/// Skewed frame used by deterministic tests.
pub fn some_frame() -> Frame {
    Frame::from_origin_z(DVec3::new(1.0, -2.0, 3.0), DVec3::new(0.3, -0.5, 0.8)).unwrap()
}

/// Clamped knot vector with distinct interior knots.
pub fn clamped(degree: usize, steps: &[f64]) -> Vec<f64> {
    let mut k = vec![0.0; degree + 1];
    let mut x = 0.0;
    for &s in &steps[..steps.len() - 1] {
        x += s;
        k.push(x);
    }
    x += steps[steps.len() - 1];
    k.extend(std::iter::repeat_n(x, degree + 1));
    k
}

pub fn nurbs3() -> impl Strategy<Value = NurbsCurve3> {
    (1usize..=5, 0usize..=5, any::<bool>()).prop_flat_map(|(p, extra, rational)| {
        let n = p + 1 + extra;
        (
            prop::collection::vec(0.2..1.0f64, extra + 1),
            prop::collection::vec(v3(10.0), n),
            prop::collection::vec(0.3..3.0f64, n),
        )
            .prop_map(move |(steps, pts, w)| {
                NurbsCurve3::new(p, clamped(p, &steps), pts, rational.then_some(w)).unwrap()
            })
    })
}

pub fn nurbs_surface() -> impl Strategy<Value = NurbsSurface> {
    (
        1usize..=3,
        1usize..=3,
        0usize..=2,
        0usize..=2,
        any::<bool>(),
    )
        .prop_flat_map(|(p, q, eu, ev, rational)| {
            let (nu, nv) = (p + 1 + eu, q + 1 + ev);
            (
                prop::collection::vec(0.3..1.0f64, eu + 1),
                prop::collection::vec(0.3..1.0f64, ev + 1),
                prop::collection::vec(-2.0..2.0f64, nu * nv),
                prop::collection::vec(0.4..2.5f64, nu * nv),
            )
                .prop_map(move |(su, sv, z, w)| {
                    let pts = (0..nu * nv)
                        .map(|k| DVec3::new(3.0 * (k / nv) as f64, 3.0 * (k % nv) as f64, z[k]))
                        .collect();
                    NurbsSurface::new(
                        (p, q),
                        clamped(p, &su),
                        clamped(q, &sv),
                        pts,
                        rational.then_some(w),
                    )
                    .unwrap()
                })
        })
}

pub fn curve3() -> impl Strategy<Value = Curve3> {
    prop_oneof![
        (v3(10.0), v3(1.0))
            .prop_filter("direction", |(_, d)| d.length() > 0.1)
            .prop_map(|(o, d)| Curve3::Line(Line3::new(o, d).unwrap())),
        (frame(), 0.1..20.0f64).prop_map(|(f, r)| Curve3::Circle(Circle3::new(f, r).unwrap())),
        (frame(), 0.1..20.0f64, 0.05..1.0f64)
            .prop_map(|(f, a, k)| Curve3::Ellipse(Ellipse3::new(f, a, a * k).unwrap())),
        nurbs3().prop_map(Curve3::Nurbs),
    ]
}

pub fn curve2() -> impl Strategy<Value = Curve2> {
    prop_oneof![
        (v2(10.0), v2(1.0))
            .prop_filter("direction", |(_, d)| d.length() > 0.1)
            .prop_map(|(o, d)| Curve2::Line(Line2::new(o, d).unwrap())),
        (v2(10.0), 0.0..TAU, 0.1..20.0f64, any::<bool>()).prop_map(|(c, a, r, cw)| {
            Curve2::Circle(Circle2::new(c, DVec2::from_angle(a), r, cw).unwrap())
        }),
        (
            v2(10.0),
            0.0..TAU,
            0.1..20.0f64,
            0.05..1.0f64,
            any::<bool>()
        )
            .prop_map(|(c, a, r, k, cw)| {
                Curve2::Ellipse(Ellipse2::new(c, DVec2::from_angle(a), r, r * k, cw).unwrap())
            }),
        nurbs3().prop_map(|n| {
            let pts = n.points().iter().map(|p| p.truncate()).collect();
            Curve2::Nurbs(
                NurbsCurve2::new(
                    n.degree(),
                    n.knots().to_vec(),
                    pts,
                    n.weights().map(<[f64]>::to_vec),
                )
                .unwrap(),
            )
        }),
    ]
}

pub fn surface() -> impl Strategy<Value = Surface> {
    prop_oneof![
        frame().prop_map(|f| Surface::Plane(Plane::new(f))),
        (frame(), 0.2..10.0f64).prop_map(|(f, r)| Surface::Cylinder(Cylinder::new(f, r).unwrap())),
        (frame(), 0.0..5.0f64, 0.1..1.3f64, any::<bool>()).prop_map(|(f, r, a, n)| {
            Surface::Cone(Cone::new(f, r, if n { -a } else { a }).unwrap())
        }),
        (frame(), 0.2..10.0f64).prop_map(|(f, r)| Surface::Sphere(Sphere::new(f, r).unwrap())),
        (frame(), 2.0..10.0f64, 0.1..0.8f64)
            .prop_map(|(f, a, k)| Surface::Torus(Torus::new(f, a, a * k).unwrap())),
        nurbs_surface().prop_map(Surface::Nurbs),
    ]
}

/// A finite parameter inside the domain from a fraction in `[0, 1]`.
pub fn pick(domain: Interval, x: f64) -> f64 {
    let lo = if domain.lo.is_finite() {
        domain.lo
    } else if domain.hi.is_finite() {
        domain.hi - 8.0
    } else {
        -4.0
    };
    let hi = if domain.hi.is_finite() {
        domain.hi
    } else {
        lo + 8.0
    };
    lo + (hi - lo) * x
}

pub fn finite(domain: Interval) -> Interval {
    iv(pick(domain, 0.0), pick(domain, 1.0))
}

pub fn close(a: DVec3, b: DVec3, t: f64) {
    assert!(a.distance(b) <= t, "{a:?} != {b:?} (by {})", a.distance(b));
}
