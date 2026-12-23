//! Transforms and serialisation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use mf_geom::*;
use mf_math::{DAffine2, DVec2, DVec3, Frame, Transform};
use proptest::prelude::*;

fn similarity() -> impl Strategy<Value = Transform> {
    (v3(1.0), 0.0..6.0f64, v3(10.0), 0.3..3.0f64, any::<bool>()).prop_filter_map(
        "axis",
        |(axis, a, shift, k, mirror)| {
            let r = Transform::rotation(axis, a).ok()?;
            let m = if mirror { -1.0 } else { 1.0 };
            let s = Transform::scale(DVec3::new(k * m, k, k)).ok()?;
            Some(s.then(&r).then(&Transform::translation(shift)))
        },
    )
}

fn affine() -> impl Strategy<Value = Transform> {
    (similarity(), v3(1.0), 0.0..6.0f64, 0.3..3.0f64, 0.3..3.0f64).prop_filter_map(
        "axis",
        |(base, axis, a, y, z)| {
            let r = Transform::rotation(axis, a).ok()?;
            let s = Transform::scale(DVec3::new(1.0, y, z)).ok()?;
            Some(r.then(&s).then(&base))
        },
    )
}

fn check_curve(c: &Curve3, m: &Transform, x: f64) {
    let out = c.transformed(m, &tol()).unwrap();
    let t = pick(c.domain(), x);
    let t2 = c.transformed_param(t, m, &tol());
    close(out.eval(t2), m.point(c.eval(t)), 1e-7);
}

fn check_surface(s: &Surface, m: &Transform, x: f64, y: f64) {
    let out = s.transformed(m, &tol()).unwrap();
    let (du, dv) = s.domain();
    let (u, v) = (pick(du, 0.01 + 0.98 * x), pick(dv, 0.01 + 0.98 * y));
    let (a, b) = s.transformed_params(m, &tol(), u, v);
    close(out.eval(a, b), m.point(s.eval(u, v)), 1e-7);
    let n = m.normal(s.normal(u, v)).normalize();
    close(out.normal(a, b), n, 1e-7);
}

#[test]
fn similarities_keep_analytic_types() {
    let t = tol();
    let m = Transform::scale(DVec3::splat(2.0)).unwrap();
    let c = Curve3::Circle(Circle3::new(some_frame(), 1.0).unwrap());
    assert!(matches!(c.transformed(&m, &t), Ok(Curve3::Circle(x)) if t.eq_len(x.radius(), 2.0)));
    let s = Surface::Torus(Torus::new(some_frame(), 3.0, 1.0).unwrap());
    assert!(matches!(s.transformed(&m, &t), Ok(Surface::Torus(x)) if t.eq_len(x.major(), 6.0)));
}

#[test]
fn circle_under_non_uniform_scale() {
    let t = tol();
    let c = Curve3::Circle(Circle3::new(Frame::world(), 1.0).unwrap());
    let stretch = Transform::scale(DVec3::new(1.0, 3.0, 1.0)).unwrap();
    match c.transformed(&stretch, &t).unwrap() {
        Curve3::Ellipse(e) => assert!((e.major() - 3.0).abs() < 1e-14 && e.minor() == 1.0),
        other => panic!("{other:?}"),
    }
    let along_axis = Transform::scale(DVec3::new(1.0, 1.0, 5.0)).unwrap();
    assert!(matches!(
        c.transformed(&along_axis, &t),
        Ok(Curve3::Circle(_))
    ));
}

#[test]
fn unbounded_surfaces_refuse_shear() {
    let m = Transform::scale(DVec3::new(1.0, 2.0, 1.0)).unwrap();
    let s = Surface::Cylinder(Cylinder::new(Frame::world(), 1.0).unwrap());
    assert!(matches!(
        s.transformed(&m, &tol()),
        Err(GeomError::NotRepresentable(_))
    ));
    let s = Surface::Sphere(Sphere::new(Frame::world(), 1.0).unwrap());
    assert!(matches!(s.transformed(&m, &tol()), Ok(Surface::Nurbs(_))));
}

