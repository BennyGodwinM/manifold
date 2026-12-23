//! Closest points and parameter inversion.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame};
use proptest::prelude::*;
use std::f64::consts::{PI, TAU};

fn periodic_diff(a: f64, b: f64, period: Option<f64>) -> f64 {
    let d = (a - b).abs();
    period.map_or(d, |p| (d % p).min(p - d % p))
}

#[test]
fn point_on_circle_axis() {
    let c = Circle3::new(Frame::world(), 2.0).unwrap();
    let r = c.closest_point(DVec3::Z * 5.0, &tol());
    assert_eq!(r.t, 0.0);
    assert!((r.distance - 29.0_f64.sqrt()).abs() < 1e-14);
}

#[test]
fn ellipse_special_positions() {
    let e = Ellipse2::new(DVec2::ZERO, DVec2::X, 4.0, 2.0, false).unwrap();
    let t = tol();
    assert!((e.closest_point(DVec2::new(9.0, 0.0), &t).distance - 5.0).abs() < 1e-14);
    assert!((e.closest_point(DVec2::new(0.0, 9.0), &t).distance - 7.0).abs() < 1e-14);
    // From the centre the minor axis end is closest.
    assert!((e.closest_point(DVec2::ZERO, &t).distance - 2.0).abs() < 1e-14);
    // Inside the evolute on the major axis: the foot is off the axis.
    let r = e.closest_point(DVec2::new(1.0, 0.0), &t);
    assert!(r.point.y > 1.0 && r.distance < 2.0);
}

#[test]
fn surface_degenerate_queries() {
    let t = tol();
    let s = Sphere::new(Frame::world(), 2.0).unwrap();
    assert!((s.closest_point(DVec3::ZERO, &t).distance - 2.0).abs() < 1e-14);
    let c = Cylinder::new(Frame::world(), 2.0).unwrap();
    assert!((c.closest_point(DVec3::Z, &t).distance - 2.0).abs() < 1e-14);
    let torus = Torus::new(Frame::world(), 5.0, 1.0).unwrap();
    assert!((torus.closest_point(DVec3::ZERO, &t).distance - 4.0).abs() < 1e-14);
}

#[test]
fn cone_closest_point_to_apex_side() {
    let c = Cone::new(Frame::world(), 0.0, PI / 4.0).unwrap();
    let r = c.closest_point(DVec3::new(0.1, 0.0, -5.0), &tol());
    close(r.point, DVec3::ZERO, 1e-12);
}

#[test]
fn param_of_rejects_points_off_the_geometry() {
    let c = Circle3::new(Frame::world(), 2.0).unwrap();
    assert!(c.param_of(DVec3::new(2.0, 0.0, 1e-3), &tol()).is_none());
    assert_eq!(c.param_of(DVec3::new(2.0, 0.0, 1e-7), &tol()), Some(0.0));
    let s = Sphere::new(Frame::world(), 2.0).unwrap();
    assert!(s.param_of(DVec3::X * 2.1, &tol()).is_none());
}

#[test]
fn nurbs_self_closed_curve_projects() {
    let c = Circle3::new(Frame::world(), 2.0).unwrap();
    let n = c.to_nurbs(c.domain()).unwrap();
    for i in 0..24 {
        let a = TAU * f64::from(i) / 24.0;
        let r = n.closest_point(DVec3::new(3.0 * a.cos(), 3.0 * a.sin(), 0.0), &tol());
        assert!((r.distance - 1.0).abs() < 1e-12);
        close(r.point, c.eval(a), 1e-7);
    }
}

#[test]
fn nurbs_sphere_projection_including_poles() {
    let s = Sphere::new(some_frame(), 3.0).unwrap();
    let n = s.to_nurbs(s.domain().0, s.domain().1).unwrap();
    for (u, v) in [
        (0.3, 0.2),
        (4.0, -1.2),
        (2.0, 1.5),
        (0.0, std::f64::consts::FRAC_PI_2 - 1e-7),
    ] {
        let p = some_frame().origin + s.normal(u, v) * 5.0;
        let r = n.closest_point(p, &tol());
        assert!((r.distance - 2.0).abs() < 1e-9, "{}", r.distance);
    }
}

