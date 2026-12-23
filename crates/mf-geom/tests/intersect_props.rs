//! Randomised intersection properties.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{iv, tol, v2, v3};
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval};
use proptest::prelude::*;
use std::f64::consts::{PI, TAU};

/// A random curve of any analytic kind or a cubic NURBS, with its range.
fn curve2() -> impl Strategy<Value = (Curve2, Interval)> {
    let angle = 0.0..TAU;
    prop_oneof![
        (v2(3.0), 0.0..PI).prop_map(|(o, a)| {
            let d = DVec2::from_angle(a);
            let line = Line2::new(o - d * 8.0, d).unwrap();
            (Curve2::Line(line), iv(0.0, 16.0))
        }),
        (v2(3.0), 1.0..6.0f64, angle.clone()).prop_map(|(c, r, a)| {
            let c = Circle2::new(c, DVec2::from_angle(a), r, false).unwrap();
            (Curve2::Circle(c), iv(0.0, TAU))
        }),
        (v2(3.0), 2.0..6.0f64, 0.5..2.0f64, angle, any::<bool>()).prop_map(|(c, a, b, dir, cw)| {
            let e = Ellipse2::new(c, DVec2::from_angle(dir), a, b, cw).unwrap();
            (Curve2::Ellipse(e), iv(0.0, TAU))
        }),
    ]
}

fn cubic2() -> impl Strategy<Value = (Curve2, Interval)> {
    prop::collection::vec(v2(8.0), 6).prop_map(|p| {
        let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
        let n = NurbsCurve2::new(3, k, p, None).unwrap();
        (Curve2::Nurbs(n), iv(0.0, 3.0))
    })
}

/// Sign changes of the side of `line` along `b`, counted by dense sampling, or
/// `None` if the case is too close to tangency or to an end to be decided.
fn crossings(line: &Line2, len: f64, b: &Curve2, r: Interval) -> Option<usize> {
    const N: usize = 20_000;
    let side = |t: f64| line.direction().perp_dot(b.eval(t) - line.origin());
    let f: Vec<f64> = (0..=N).map(|i| side(r.lerp(i as f64 / N as f64))).collect();
    let closed = b.is_closed(&tol());
    let mut count = 0;
    for i in 0..N {
        if f[i].abs() < 1e-3 {
            let turning = i > 0 && (f[i] - f[i - 1]) * (f[i + 1] - f[i]) <= 0.0;
            if turning || (!closed && i == 0) {
                return None;
            }
        }
        if (f[i] > 0.0) != (f[i + 1] > 0.0) {
            let t = r.lerp((i as f64 + 0.5) / N as f64);
            let s = line.direction().dot(b.eval(t) - line.origin());
            if s.abs() < 1e-2 || (s - len).abs() < 1e-2 {
                return None;
            }
            count += usize::from(s > 0.0 && s < len);
        }
    }
    (closed || f[N].abs() >= 1e-3).then_some(count)
}

fn general(a: &(Curve2, Interval), b: &(Curve2, Interval)) -> CurveCurve<DVec2> {
    let o = SolveOptions::default();
    curve_curve_2d_general(&a.0, a.1, &b.0, b.1, &tol(), &o).unwrap()
}

fn closed_form(a: &(Curve2, Interval), b: &(Curve2, Interval)) -> CurveCurve<DVec2> {
    let o = SolveOptions::default();
    curve_curve_2d(&a.0, a.1, &b.0, b.1, &tol(), &o).unwrap()
}

fn check(a: &(Curve2, Interval), b: &(Curve2, Interval), r: &CurveCurve<DVec2>) {
    for h in &r.points {
        assert!(
            a.1.contains_exact(h.t_a) && b.1.contains_exact(h.t_b),
            "{h:?}"
        );
        assert!(a.0.eval(h.t_a).distance(h.point) <= 1e-5, "{h:?}");
        assert!(b.0.eval(h.t_b).distance(h.point) <= 1e-5, "{h:?}");
    }
    assert!(r.points.windows(2).all(|w| w[0].t_a <= w[1].t_a));
}

