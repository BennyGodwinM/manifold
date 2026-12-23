//! Surface evaluation, normals, areas, boxes and iso curves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use mf_geom::*;
use mf_math::{Aabb3, DVec3, Frame};
use proptest::prelude::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn sphere(r: f64) -> Sphere {
    Sphere::new(Frame::world(), r).unwrap()
}

fn full(s: &impl ParamSurface) -> (mf_math::Interval, mf_math::Interval) {
    let (u, v) = s.domain();
    (finite(u), finite(v))
}

#[test]
fn sphere_area() {
    let s = sphere(3.0);
    let (u, v) = s.domain();
    let a = s.area(u, v, &tol()).unwrap();
    assert!((a - 36.0 * PI).abs() < 1e-8, "{a}");
}

#[test]
fn torus_area() {
    let t = Torus::new(some_frame(), 5.0, 1.5).unwrap();
    let (u, v) = t.domain();
    let a = t.area(u, v, &tol()).unwrap();
    assert!((a - 4.0 * PI * PI * 7.5).abs() < 1e-8, "{a}");
}

#[test]
fn cylinder_lateral_area() {
    let c = Cylinder::new(some_frame(), 2.0).unwrap();
    let a = c.area(c.domain().0, iv(1.0, 6.0), &tol()).unwrap();
    assert!((a - 20.0 * PI).abs() < 1e-9);
}

#[test]
fn cone_lateral_area() {
    let alpha: f64 = 0.4;
    let c = Cone::new(some_frame(), 0.0, alpha).unwrap();
    let h = 3.0;
    let a = c.area(c.domain().0, iv(0.0, h), &tol()).unwrap();
    let r = h * alpha.tan();
    assert!((a - PI * r * r.hypot(h)).abs() < 1e-8);
}

#[test]
fn plane_area_and_normal() {
    let p = Plane::new(some_frame());
    assert!((p.area(iv(0.0, 2.0), iv(-1.0, 4.0), &tol()).unwrap() - 10.0).abs() < 1e-12);
    close(p.normal(3.0, 4.0), some_frame().z, 0.0);
}

#[test]
fn nurbs_sphere_area() {
    let s = sphere(2.0);
    let n = s.to_nurbs(s.domain().0, s.domain().1).unwrap();
    let (u, v) = n.domain();
    let a = n.area(u, v, &tol()).unwrap();
    assert!((a - 16.0 * PI).abs() < 1e-5, "{a}");
}

#[test]
fn sphere_normals_are_outward_everywhere() {
    let s = sphere(4.0);
    for i in 0..=12 {
        for j in 0..=8 {
            let u = TAU * f64::from(i) / 12.0;
            let v = -FRAC_PI_2 + PI * f64::from(j) / 8.0;
            close(s.normal(u, v), s.eval(u, v) / 4.0, 1e-14);
        }
    }
    close(s.normal(1.0, FRAC_PI_2), DVec3::Z, 1e-14);
    close(s.normal(1.0, -FRAC_PI_2), -DVec3::Z, 1e-14);
}

#[test]
fn nurbs_sphere_pole_normal_is_outward() {
    let s = sphere(4.0);
    let n = s.to_nurbs(s.domain().0, s.domain().1).unwrap();
    for u in [0.0, 1.0, 4.0] {
        close(n.normal(u, FRAC_PI_2), DVec3::Z, 1e-6);
        close(n.normal(u, -FRAC_PI_2), -DVec3::Z, 1e-6);
    }
}

#[test]
fn cylinder_normals_point_away_from_axis() {
    let c = Cylinder::new(Frame::world(), 2.0).unwrap();
    for i in 0..8 {
        let u = f64::from(i);
        let p = c.eval(u, 3.0);
        close(c.normal(u, 3.0), DVec3::new(p.x, p.y, 0.0) / 2.0, 1e-14);
    }
}

#[test]
fn cone_apex() {
    let c = Cone::new(Frame::world(), 1.0, PI / 4.0).unwrap();
    assert!((c.apex_v() + 1.0).abs() < 1e-15);
    assert!((c.domain().1.lo - c.apex_v()).abs() == 0.0);
    close(c.eval(2.0, c.apex_v()), DVec3::new(0.0, 0.0, -1.0), 1e-15);
    let n = c.normal(0.0, c.apex_v());
    close(n, DVec3::new(1.0, 0.0, -1.0).normalize(), 1e-15);
    assert!(c.iso_curve_u(c.apex_v()).is_err());
}

