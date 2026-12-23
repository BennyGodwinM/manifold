//! Evaluation, derivatives, measurement and conventions of curves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame};
use proptest::prelude::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn world_circle(r: f64) -> Circle3 {
    Circle3::new(Frame::world(), r).unwrap()
}

/// Perimeter from the arithmetic-geometric mean (converges to machine precision).
fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let (mut x, mut y) = (a, b);
    let mut sum = a * a - (a * a - b * b) / 2.0;
    let mut weight = 0.5;
    for _ in 0..30 {
        let c = (x - y) / 2.0;
        (x, y) = ((x + y) / 2.0, (x * y).sqrt());
        weight *= 2.0;
        sum -= weight * c * c;
    }
    TAU * sum / x
}

#[test]
fn line_is_parametrised_by_distance() {
    let l = Line3::through(DVec3::ZERO, DVec3::new(3.0, 4.0, 0.0)).unwrap();
    close(l.eval(5.0), DVec3::new(3.0, 4.0, 0.0), 1e-14);
    assert_eq!(l.length(iv(-2.0, 3.0), &tol()).unwrap(), 5.0);
    assert_eq!(l.param_at_length(1.0, -4.0, &tol()).unwrap(), -3.0);
    assert!(!l.is_closed(&tol()) && !l.is_periodic());
    assert_eq!(l.curvature(1.0), Some(0.0));
}

#[test]
fn circle_conventions() {
    let c = world_circle(2.0);
    close(c.eval(0.0), DVec3::new(2.0, 0.0, 0.0), 1e-14);
    close(c.eval(FRAC_PI_2), DVec3::new(0.0, 2.0, 0.0), 1e-14);
    close(c.tangent(0.0), DVec3::Y, 1e-14);
    assert!(c.is_closed(&tol()) && c.period() == Some(TAU));
}

#[test]
fn circle_length_and_curvature() {
    let c = world_circle(3.0);
    let len = c.length(c.domain(), &tol()).unwrap();
    assert!((len - 6.0 * PI).abs() < 1e-12);
    for t in [0.0, 1.0, 4.0] {
        assert!((c.curvature(t).unwrap() - 1.0 / 3.0).abs() < 1e-15);
    }
    assert!((c.param_at_length(1.0, 3.0, &tol()).unwrap() - 2.0).abs() < 1e-15);
}

#[test]
fn ellipse_perimeter_matches_agm() {
    for (a, b) in [(2.0, 1.0), (10.0, 0.5), (5.0, 5.0), (100.0, 99.0)] {
        let e = Ellipse3::new(some_frame(), a, b).unwrap();
        let len = e.length(e.domain(), &Tol_fine()).unwrap();
        let exact = ellipse_perimeter(a, b);
        assert!((len - exact).abs() < 1e-9 * exact, "{a} {b}: {len} {exact}");
    }
}

#[allow(non_snake_case)]
fn Tol_fine() -> mf_math::Tol {
    mf_math::Tol::new(1e-10, 1e-11)
}

#[test]
fn ellipse_curvature_at_vertices() {
    let e = Ellipse2::new(DVec2::ZERO, DVec2::X, 4.0, 2.0, false).unwrap();
    assert!((e.curvature(0.0).unwrap() - 1.0).abs() < 1e-14);
    assert!((e.curvature(FRAC_PI_2).unwrap() - 0.125).abs() < 1e-14);
}

#[test]
fn clockwise_has_negative_curvature() {
    let c = Circle2::new(DVec2::ZERO, DVec2::X, 2.0, true).unwrap();
    assert!((c.curvature(0.3).unwrap() + 0.5).abs() < 1e-15);
    assert!((c.eval(FRAC_PI_2) - DVec2::new(0.0, -2.0)).length() < 1e-14);
    assert!(c.reversed().curvature(0.3).unwrap() > 0.0);
}

/// Cubic interpolant of a helix, against the closed-form helix length.
#[test]
fn helix_like_nurbs_length() {
    let (r, h, turns) = (5.0, 2.0 / TAU, 3.0);
    let pts: Vec<DVec3> = (0..=600)
        .map(|i| {
            let a = turns * TAU * f64::from(i) / 600.0;
            DVec3::new(r * a.cos(), r * a.sin(), h * a)
        })
        .collect();
    let c = NurbsCurve3::interpolate(&pts, 3, &tol()).unwrap();
    let len = c.length(c.domain(), &tol()).unwrap();
    let exact = turns * TAU * (r * r + h * h).sqrt();
    assert!((len - exact).abs() < 1e-6 * exact, "{len} {exact}");
}

#[test]
fn parabola_length_reference() {
    // y = x^2 for x in [0, 1] as a quadratic Bezier.
    let c = NurbsCurve2::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![DVec2::ZERO, DVec2::new(0.5, 0.0), DVec2::new(1.0, 1.0)],
        None,
    )
    .unwrap();
    let exact = 5.0_f64.sqrt() / 2.0 + (2.0 + 5.0_f64.sqrt()).ln() / 4.0;
    let len = c.length(c.domain(), &tol()).unwrap();
    assert!((len - exact).abs() < 1e-9);
}