/// Every point of one result appears in the other.
fn same_points(a: &[DVec2], b: &[DVec2]) {
    assert_eq!(a.len(), b.len(), "{a:?} {b:?}");
    for p in a {
        assert!(b.iter().any(|q| p.distance(*q) < 1e-4), "{a:?} {b:?}");
    }
}

fn points(r: &CurveCurve<DVec2>) -> Vec<DVec2> {
    r.points.iter().map(|h| h.point).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn closed_and_general_agree(a in curve2(), b in curve2()) {
        let (c, g) = (closed_form(&a, &b), general(&a, &b));
        check(&a, &b, &c);
        check(&a, &b, &g);
        same_points(&points(&c), &points(&g));
    }

    #[test]
    fn swapping_and_repeating(a in curve2(), b in prop_oneof![curve2(), cubic2()]) {
        let r = closed_form(&a, &b);
        check(&a, &b, &r);
        same_points(&points(&r), &points(&closed_form(&b, &a)));
        prop_assert_eq!(&r, &closed_form(&a, &b));
    }

    #[test]
    fn counts_match_sampling(
        o in v2(4.0),
        angle in 0.0..PI,
        b in prop_oneof![curve2(), cubic2()],
    ) {
        let d = DVec2::from_angle(angle);
        let line = Line2::new(o - d * 10.0, d).unwrap();
        let want = crossings(&line, 20.0, &b.0, b.1);
        prop_assume!(want.is_some());
        let a = (Curve2::Line(line), iv(0.0, 20.0));
        let r = closed_form(&a, &b);
        check(&a, &b, &r);
        prop_assert_eq!(Some(r.points.len()), want, "{:?}", r);
    }

    #[test]
    fn nurbs_pairs_are_symmetric(a in cubic2(), b in cubic2()) {
        let r = closed_form(&a, &b);
        check(&a, &b, &r);
        same_points(&points(&r), &points(&closed_form(&b, &a)));
    }
}

fn surfaces() -> impl Strategy<Value = Surface> {
    let frame = (v3(3.0), v3(1.0))
        .prop_filter("direction", |(_, z)| z.length() > 0.2)
        .prop_map(|(o, z)| Frame::from_origin_z(o, z).unwrap());
    (frame, 0..5usize, 2.0..5.0f64, 0.3..1.5f64).prop_map(|(f, kind, big, small)| match kind {
        0 => Surface::Plane(Plane::new(f)),
        1 => Surface::Cylinder(Cylinder::new(f, big).unwrap()),
        2 => Surface::Cone(Cone::new(f, big, small * 0.6).unwrap()),
        3 => Surface::Sphere(Sphere::new(f, big).unwrap()),
        _ => Surface::Torus(Torus::new(f, big, small).unwrap()),
    })
}

/// Sign of the side of the surface, from its implicit equation.
fn side(s: &Surface, p: DVec3) -> f64 {
    match s {
        Surface::Plane(s) => s.frame().point_to_local(p).z,
        Surface::Cylinder(s) => {
            let l = s.frame().point_to_local(p);
            l.x.hypot(l.y) - s.radius()
        }
        Surface::Cone(s) => {
            let l = s.frame().point_to_local(p);
            l.x.hypot(l.y) - s.radius_at(l.z).max(0.0)
        }
        Surface::Sphere(s) => p.distance(s.frame().origin) - s.radius(),
        Surface::Torus(s) => {
            let l = s.frame().point_to_local(p);
            (l.x.hypot(l.y) - s.major()).hypot(l.z) - s.minor()
        }
        Surface::Nurbs(_) => f64::NAN,
    }
}

fn zeros(s: &Surface, c: &Curve3, r: Interval) -> Option<usize> {
    const N: usize = 40_000;
    let f: Vec<f64> = (0..=N)
        .map(|i| side(s, c.eval(r.lerp(i as f64 / N as f64))))
        .collect();
    let mut count = 0;
    for i in 0..N {
        if f[i].abs() < 1e-2 {
            let turning = i > 0 && (f[i] - f[i - 1]) * (f[i + 1] - f[i]) <= 0.0;
            if turning || i == 0 {
                return None;
            }
        }
        count += usize::from((f[i] > 0.0) != (f[i + 1] > 0.0));
    }
    // A cone's apex is a kink of the side function.
    if let Surface::Cone(k) = s {
        let apex = k.frame().origin + k.frame().z * k.apex_v();
        if (0..=N).any(|i| c.eval(r.lerp(i as f64 / N as f64)).distance(apex) < 0.2) {
            return None;
        }
    }
    (f[N].abs() >= 1e-2).then_some(count)
}