#[test]
fn narrowing_cone_domain_ends_at_apex() {
    let c = Cone::new(Frame::world(), 1.0, -PI / 4.0).unwrap();
    assert!((c.domain().1.hi - 1.0).abs() < 1e-15);
    let r = c.closest_point(DVec3::new(0.0, 0.0, 5.0), &tol());
    close(r.point, DVec3::Z, 1e-12);
}

#[test]
fn torus_normal_points_out_of_tube() {
    let t = Torus::new(Frame::world(), 5.0, 1.0).unwrap();
    close(t.normal(0.0, 0.0), DVec3::X, 1e-15);
    close(t.normal(0.0, PI), -DVec3::X, 1e-15);
    close(t.normal(0.0, FRAC_PI_2), DVec3::Z, 1e-15);
}

#[test]
fn periodicity_and_closure() {
    let t = tol();
    let torus = Torus::new(Frame::world(), 5.0, 1.0).unwrap();
    assert!(torus.is_periodic_u() && torus.is_periodic_v() && torus.is_closed_v(&t));
    let s = sphere(1.0);
    assert!(s.is_closed_u(&t) && !s.is_closed_v(&t));
    let n = torus.to_nurbs(torus.domain().0, torus.domain().1).unwrap();
    assert!(n.is_closed_u(&t) && n.is_closed_v(&t));
    assert!(!n.is_periodic_u());
    let half = torus.to_nurbs(iv(0.0, PI), torus.domain().1).unwrap();
    assert!(!half.is_closed_u(&t) && half.is_closed_v(&t));
}

#[test]
fn invalid_surfaces_are_refused() {
    let f = Frame::world();
    assert!(Cylinder::new(f, 0.0).is_err());
    assert!(Sphere::new(f, f64::NAN).is_err());
    assert!(Cone::new(f, 1.0, 0.0).is_err());
    assert!(Cone::new(f, -1.0, 0.3).is_err());
    assert!(Cone::new(f, 1.0, FRAC_PI_2).is_err());
    assert!(Torus::new(f, 1.0, 1.0).is_err());
}

#[test]
fn sample_counts_meet_tolerance_on_sphere() {
    let s = sphere(10.0);
    let (u, v) = s.domain();
    let (nu, nv) = s.sample_counts(u, v, 0.01, 0.5);
    let sagitta = |n: usize, sweep: f64| 10.0 * (1.0 - (sweep / n as f64 / 2.0).cos());
    assert!(sagitta(nu, TAU) <= 0.005 && sagitta(nv, PI) <= 0.005);
    assert_eq!(s.sample_counts(u, v, -1.0, 0.5), (1, 1));
    assert_eq!(
        Plane::new(Frame::world()).sample_counts(u, v, 0.1, 0.1),
        (1, 1)
    );
}

#[test]
fn sample_counts_of_nurbs_grow_with_precision() {
    let s = sphere(10.0);
    let n = s.to_nurbs(s.domain().0, s.domain().1).unwrap();
    let (u, v) = n.domain();
    let coarse = n.sample_counts(u, v, 0.5, 1.0);
    let fine = n.sample_counts(u, v, 0.005, 1.0);
    assert!(fine.0 > coarse.0 && fine.1 > coarse.1);
}

#[test]
fn empty_and_unbounded_ranges_are_errors() {
    let c = Cylinder::new(Frame::world(), 1.0).unwrap();
    let (u, v) = c.domain();
    assert!(c.bounding_box(u, v).is_err());
    assert!(c.area(u, v, &tol()).is_err());
    assert!(c.to_nurbs(u, v).is_err());
    assert!(c.bounding_box(u, mf_math::Interval::EMPTY).is_err());
}

fn check_partials(s: &Surface, u: f64, v: f64) {
    let h = 1e-6;
    let d = s.derivs(u, v);
    let (a, b) = (s.derivs(u + h, v), s.derivs(u - h, v));
    let (c, e) = (s.derivs(u, v + h), s.derivs(u, v - h));
    for (fd, exact) in [
        ((a.p - b.p), d.du),
        ((c.p - e.p), d.dv),
        ((a.du - b.du), d.duu),
        ((c.du - e.du), d.duv),
        ((a.dv - b.dv), d.duv),
        ((c.dv - e.dv), d.dvv),
    ] {
        let fd = fd / (2.0 * h);
        assert!(
            fd.distance(exact) < 1e-4 * (1.0 + exact.length()),
            "{fd:?} vs {exact:?}"
        );
    }
}