#[test]
fn curve2_mirror_keeps_parameters() {
    let m = DAffine2::from_scale(DVec2::new(-1.0, 1.0));
    let c = Curve2::Circle(Circle2::new(DVec2::ONE, DVec2::X, 2.0, false).unwrap());
    let out = c.transformed(&m, &tol()).unwrap();
    assert!((out.eval(1.0) - m.transform_point2(c.eval(1.0))).length() < 1e-14);
    assert!(matches!(out, Curve2::Circle(x) if x.clockwise()));
}

#[test]
fn serde_rejects_invalid_data() {
    let c = Circle3::new(Frame::world(), 1.0).unwrap();
    let json = serde_json::to_string(&c).unwrap();
    let bad = json.replace("\"radius\":1.0", "\"radius\":-1.0");
    assert!(serde_json::from_str::<Circle3>(&bad).is_err());
    let line = r#"{"origin":[0.0,0.0],"direction":[2.0,0.0]}"#;
    assert!(serde_json::from_str::<Line2>(line).is_err());
    let nurbs = r#"{"degree":3,"knots":[0.0,1.0],"points":[],"weights":null}"#;
    assert!(serde_json::from_str::<NurbsCurve3>(nurbs).is_err());
    let surf =
        r#"{"degree_u":99,"degree_v":1,"knots_u":[],"knots_v":[],"points":[],"weights":null}"#;
    assert!(serde_json::from_str::<NurbsSurface>(surf).is_err());
}

fn round_trip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_string(value).unwrap();
    let back: T = serde_json::from_str(&json).unwrap();
    assert_eq!(&serde_json::to_string(&back).unwrap(), &json);
}

proptest! {
    #[test]
    fn curves_follow_similarities(c in curve3(), m in similarity(), x in 0.0..1.0f64) {
        check_curve(&c, &m, x);
    }

    #[test]
    fn curves_follow_affine_maps(c in curve3(), m in affine(), x in 0.0..1.0f64) {
        check_curve(&c, &m, x);
    }

    #[test]
    fn curves2_follow_affine_maps(c in curve2(), a in 0.0..6.0f64, sx in 0.3..3.0f64,
                                  sy in -3.0..-0.3f64, t in v2(5.0), x in 0.0..1.0f64) {
        let m = DAffine2::from_scale_angle_translation(DVec2::new(sx, sy), a, t)
            * DAffine2::from_angle(a * 0.7);
        let out = c.transformed(&m, &tol()).unwrap();
        let s = pick(c.domain(), x);
        let s2 = c.transformed_param(s, &m, &tol());
        prop_assert!((out.eval(s2) - m.transform_point2(c.eval(s))).length() < 1e-7);
    }

    #[test]
    fn surfaces_follow_similarities(s in surface(), m in similarity(), x in 0.0..1.0f64,
                                    y in 0.0..1.0f64) {
        check_surface(&s, &m, x, y);
    }

    #[test]
    fn surfaces_follow_affine_maps(s in surface(), m in affine(), x in 0.0..1.0f64,
                                   y in 0.0..1.0f64) {
        if !matches!(s, Surface::Cylinder(_) | Surface::Cone(_)) {
            check_surface(&s, &m, x, y);
        }
    }

    #[test]
    fn curves_round_trip(c in curve3()) {
        round_trip(&c);
    }

    #[test]
    fn curves2_round_trip(c in curve2()) {
        round_trip(&c);
    }

    #[test]
    fn surfaces_round_trip(s in surface()) {
        round_trip(&s);
    }
}

#[test]
fn loaded_frames_are_validated() {
    let c = Cylinder::new(Frame::world(), 1.0).unwrap();
    let json = serde_json::to_string(&c).unwrap();
    let skewed = json.replace("\"x\":[1.0,0.0,0.0]", "\"x\":[1.0,0.5,0.0]");
    assert_ne!(skewed, json);
    assert!(serde_json::from_str::<Cylinder>(&skewed).is_err());
    let plane = serde_json::to_string(&Plane::new(Frame::world())).unwrap();
    let bad = plane.replace("\"z\":[0.0,0.0,1.0]", "\"z\":[0.0,0.0,-1.0]");
    assert!(serde_json::from_str::<Plane>(&bad).is_err());
    assert!(serde_json::from_str::<Plane>(&plane).is_ok());
}
