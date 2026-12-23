//! NURBS editing, interpolation, conversion and validation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use mf_geom::surface::nurbs::Direction;
use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame};
use proptest::prelude::*;
use std::f64::consts::TAU;

fn same_shape(a: &NurbsCurve3, b: &NurbsCurve3) {
    let d = b.domain();
    for i in 0..=100 {
        let t = d.lerp(f64::from(i) / 100.0);
        close(a.eval(t), b.eval(t), 1e-7);
    }
}

fn same_patch(a: &NurbsSurface, b: &NurbsSurface) {
    let (u, v) = b.domain();
    for i in 0..=12 {
        for j in 0..=12 {
            let (s, t) = (u.lerp(f64::from(i) / 12.0), v.lerp(f64::from(j) / 12.0));
            close(a.eval(s, t), b.eval(s, t), 1e-7);
        }
    }
}

fn line_pts() -> Vec<DVec3> {
    vec![DVec3::ZERO, DVec3::X, DVec3::Y]
}

#[test]
fn constructor_validation() {
    let bad = |p, k: &[f64], n: usize, w: Option<Vec<f64>>| {
        NurbsCurve3::new(p, k.to_vec(), vec![DVec3::ZERO; n], w).is_err()
    };
    assert!(bad(0, &[0.0, 1.0], 1, None));
    assert!(bad(2, &[0.0, 0.0, 1.0, 1.0], 2, None));
    assert!(bad(1, &[0.0, 0.0, 1.0], 2, None));
    assert!(bad(1, &[0.0, 0.0, 0.0, 0.0], 2, None));
    assert!(bad(1, &[0.0, 1.0, 2.0, 3.0], 2, None));
    assert!(bad(1, &[0.0, 0.0, 1.0, 0.5], 2, None));
    assert!(bad(1, &[0.0, 0.0, f64::NAN, 1.0], 2, None));
    assert!(bad(1, &[0.0, 0.0, 0.0, 1.0, 1.0], 3, None));
    assert!(bad(1, &[0.0, 0.0, 1.0, 1.0], 2, Some(vec![1.0])));
    assert!(bad(1, &[0.0, 0.0, 1.0, 1.0], 2, Some(vec![1.0, 0.0])));
    assert!(bad(1, &[0.0, 0.0, 0.5, 0.5, 1.0, 1.0], 4, None));
    assert!(bad(26, &[0.0; 54], 27, None));
    assert!(!bad(1, &[0.0, 0.0, 0.5, 1.0, 1.0], 3, None));
}

#[test]
fn surface_constructor_validation() {
    let k = vec![0.0, 0.0, 1.0, 1.0];
    let ok = NurbsSurface::new((1, 1), k.clone(), k.clone(), vec![DVec3::ZERO; 4], None);
    assert!(ok.is_ok());
    assert!(NurbsSurface::new((1, 1), k.clone(), k.clone(), vec![DVec3::ZERO; 3], None).is_err());
    assert!(NurbsSurface::new((1, 1), vec![], k, vec![], None).is_err());
}

#[test]
fn editing_rejects_bad_arguments() {
    let c = NurbsCurve3::interpolate(&line_pts(), 2, &tol()).unwrap();
    assert!(c.split_at(0.0).is_err());
    assert!(c.insert_knot(1.0, 1).is_err());
    assert!(c.refine_knots(&[2.0]).is_err());
    assert!(c.elevate_degree(100).is_err());
    assert!(c.sub_curve(iv(3.0, 4.0)).is_err());
}

#[test]
fn insertion_is_limited_to_the_degree() {
    let c = NurbsCurve3::interpolate(&line_pts(), 2, &tol()).unwrap();
    let r = c.insert_knot(0.3, 10).unwrap();
    assert_eq!(r.knots().iter().filter(|&&k| k == 0.3).count(), 2);
    same_shape(&r, &c);
}

#[test]
fn elevation_keeps_continuity_multiplicity() {
    let c = NurbsCurve3::new(
        2,
        vec![0.0, 0.0, 0.0, 0.4, 0.7, 0.7, 1.0, 1.0, 1.0],
        vec![
            DVec3::ZERO,
            DVec3::X,
            DVec3::Y,
            DVec3::Z,
            DVec3::ONE,
            DVec3::X * 3.0,
        ],
        None,
    )
    .unwrap();
    let e = c.elevate_degree(2).unwrap();
    assert_eq!(e.degree(), 4);
    let count = |x| e.knots().iter().filter(|&&k| k == x).count();
    assert_eq!((count(0.4), count(0.7)), (3, 4));
    same_shape(&e, &c);
}

