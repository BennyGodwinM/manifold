use super::*;
use approx::assert_abs_diff_eq;
use proptest::prelude::*;
use serde::de::value::{Error as ValueError, MapDeserializer, SeqDeserializer};
use std::f64::consts::FRAC_PI_2;

fn assert_orthonormal(f: &Frame) {
    for a in [f.x, f.y, f.z] {
        assert!((a.length() - 1.0).abs() < 1e-14);
    }
    assert!(f.x.dot(f.y).abs() < 1e-14);
    assert!(f.y.dot(f.z).abs() < 1e-14);
    assert!(f.z.dot(f.x).abs() < 1e-14);
    assert!(f.x.cross(f.y).distance(f.z) < 1e-14);
}

fn v3(r: f64) -> impl Strategy<Value = DVec3> {
    prop::array::uniform3(-r..r).prop_map(DVec3::from_array)
}

#[test]
fn world_frame() {
    let w = Frame::world();
    assert_orthonormal(&w);
    assert_eq!(Frame::from_origin_z(DVec3::ZERO, DVec3::Z), Ok(w));
    assert_eq!(w.to_mat4(), DMat4::IDENTITY);
}

#[test]
fn degenerate_inputs() {
    let t = Tol::default();
    assert_eq!(
        Frame::from_origin_z(DVec3::ZERO, DVec3::ZERO),
        Err(FrameError::DegenerateDirection)
    );
    assert_eq!(
        Frame::from_origin_zx(DVec3::ZERO, DVec3::Z, -DVec3::Z, &t),
        Err(FrameError::ParallelDirections)
    );
}

#[test]
fn extreme_z_directions() {
    for z in [
        DVec3::new(1e-310, 0.0, -1e-312),
        DVec3::splat(1e308),
        -DVec3::Z,
    ] {
        assert_orthonormal(&Frame::from_origin_z(DVec3::ZERO, z).unwrap());
    }
}

#[test]
fn mat4_validation() {
    let t = Tol::default();
    let scaled = DMat4::from_scale(DVec3::splat(2.0));
    assert_eq!(
        Frame::from_mat4(scaled, &t),
        Err(FrameError::NotOrthonormal)
    );
    let mirror = DMat4::from_scale(DVec3::new(1.0, 1.0, -1.0));
    assert_eq!(Frame::from_mat4(mirror, &t), Err(FrameError::LeftHanded));
    let mut proj = DMat4::IDENTITY;
    proj.x_axis.w = 0.5;
    assert_eq!(Frame::from_mat4(proj, &t), Err(FrameError::NotAffine));
}

#[test]
fn transform_classification() {
    let t = Tol::default();
    let r = Transform::rotation(DVec3::ONE, 1.0).unwrap();
    assert!(r.is_rigid(&t) && r.is_uniform_scale(&t));
    let s = Transform::scale(DVec3::splat(3.0)).unwrap();
    assert!(!s.is_rigid(&t) && s.is_uniform_scale(&t));
    let m = Transform::scale(DVec3::new(-1.0, 1.0, 1.0)).unwrap();
    assert!(m.is_mirror() && !m.is_rigid(&t) && m.is_uniform_scale(&t));
    let u = Transform::scale(DVec3::new(1.0, 2.0, 1.0)).unwrap();
    assert!(!u.is_uniform_scale(&t));
    assert_eq!(
        Frame::world().transformed(&u, &t),
        Err(FrameError::NotSimilarity)
    );
    assert_orthonormal(&Frame::world().transformed(&m, &t).unwrap());
}

#[test]
fn singular_rejected() {
    let t = Tol::default();
    let flat = DMat4::from_scale(DVec3::new(1.0, 1.0, 0.0));
    assert_eq!(Transform::from_mat4(flat, &t), Err(FrameError::Singular));
    assert!(Transform::scale(DVec3::new(0.0, 1.0, 1.0)).is_err());
    assert!(Transform::rotation(DVec3::ZERO, 1.0).is_err());
}

#[test]
fn composition_order() {
    let r = Transform::rotation(DVec3::Z, FRAC_PI_2).unwrap();
    let m = Transform::translation(DVec3::X);
    assert!(
        r.then(&m)
            .point(DVec3::X)
            .distance(DVec3::new(1.0, 1.0, 0.0))
            < 1e-15
    );
    assert!((r * m).point(DVec3::X).distance(DVec3::new(0.0, 2.0, 0.0)) < 1e-15);
}

#[test]
fn normals_stay_perpendicular() {
    let s = Transform::scale(DVec3::new(1.0, 4.0, 1.0)).unwrap();
    let tangent = DVec3::new(1.0, -1.0, 0.0);
    let n = DVec3::new(1.0, 1.0, 0.0);
    assert_abs_diff_eq!(s.vector(tangent).dot(s.normal(n)), 0.0, epsilon = 1e-15);
}