/// Lines, conics and rational or polynomial cubics.
fn curve3() -> impl Strategy<Value = (Curve3, Interval)> {
    let frame = || {
        (v3(3.0), v3(1.0))
            .prop_filter("direction", |(_, z)| z.length() > 0.2)
            .prop_map(|(o, z)| Frame::from_origin_z(o, z).unwrap())
    };
    prop_oneof![
        (v3(3.0), v3(1.0))
            .prop_filter("direction", |(_, d)| d.length() > 0.2)
            .prop_map(|(o, d)| {
                let d = d.normalize();
                let line = Line3::new(o - d * 10.0, d).unwrap();
                (Curve3::Line(line), iv(0.0, 20.0))
            }),
        (frame(), 1.0..6.0f64)
            .prop_map(|(f, r)| { (Curve3::Circle(Circle3::new(f, r).unwrap()), iv(0.0, TAU)) }),
        (frame(), 2.0..6.0f64, 0.5..2.0f64).prop_map(|(f, a, b)| {
            (
                Curve3::Ellipse(Ellipse3::new(f, a, b).unwrap()),
                iv(0.0, TAU),
            )
        }),
        (
            prop::collection::vec(v3(8.0), 5),
            prop::collection::vec(0.5..2.0f64, 5)
        )
            .prop_map(|(p, w)| {
                let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0, 2.0];
                let n = NurbsCurve3::new(3, k, p, Some(w)).unwrap();
                (Curve3::Nurbs(n), iv(0.0, 2.0))
            }),
    ]
}

fn bounds(s: &Surface) -> (Interval, Interval) {
    let (u, v) = s.domain();
    let clip = |i: Interval| i.intersect(&iv(-200.0, 200.0));
    (clip(u), clip(v))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn surface_hits_match_sampling(s in surfaces(), c in curve3()) {
        let (c, range) = c;
        let o = SolveOptions::default();
        let r = curve_surface(&c, range, &s, bounds(&s), &tol(), &o).unwrap();
        let g = curve_surface_general(&c, range, &s, bounds(&s), &tol(), &o).unwrap();
        for h in r.points.iter().chain(&g.points) {
            prop_assert!(range.contains_exact(h.t));
            prop_assert!(c.eval(h.t).distance(s.eval(h.u, h.v)) <= 1e-5, "{:?}", h);
        }
        prop_assert_eq!(r.points.len(), g.points.len(), "{:?} {:?}", &r, &g);
        for (a, b) in r.points.iter().zip(&g.points) {
            prop_assert!(a.point.distance(b.point) < 1e-4);
        }
        if let Some(want) = zeros(&s, &c, range) {
            prop_assert_eq!(r.points.len(), want, "{:?}", &r);
        }
        prop_assert_eq!(&r, &curve_surface(&c, range, &s, bounds(&s), &tol(), &o).unwrap());
    }

    #[test]
    fn nurbs_surface_matches_the_analytic_one(c in curve3(), radius in 2.0..5.0f64) {
        let (c, range) = c;
        let frame = Frame::from_origin_z(DVec3::new(0.3, -0.2, 0.1), DVec3::new(0.2, 0.3, 1.0)).unwrap();
        let sphere = Sphere::new(frame, radius).unwrap();
        let (u, v) = sphere.domain();
        let n = Surface::Nurbs(sphere.to_nurbs(u, v).unwrap());
        let s = Surface::Sphere(sphere);
        prop_assume!(zeros(&s, &c, range).is_some());
        let o = SolveOptions::default();
        let a = curve_surface(&c, range, &s, s.domain(), &tol(), &o).unwrap();
        let b = curve_surface(&c, range, &n, n.domain(), &tol(), &o).unwrap();
        prop_assert_eq!(a.points.len(), b.points.len(), "{:?} {:?}", &a, &b);
        for (p, q) in a.points.iter().zip(&b.points) {
            prop_assert!(p.point.distance(q.point) < 1e-4);
        }
    }
}