#[test]
fn interpolation_errors() {
    let t = tol();
    assert!(NurbsCurve3::interpolate(&line_pts(), 3, &t).is_err());
    assert!(NurbsCurve3::interpolate(&line_pts(), 0, &t).is_err());
    assert!(NurbsCurve3::interpolate(&[DVec3::X, DVec3::X], 1, &t).is_err());
    assert!(NurbsCurve3::interpolate(&[DVec3::X, DVec3::NAN], 1, &t).is_err());
}

#[test]
fn large_interpolation_is_banded() {
    let pts: Vec<DVec2> = (0..5000)
        .map(|i| DVec2::new(f64::from(i), f64::from(i % 7)))
        .collect();
    let c = NurbsCurve2::interpolate(&pts, 3, &tol()).unwrap();
    assert_eq!(c.points().len(), 5000);
    assert!(c.param_of(pts[2500], &tol()).is_some());
}

#[test]
fn cylinder_to_nurbs_is_rational_quadratic_by_linear() {
    let c = Cylinder::new(Frame::world(), 2.0).unwrap();
    let n = c.to_nurbs(c.domain().0, iv(0.0, 5.0)).unwrap();
    assert_eq!(n.degrees(), (2, 1));
    assert_eq!(n.counts(), (9, 2));
    assert!(n.weights().is_some());
}

fn curve_nurbs_matches(c: &Curve3, lo: f64, hi: f64, x: f64) {
    let n = c.to_nurbs(iv(lo, hi)).unwrap();
    let t = lo + (hi - lo) * x;
    let s = match c {
        Curve3::Circle(_) | Curve3::Ellipse(_) => arc_angle_to_param(lo, hi, t),
        _ => t,
    };
    let p = c.eval(t);
    close(n.eval(s), p, 1e-10 * (1.0 + p.length() + 20.0));
}