#[test]
fn serde_round_trip() {
    let t = Transform::rotation(DVec3::ONE, 0.3)
        .unwrap()
        .then(&Transform::translation(DVec3::new(1.0, 2.0, 3.0)));
    let back: Transform = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
    assert!(back.matrix().abs_diff_eq(t.matrix(), 1e-15));
    assert!(back.inverse_matrix().abs_diff_eq(t.inverse_matrix(), 1e-14));
    let f = Frame::from_origin_z(DVec3::ONE, DVec3::ONE).unwrap();
    let back: Frame = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert!(back.x.distance(f.x) < 1e-15);
    let zero = serde_json::to_string(&DMat4::ZERO).unwrap();
    assert!(serde_json::from_str::<Transform>(&zero).is_err());
}

proptest! {
    #[test]
    fn orthonormal_for_any_z(z in v3(1e6), e in -300i32..300) {
        prop_assume!(z != DVec3::ZERO);
        let z = z * 2f64.powi(e);
        prop_assume!(z != DVec3::ZERO);
        assert_orthonormal(&Frame::from_origin_z(DVec3::ZERO, z).unwrap());
    }

    #[test]
    fn local_world_round_trip(o in v3(1e4), z in v3(1.0), p in v3(1e4)) {
        prop_assume!(z.length() > 1e-6);
        let f = Frame::from_origin_z(o, z).unwrap();
        prop_assert!(f.point_to_world(f.point_to_local(p)).distance(p) < 1e-9);
        prop_assert!(f.point_to_local(f.point_to_world(p)).distance(p) < 1e-9);
        prop_assert!(f.vector_to_world(f.vector_to_local(p)).distance(p) < 1e-9);
    }

    #[test]
    fn mat4_round_trip(o in v3(1e4), z in v3(1.0), x in v3(1.0)) {
        let t = Tol::default();
        prop_assume!(z.length() > 0.1 && x.length() > 0.1 && z.normalize().cross(x.normalize()).length() > 0.1);
        let f = Frame::from_origin_zx(o, z, x, &t).unwrap();
        assert_orthonormal(&f);
        let g = Frame::from_mat4(f.to_mat4(), &t).unwrap();
        prop_assert!(g.x.distance(f.x) < 1e-14 && g.z.distance(f.z) < 1e-14);
        prop_assert_eq!(g.origin, f.origin);
    }

    #[test]
    fn transform_inverse(a in v3(1.0), ang in -6.0f64..6.0, m in v3(100.0), p in v3(100.0)) {
        prop_assume!(a.length() > 1e-3);
        let t = Transform::rotation(a, ang).unwrap().then(&Transform::translation(m));
        prop_assert!(t.inverse().point(t.point(p)).distance(p) < 1e-10);
        let u = Transform::from_mat4(t.matrix(), &Tol::default()).unwrap();
        prop_assert!(u.inverse_matrix().abs_diff_eq(t.inverse_matrix(), 1e-10));
    }
}

/// Deserialises a frame from in-memory values, which unlike JSON can carry
/// NaN and infinity.
fn load_frame(o: DVec3, x: DVec3, y: DVec3, z: DVec3) -> Result<Frame, ValueError> {
    let fields = [("origin", o), ("x", x), ("y", y), ("z", z)]
        .map(|(name, v)| (name, v.to_array().to_vec()));
    Frame::deserialize(MapDeserializer::new(fields.into_iter()))
}

fn load_transform(m: [f64; 16]) -> Result<Transform, ValueError> {
    Transform::deserialize(SeqDeserializer::new(m.into_iter()))
}

fn assert_frame_refused(o: DVec3, x: DVec3, y: DVec3, z: DVec3, why: &str) {
    let e = load_frame(o, x, y, z).unwrap_err().to_string();
    assert!(e.contains(why), "{e}");
}

fn assert_transform_refused(m: DMat4, why: &str) {
    let e = load_transform(m.to_cols_array()).unwrap_err().to_string();
    assert!(e.contains(why), "{e}");
}

fn bits<const N: usize>(a: [f64; N]) -> [u64; N] {
    a.map(f64::to_bits)
}

fn frame_bits(f: &Frame) -> [[u64; 3]; 4] {
    [f.origin, f.x, f.y, f.z].map(|v| bits(v.to_array()))
}

#[test]
fn serialised_form_is_stable() {
    assert_eq!(
        serde_json::to_string(&Frame::world()).unwrap(),
        r#"{"origin":[0.0,0.0,0.0],"x":[1.0,0.0,0.0],"y":[0.0,1.0,0.0],"z":[0.0,0.0,1.0]}"#
    );
    assert_eq!(
        serde_json::to_string(&Transform::IDENTITY).unwrap(),
        "[1.0,0.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]"
    );
}