#[test]
fn closest_point_is_deterministic() {
    let s = Torus::new(some_frame(), 4.0, 1.0).unwrap();
    let n = s.to_nurbs(s.domain().0, s.domain().1).unwrap();
    let p = some_frame().origin;
    assert_eq!(n.closest_point(p, &tol()), n.closest_point(p, &tol()));
}

#[test]
fn solve_options_bound_the_search() {
    let c = NurbsCurve3::interpolate(&[DVec3::ZERO, DVec3::X, DVec3::Y], 2, &tol()).unwrap();
    let cheap = SolveOptions {
        max_iterations: 0,
        ..SolveOptions::default()
    };
    let a = c.closest_point_with(DVec3::ONE, &cheap);
    let b = c.closest_point(DVec3::ONE, &tol());
    assert!(b.distance <= a.distance);
}

proptest! {
    #[test]
    fn curve_residual_is_perpendicular_or_at_an_end(c in curve3(), p in v3(15.0)) {
        let r = c.closest_point(p, &tol());
        let d = c.domain();
        let at_end = d.lo.is_finite() && (r.t == d.lo || r.t == d.hi) && !c.is_periodic();
        // Degree-one NURBS have kinks at their knots.
        let kink = matches!(&c, Curve3::Nurbs(n)
            if n.degree() == 1 && n.knots().iter().any(|k| (k - r.t).abs() < 1e-9));
        let diff = r.point - p;
        if !at_end && !kink && diff.length() > 1e-9 {
            let cos = diff.normalize().dot(c.tangent(r.t));
            prop_assert!(cos.abs() < 1e-6, "cos {cos} at {}", r.t);
        }
        // Not beaten by dense sampling.
        let s = finite(d);
        for i in 0..=2000 {
            let q = c.eval(s.lerp(f64::from(i) / 2000.0));
            prop_assert!(r.distance <= q.distance(p) + 1e-9);
        }
    }

    #[test]
    fn curve2_closest_is_optimal(c in curve2(), p in v2(15.0)) {
        let r = c.closest_point(p, &tol());
        let s = finite(c.domain());
        for i in 0..=2000 {
            let q = c.eval(s.lerp(f64::from(i) / 2000.0));
            prop_assert!(r.distance <= q.distance(p) + 1e-9);
        }
    }

    #[test]
    fn surface_residual_is_normal_or_on_boundary(s in surface(), p in v3(15.0)) {
        let r = s.closest_point(p, &tol());
        let (du, dv) = s.domain();
        let d = s.derivs(r.u, r.v);
        let diff = r.point - p;
        if diff.length() > 1e-9 {
            let n = diff.normalize();
            for (first, t, range, x, periodic) in [
                (true, d.du, du, r.u, s.is_periodic_u()),
                (false, d.dv, dv, r.v, s.is_periodic_v()),
            ] {
                let edge = !periodic && (x == range.lo || x == range.hi);
                // Degree-one directions have creases at their knots.
                let crease = matches!(&s, Surface::Nurbs(n)
                    if (first && n.degrees().0 == 1 && n.knots_u().iter().any(|k| (k - x).abs() < 1e-9))
                        || (!first && n.degrees().1 == 1 && n.knots_v().iter().any(|k| (k - x).abs() < 1e-9)));
                if !edge && !crease && t.length() > 1e-9 {
                    prop_assert!(n.dot(t.normalize()).abs() < 1e-6, "{} u={} v={} first={first} d={}", n.dot(t.normalize()), r.u, r.v, r.distance);
                }
            }
        }
        let (a, b) = (finite(du), finite(dv));
        for i in 0..=40 {
            for j in 0..=40 {
                let q = s.eval(a.lerp(f64::from(i) / 40.0), b.lerp(f64::from(j) / 40.0));
                prop_assert!(r.distance <= q.distance(p) + 1e-9);
            }
        }
    }

    #[test]
    fn param_of_inverts_eval(c in prop_oneof![curve3(), Just(()).prop_flat_map(|()| curve3())],
                             x in 0.0..1.0f64) {
        // Random NURBS may self-intersect, so compare points there.
        let t = pick(c.domain(), x);
        let got = c.param_of(c.eval(t), &tol()).unwrap();
        if matches!(c, Curve3::Nurbs(_)) {
            close(c.eval(got), c.eval(t), 1e-5);
        } else {
            prop_assert!(periodic_diff(got, t, c.period()) < 1e-8, "{got} {t}");
        }
    }

    #[test]
    fn param_of_inverts_eval_on_simple_nurbs(z in prop::collection::vec(-2.0..2.0f64, 8), x in 0.0..1.0f64) {
        // Increasing x coordinates: no self-intersection.
        let pts = z.iter().enumerate().map(|(i, &y)| DVec3::new(i as f64 * 2.0, y, -y)).collect();
        let c = NurbsCurve3::new(3, clamped(3, &[1.0; 5]), pts, None).unwrap();
        let t = c.domain().lerp(x);
        let got = c.param_of(c.eval(t), &tol()).unwrap();
        prop_assert!((got - t).abs() < 1e-8, "{got} {t}");
    }

    #[test]
    fn surface_param_of_inverts_eval(s in surface(), x in 0.01..0.99f64, y in 0.01..0.99f64) {
        let (du, dv) = s.domain();
        let (u, v) = (pick(du, x), pick(dv, y));
        let (a, b) = s.param_of(s.eval(u, v), &tol()).unwrap();
        prop_assert!(periodic_diff(a, u, s.period_u()) < 1e-6, "u {a} {u}");
        prop_assert!(periodic_diff(b, v, s.period_v()) < 1e-6, "v {b} {v}");
    }
}