fn inside(s: &Surface, x: f64, y: f64) -> (f64, f64) {
    let (u, v) = full(s);
    (u.lerp(0.001 + 0.998 * x), v.lerp(0.001 + 0.998 * y))
}

proptest! {
    #[test]
    fn partials_match_finite_differences(s in surface(), x in 0.0..1.0f64, y in 0.0..1.0f64) {
        let (u, v) = inside(&s, x, y);
        let smooth = |b: &[f64], t: f64| b.iter().all(|k| (k - t).abs() > 1e-5);
        let (du, dv) = full(&s);
        if smooth(&s.breaks_u(du), u) && smooth(&s.breaks_v(dv), v) {
            check_partials(&s, u, v);
        }
    }

    #[test]
    fn normal_is_unit_cross_product(s in surface(), x in 0.0..1.0f64, y in 0.0..1.0f64) {
        let (u, v) = inside(&s, x, y);
        let d = s.derivs(u, v);
        let n = s.normal(u, v);
        prop_assert!((n.length() - 1.0).abs() < 1e-12);
        close(n, d.du.cross(d.dv).normalize(), 1e-9);
    }

    #[test]
    fn boxes_hold_the_patch(s in surface(), a in 0.0..1.0f64, b in 0.0..1.0f64,
                            c in 0.0..1.0f64, d in 0.0..1.0f64) {
        let (du, dv) = full(&s);
        let u = iv(du.lerp(a), du.lerp(b));
        let v = iv(dv.lerp(c), dv.lerp(d));
        prop_assume!(u.length() > 1e-3 && v.length() > 1e-3);
        let bb = s.bounding_box(u, v).unwrap().inflate(1e-9);
        for i in 0..=16 {
            for j in 0..=16 {
                let p = s.eval(u.lerp(f64::from(i) / 16.0), v.lerp(f64::from(j) / 16.0));
                prop_assert!(bb.contains(p), "{p:?} {bb:?}");
            }
        }
    }

    #[test]
    fn analytic_boxes_are_tight(f in frame(), a in 0.0..TAU, span in 0.3..TAU, v0 in -1.4..0.0f64) {
        let shapes = [
            Surface::Sphere(Sphere::new(f, 2.0).unwrap()),
            Surface::Torus(Torus::new(f, 4.0, 1.0).unwrap()),
        ];
        for s in shapes {
            let (u, v) = (iv(a, a + span), iv(v0, v0 + 1.3));
            let dense = Aabb3::from_points((0..=300).flat_map(|i| {
                let s = &s;
                (0..=300).map(move |j| {
                    s.eval(u.lerp(f64::from(i) / 300.0), v.lerp(f64::from(j) / 300.0))
                })
            }));
            let bb = s.bounding_box(u, v).unwrap();
            close(bb.min, dense.min, 2e-3);
            close(bb.max, dense.max, 2e-3);
        }
    }

    #[test]
    fn iso_curves_lie_on_the_surface(s in surface(), x in 0.0..1.0f64, y in 0.0..1.0f64) {
        let (u, v) = inside(&s, x, y);
        let cu = s.iso_curve_u(v).unwrap();
        close(cu.eval(u), s.eval(u, v), 1e-9);
        let cv = s.iso_curve_v(u).unwrap();
        let t = match &s {
            Surface::Cone(c) => c.iso_v_param(v),
            _ => v,
        };
        close(cv.eval(t), s.eval(u, v), 1e-9);
    }
}

#[test]
fn nurbs_iso_curves_are_exact() {
    let s = sphere(2.0);
    let n = s.to_nurbs(iv(0.0, PI), iv(-1.0, 1.0)).unwrap();
    let (u, v) = n.domain();
    let c = n.iso_curve_u(v.lerp(0.3)).unwrap();
    let d = n.iso_curve_v(u.lerp(0.7)).unwrap();
    close(
        c.eval(u.lerp(0.45)),
        n.eval(u.lerp(0.45), v.lerp(0.3)),
        1e-13,
    );
    close(d.eval(v.lerp(0.9)), n.eval(u.lerp(0.7), v.lerp(0.9)), 1e-13);
}

#[test]
fn enum_forwards_to_the_types() {
    let inner = Torus::new(some_frame(), 3.0, 1.0).unwrap();
    let s = Surface::Torus(inner);
    assert_eq!(s.eval(1.0, 2.0), inner.eval(1.0, 2.0));
    assert_eq!(s.normal(1.0, 2.0), inner.normal(1.0, 2.0));
    assert_eq!(s.period_v(), Some(TAU));
    assert_eq!(s.domain(), inner.domain());
}