#[test]
fn bad_frames_are_refused() {
    let (o, x, y, z) = (DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let v = DVec3::new(bad, 0.0, 0.0);
        assert_frame_refused(v, x, y, z, "NaN or infinite");
        assert_frame_refused(o, v, y, z, "NaN or infinite");
        assert_frame_refused(o, x, y, v, "NaN or infinite");
    }
    assert_frame_refused(o, o, y, z, "zero axis");
    assert_frame_refused(o, x, y, o, "zero axis");
    assert_frame_refused(o, x * 2.0, y, z, "not orthonormal");
    assert_frame_refused(o, x, x, z, "not orthonormal");
    assert_frame_refused(o, DVec3::new(1.0, 1e-7, 0.0), y, z, "not orthonormal");
    assert_frame_refused(o, x * 1e308, y * 1e308, z, "not orthonormal");
    assert_frame_refused(o, x, y, -z, "left-handed");
    assert!(serde_json::from_str::<Frame>(r#"{"origin":[0,0,0]}"#).is_err());
}

#[test]
fn drift_is_removed_on_load() {
    let x = DVec3::new(1.0, 1e-11, 0.0);
    let f = load_frame(DVec3::ONE, x, DVec3::Y, DVec3::Z * (1.0 + 1e-12)).unwrap();
    assert_orthonormal(&f);
    assert_eq!((f.origin, f.z), (DVec3::ONE, DVec3::Z));
    // A second load changes nothing.
    let g = load_frame(f.origin, f.x, f.y, f.z).unwrap();
    assert_eq!(frame_bits(&f), frame_bits(&g));
}

#[test]
fn bad_transforms_are_refused() {
    let i = DMat4::IDENTITY;
    for bad in [f64::NAN, f64::INFINITY] {
        for k in 0..16 {
            let mut m = i.to_cols_array();
            m[k] = bad;
            assert_transform_refused(DMat4::from_cols_array(&m), "finite affine");
        }
    }
    let mut projective = i;
    projective.x_axis.w = 1e-3;
    assert_transform_refused(projective, "finite affine");
    assert_transform_refused(DMat4::ZERO, "finite affine");
    assert_transform_refused(DMat4::from_scale(DVec3::new(1.0, 0.0, 1.0)), "singular");
    // Rank two, though rounding leaves a tiny non-zero determinant.
    let (a, b) = (DVec3::new(0.1, 0.2, 0.3), DVec3::new(0.7, -0.3, 0.9));
    let flat = DMat4::from_cols(
        a.extend(0.0),
        b.extend(0.0),
        (a * 0.3 + b * 0.7).extend(0.0),
        DVec4::W,
    );
    assert_transform_refused(flat, "singular");
    assert!(load_transform([1.0; 16]).is_err());
    assert!(serde_json::from_str::<Transform>("[1.0,0.0]").is_err());
}

#[test]
fn badly_scaled_but_invertible_transform_loads() {
    let t = Transform::scale(DVec3::new(1e-9, 1.0, 1e9)).unwrap();
    let back = load_transform(t.matrix().to_cols_array()).unwrap();
    assert_eq!(back.matrix(), t.matrix());
}

proptest! {
    #[test]
    fn frame_serde_is_bit_identical(o in v3(1e6), z in v3(1.0), x in v3(1.0)) {
        prop_assume!(z.length() > 0.1 && x.length() > 0.1 && z.normalize().cross(x.normalize()).length() > 0.1);
        let f = Frame::from_origin_zx(o, z, x, &Tol::default()).unwrap();
        let json = serde_json::to_string(&f).unwrap();
        let back: Frame = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(frame_bits(&back), frame_bits(&f));
    }

    #[test]
    fn transform_serde_is_bit_identical(
        a in v3(1.0), ang in -6.0f64..6.0, m in v3(1e4), s in 0.01f64..100.0
    ) {
        prop_assume!(a.length() > 1e-3);
        let t = Transform::scale(DVec3::new(s, 1.0, -s)).unwrap()
            .then(&Transform::rotation(a, ang).unwrap())
            .then(&Transform::translation(m));
        let json = serde_json::to_string(&t).unwrap();
        let back: Transform = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(bits(back.matrix().to_cols_array()), bits(t.matrix().to_cols_array()));
        prop_assert!(back.inverse_matrix().abs_diff_eq(t.inverse_matrix(), 1e-9));
        // A loaded transform is a fixed point, cached inverse included.
        let again: Transform = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(again, back);
        prop_assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    #[test]
    fn garbage_never_panics(
        raw in prop::array::uniform16(any::<u64>()),
        small in prop::array::uniform12(-2.0f64..2.0),
    ) {
        let g = raw.map(f64::from_bits);
        let v = |a: &[f64], i: usize| DVec3::new(a[i], a[i + 1], a[i + 2]);
        for a in [&g[..], &small[..]] {
            if let Ok(f) = load_frame(v(a, 0), v(a, 3), v(a, 6), v(a, 9)) {
                assert_orthonormal(&f);
            }
        }
        let mut affine = g;
        (affine[3], affine[7], affine[11], affine[15]) = (0.0, 0.0, 0.0, 1.0);
        for m in [g, affine] {
            if let Ok(t) = load_transform(m) {
                prop_assert!(t.matrix().is_finite() && t.inverse_matrix().is_finite());
            }
        }
    }
}