#[test]
fn zero_end_speed_does_not_stop_the_search() {
    // The last two control points coincide, so the derivative vanishes there.
    let c = NurbsCurve2::new(
        2,
        vec![0.0, 0.0, 0.0, 0.2, 0.2, 0.2],
        vec![
            DVec2::new(-2.5, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 0.0),
        ],
        Some(vec![2.9, 1.0, 1.0]),
    )
    .unwrap();
    let r = c.closest_point(DVec2::new(9.9356, 0.0), &tol());
    assert!(r.distance < 1e-9, "{}", r.distance);
}

#[test]
fn collapsed_span_does_not_crowd_out_the_minimum() {
    let c = NurbsCurve2::new(
        1,
        vec![0.0, 0.0, 0.2, 0.9, 0.9],
        vec![DVec2::ZERO, DVec2::new(7.5, 5.0), DVec2::new(7.5, 5.0)],
        Some(vec![1.0, 0.3, 1.0]),
    )
    .unwrap();
    let q = DVec2::new(7.5, 4.948);
    let along = DVec2::new(7.5, 5.0).normalize();
    let exact = along.perp_dot(q).abs();
    let r = c.closest_point(q, &tol());
    assert!((r.distance - exact).abs() < 1e-9, "{} {exact}", r.distance);
}

#[test]
fn surface_minimum_on_an_edge_between_samples() {
    let v = DVec3::new;
    let s = NurbsSurface::new(
        (1, 2),
        vec![0.0, 0.0, 0.3, 0.3],
        vec![0.0, 0.0, 0.0, 0.3, 0.3, 0.3],
        vec![
            v(1.0, 1.0, 0.0),
            v(0.0, 3.0, 1.0),
            v(0.0, 7.0, 0.0),
            v(2.0, 1.0, 1.0),
            v(3.0, 3.0, 0.0),
            v(3.0, 6.0, 0.0),
        ],
        Some(vec![
            1.5903303376806943,
            1.0,
            2.0014878820997226,
            2.3463094675206935,
            1.9292325347915944,
            1.0,
        ]),
    )
    .unwrap();
    let q = v(-1.5881085697875936, -1.4845232642823933, 2.6904264877793107);
    let r = s.closest_point(q, &tol());
    assert!(r.distance < 4.48379, "{}", r.distance);
    assert_eq!(r.v, 0.0);
}