proptest! {
    #[test]
    fn analytic_curve_to_nurbs_matches(c in curve3(), lo in -3.0..3.0f64, span in 0.01..TAU,
                                       x in 0.0..1.0f64) {
        if !matches!(c, Curve3::Nurbs(_)) {
            curve_nurbs_matches(&c, lo, lo + span, x);
        }
    }

    #[test]
    fn analytic_curve2_to_nurbs_matches(c in curve2(), lo in -3.0..3.0f64, span in 0.01..TAU,
                                        x in 0.0..1.0f64) {
        if !matches!(c, Curve2::Nurbs(_)) {
            let n = c.to_nurbs(iv(lo, lo + span)).unwrap();
            let t = lo + span * x;
            let s = match c {
                Curve2::Line(_) => t,
                _ => arc_angle_to_param(lo, lo + span, t),
            };
            prop_assert!((n.eval(s) - c.eval(t)).length() < 1e-10 * 50.0);
        }
    }

    #[test]
    fn analytic_surface_to_nurbs_matches(s in surface(), lo in -3.0..3.0f64, span in 0.1..TAU,
                                         x in 0.0..1.0f64, y in 0.0..1.0f64) {
        let (u, v) = match &s {
            Surface::Nurbs(_) => return Ok(()),
            Surface::Plane(_) => (iv(lo, lo + span), iv(-2.0, 3.0)),
            Surface::Cylinder(_) | Surface::Cone(_) => (iv(lo, lo + span), iv(0.0, 3.0)),
            Surface::Sphere(_) => (iv(lo, lo + span), iv(-1.5, 1.2)),
            Surface::Torus(_) => (iv(lo, lo + span), iv(lo, lo + span)),
        };
        // Cone patches must stay on one nappe.
        let v = match &s {
            Surface::Cone(c) if c.half_angle() < 0.0 => {
                let top = c.apex_v().min(0.0);
                iv(top - 3.0, top)
            }
            _ => v,
        };
        let n = s.to_nurbs(u, v).unwrap();
        let (a, b) = (u.lerp(x), v.lerp(y));
        let na = if matches!(s, Surface::Plane(_)) { a } else { arc_angle_to_param(u.lo, u.hi, a) };
        let nb = if matches!(s, Surface::Sphere(_) | Surface::Torus(_)) {
            arc_angle_to_param(v.lo, v.hi, b)
        } else {
            b
        };
        let p = s.eval(a, b);
        close(n.eval(na, nb), p, 1e-10 * (1.0 + p.length() + 20.0));
    }

    #[test]
    fn knot_insertion_preserves_shape(c in nurbs3(), x in 0.01..0.99f64, times in 1usize..4) {
        same_shape(&c.insert_knot(c.domain().lerp(x), times).unwrap(), &c);
    }

    #[test]
    fn refinement_preserves_shape(c in nurbs3(), xs in prop::collection::vec(0.01..0.99f64, 1..8)) {
        let new: Vec<f64> = xs.iter().map(|&x| c.domain().lerp(x)).collect();
        same_shape(&c.refine_knots(&new).unwrap(), &c);
    }

    #[test]
    fn elevation_preserves_shape(c in nurbs3(), by in 1usize..4) {
        let e = c.elevate_degree(by).unwrap();
        prop_assert_eq!(e.degree(), c.degree() + by);
        same_shape(&e, &c);
    }

    #[test]
    fn split_preserves_shape(c in nurbs3(), x in 0.01..0.99f64) {
        let u = c.domain().lerp(x);
        let (a, b) = c.split_at(u).unwrap();
        prop_assert_eq!(a.domain().hi, u);
        prop_assert_eq!(b.domain().lo, u);
        same_shape(&c, &a);
        same_shape(&c, &b);
        close(a.points()[a.points().len() - 1], b.points()[0], 0.0);
    }

    #[test]
    fn bezier_decomposition_preserves_shape(c in nurbs3()) {
        let parts = c.bezier_segments();
        prop_assert_eq!(parts.len() + 1, c.knots().len() - 2 * c.degree());
        for s in &parts {
            prop_assert_eq!(s.points().len(), c.degree() + 1);
            same_shape(&c, s);
        }
    }

    #[test]
    fn interpolation_passes_through_points(pts in prop::collection::vec(v3(10.0), 6..20),
                                           p in 1usize..=5) {
        prop_assume!(pts.windows(2).all(|w| w[0].distance(w[1]) > 0.5));
        let c = NurbsCurve3::interpolate(&pts, p, &tol()).unwrap();
        let mut total = 0.0;
        let mut at = vec![0.0];
        for w in pts.windows(2) {
            total += w[0].distance(w[1]);
            at.push(total);
        }
        for (q, s) in pts.iter().zip(at) {
            close(c.eval(s / total), *q, 1e-6);
        }
    }

    #[test]
    fn surface_edits_preserve_shape(s in nurbs_surface(), x in 0.05..0.95f64, by in 1usize..3) {
        let (u, v) = s.domain();
        for (d, range) in [(Direction::U, u), (Direction::V, v)] {
            let k = range.lerp(x);
            same_patch(&s.refine_knots(d, &[k, k]).unwrap(), &s);
            same_patch(&s.elevate_degree(d, by).unwrap(), &s);
            let (a, b) = s.split_at(d, k).unwrap();
            same_patch(&s, &a);
            same_patch(&s, &b);
        }
        for patch in s.bezier_patches() {
            same_patch(&s, &patch);
        }
    }

    #[test]
    fn reversed_u_mirrors_the_parameter(s in nurbs_surface(), x in 0.0..1.0f64, y in 0.0..1.0f64) {
        let (u, v) = s.domain();
        let r = s.reversed_u();
        close(r.eval(u.lo + u.hi - u.lerp(x), v.lerp(y)), s.eval(u.lerp(x), v.lerp(y)), 1e-9);
    }
}

#[test]
fn bezier_patch_count_and_sub_patch() {
    let k = vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0];
    let pts = (0..16)
        .map(|i| DVec3::new(f64::from(i / 4), f64::from(i % 4), f64::from(i % 3)))
        .collect();
    let s = NurbsSurface::new((2, 2), k.clone(), k, pts, None).unwrap();
    assert_eq!(s.bezier_patches().len(), 4);
    let sub = s.sub_patch(iv(0.2, 0.8), iv(0.5, 2.0)).unwrap();
    assert_eq!(sub.domain(), (iv(0.2, 0.8), iv(0.5, 1.0)));
    same_patch(&s, &sub);
    assert!(s.sub_patch(iv(2.0, 3.0), iv(0.0, 1.0)).is_err());
}

#[test]
fn nurbs_bounding_box_uses_the_sub_curve_hull() {
    let c = NurbsCurve3::interpolate(&[DVec3::ZERO, DVec3::X, DVec3::X * 2.0], 1, &tol()).unwrap();
    let b = c.bounding_box(iv(0.0, 0.25)).unwrap();
    close(b.max, DVec3::X * 0.5, 1e-15);
    let point = c.bounding_box(iv(0.5, 0.5)).unwrap();
    close(point.min, DVec3::X, 1e-15);
    assert!(c.bounding_box(iv(2.0, 3.0)).is_err());
}