#[test]
fn param_at_length_past_the_end_fails() {
    let c = NurbsCurve3::interpolate(&[DVec3::ZERO, DVec3::X], 1, &tol()).unwrap();
    assert!(matches!(
        c.param_at_length(0.0, 2.0, &tol()),
        Err(GeomError::LengthOutOfRange(_))
    ));
    assert!((c.param_at_length(1.0, -0.25, &tol()).unwrap() - 0.75).abs() < 1e-9);
}

#[test]
fn param_at_length_wraps_many_turns() {
    let e = Ellipse3::new(Frame::world(), 3.0, 1.0).unwrap();
    let turn = ellipse_perimeter(3.0, 1.0);
    let t = e.param_at_length(0.5, 2.0 * turn, &tol()).unwrap();
    assert!((t - 0.5 - 2.0 * TAU).abs() < 1e-5);
}

#[test]
fn cusp_tangent_uses_higher_derivative() {
    let c = NurbsCurve3::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![DVec3::ZERO, DVec3::ZERO, DVec3::X],
        None,
    )
    .unwrap();
    close(c.tangent(0.0), DVec3::X, 1e-15);
    assert_eq!(c.curvature(0.0), None);
}

#[test]
fn nurbs_parameters_clamp_to_domain() {
    let c = NurbsCurve3::interpolate(&[DVec3::ZERO, DVec3::X], 1, &tol()).unwrap();
    assert_eq!(c.eval(-5.0), DVec3::ZERO);
    assert_eq!(c.eval(5.0), DVec3::X);
}

#[test]
fn line_bounding_box_needs_finite_range() {
    let l = Line3::new(DVec3::ZERO, DVec3::X).unwrap();
    assert_eq!(l.bounding_box(l.domain()), Err(GeomError::UnboundedRange));
    assert!(l.to_nurbs(l.domain()).is_err());
}

#[test]
fn circle_box_is_tight() {
    let c = world_circle(2.0);
    let b = c.bounding_box(iv(0.0, FRAC_PI_2)).unwrap();
    close(b.min, DVec3::ZERO, 1e-14);
    close(b.max, DVec3::new(2.0, 2.0, 0.0), 1e-14);
    let full = c.bounding_box(c.domain()).unwrap();
    close(full.min, DVec3::new(-2.0, -2.0, 0.0), 1e-14);
}

#[test]
fn rational_nurbs_full_circle_has_constant_radius() {
    let f = some_frame();
    let c = Circle3::new(f, 7.0).unwrap();
    let n = c.to_nurbs(c.domain()).unwrap();
    assert!(n.weights().is_some() && n.is_closed(&tol()));
    for i in 0..=2000 {
        let p = n.eval(TAU * f64::from(i) / 2000.0);
        assert!((p.distance(f.origin) - 7.0).abs() < 1e-12);
        assert!((p - f.origin).dot(f.z).abs() < 1e-12);
    }
    let len = n.length(n.domain(), &tol()).unwrap();
    assert!((len - 14.0 * PI).abs() < 1e-8);
}

#[test]
fn arc_parameter_mapping_round_trips() {
    for i in 0..=100 {
        let a = 0.3 + 5.0 * f64::from(i) / 100.0;
        let s = arc_angle_to_param(0.3, 5.3, a);
        assert!((arc_param_to_angle(0.3, 5.3, s) - a).abs() < 1e-12);
    }
}

#[test]
fn arcs_longer_than_two_turns_are_refused() {
    let c = world_circle(1.0);
    assert!(c.to_nurbs(iv(0.0, 100.0)).is_err());
    assert!(c.to_nurbs(iv(1.0, 1.0)).is_err());
}

fn check_derivatives<C: ParamCurve>(c: &C, t: f64, h: f64, coords: fn(C::Pt) -> [f64; 3]) {
    let d = c.derivs(t);
    let hi = c.derivs(t + h);
    let lo = c.derivs(t - h);
    for k in 0..3 {
        let (a, b) = (coords(hi[k]), coords(lo[k]));
        let exact = coords(d[k + 1]);
        let scale = 1.0 + exact.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        for i in 0..3 {
            let fd = (a[i] - b[i]) / (2.0 * h);
            assert!(
                (fd - exact[i]).abs() < 1e-4 * scale,
                "order {} at {t}: {fd} vs {}",
                k + 1,
                exact[i]
            );
        }
    }
}

/// A parameter whose finite-difference stencil stays within one knot span.
fn smooth_param<C: ParamCurve>(c: &C, x: f64, h: f64) -> Option<f64> {
    let d = finite(c.domain());
    let t = d.lo + h * 2.0 + (d.length() - 4.0 * h) * x;
    let near = c.breaks(d).iter().any(|&k| (t - k).abs() <= 2.0 * h);
    (!near).then_some(t)
}

proptest! {
    #[test]
    fn derivatives3_match_finite_differences(c in curve3(), x in 0.0..1.0f64) {
        if let Some(t) = smooth_param(&c, x, 1e-6) {
            check_derivatives(&c, t, 1e-6, |p| p.to_array());
        }
    }

    #[test]
    fn derivatives2_match_finite_differences(c in curve2(), x in 0.0..1.0f64) {
        if let Some(t) = smooth_param(&c, x, 1e-6) {
            check_derivatives(&c, t, 1e-6, |p| [p.x, p.y, 0.0]);
        }
    }

    #[test]
    fn reversed_traces_the_same_points(c in curve3(), x in 0.0..1.0f64) {
        let t = pick(c.domain(), x);
        let r = c.reversed();
        close(r.eval(c.reversed_param(t)), c.eval(t), 1e-9);
        let a = r.tangent(c.reversed_param(t));
        if let Some(t) = smooth_param(&c, x, 1e-6) {
            close(r.tangent(c.reversed_param(t)), -c.tangent(t), 1e-6);
        }
        prop_assert!(a.is_finite());
    }

    #[test]
    fn bounding_box_holds_samples(c in curve3(), a in 0.0..1.0f64, b in 0.0..1.0f64) {
        let r = iv(pick(c.domain(), a), pick(c.domain(), b));
        let bb = c.bounding_box(r).unwrap().inflate(1e-9);
        for i in 0..=64 {
            prop_assert!(bb.contains(c.eval(r.lerp(f64::from(i) / 64.0))));
        }
    }

    #[test]
    fn conic_boxes_are_tight(f in frame(), a in 0.5..5.0f64, lo in 0.0..TAU, span in 0.1..TAU) {
        let e = Ellipse3::new(f, a, a / 3.0).unwrap();
        let r = iv(lo, lo + span);
        let bb = e.bounding_box(r).unwrap();
        let dense = mf_math::Aabb3::from_points((0..=4000).map(|i| e.eval(r.lerp(f64::from(i) / 4000.0))));
        close(bb.min, dense.min, 1e-4);
        close(bb.max, dense.max, 1e-4);
    }

    #[test]
    fn lengths_are_additive(c in curve3(), a in 0.0..1.0f64, b in 0.0..1.0f64) {
        let d = finite(c.domain());
        let (lo, hi) = (d.lerp(a.min(b)), d.lerp(a.max(b)));
        let m = 0.5 * (lo + hi);
        let t = tol();
        let whole = c.length(iv(lo, hi), &t).unwrap();
        let parts = c.length(iv(lo, m), &t).unwrap() + c.length(iv(m, hi), &t).unwrap();
        prop_assert!((whole - parts).abs() < 1e-4);
    }

    #[test]
    fn param_at_length_inverts_length(c in curve3(), x in 0.0..1.0f64) {
        let d = finite(c.domain());
        let t = d.lerp(x);
        let s = c.length(iv(d.lo, t), &tol()).unwrap();
        let back = c.param_at_length(d.lo, s, &tol()).unwrap();
        close(c.eval(back), c.eval(t), 1e-4);
    }
}

#[test]
fn errors_explain_themselves() {
    let e = Circle3::new(Frame::world(), -1.0);
    assert!(e.is_err_and(|e| e.to_string().contains("radius must be positive")));
    assert!(Ellipse3::new(Frame::world(), 1.0, 2.0).is_err());
    assert!(Line2::new(DVec2::ZERO, DVec2::ZERO).is_err());
    assert!(Line2::new(DVec2::NAN, DVec2::X).is_err());
    assert!(Circle2::new(DVec2::ZERO, DVec2::ZERO, 1.0, false).is_err());
}

#[test]
fn line2_projection_and_nurbs() {
    let l = Line2::through(DVec2::ZERO, DVec2::new(0.0, 2.0)).unwrap();
    let r = l.closest_point(DVec2::new(3.0, 1.0), &tol());
    assert_eq!((r.t, r.distance), (1.0, 3.0));
    let n = l.to_nurbs(iv(1.0, 4.0)).unwrap();
    assert_eq!((n.degree(), n.eval(2.5)), (1, DVec2::new(0.0, 2.5)));
}

#[test]
fn periodic_lengths_work_across_the_seam() {
    let e = Ellipse3::new(Frame::world(), 3.0, 1.0).unwrap();
    let t = tol();
    let across = e.length(iv(5.0, 8.0), &t).unwrap();
    let split = e.length(iv(5.0, TAU), &t).unwrap() + e.length(iv(0.0, 8.0 - TAU), &t).unwrap();
    assert!((across - split).abs() < 1e-4 && across > 2.0);
    let end = e.param_at_length(5.0, across, &t).unwrap();
    assert!((end - 8.0).abs() < 1e-4);
}
