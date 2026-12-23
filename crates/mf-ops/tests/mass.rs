//! Mass properties against closed forms under random placement.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../mf-topo/tests/common/mod.rs"]
mod topo_common;

use std::f64::consts::PI;

use common::*;
use mf_math::{DMat3, DVec3, Frame, Transform};
use mf_ops::{MassProps, face_area, mass_properties, primitives};
use mf_topo::{Body, BodyKind, FaceId};
use proptest::prelude::*;

const ACCURACY: f64 = 1e-12;
const LIMIT: f64 = 1e-9;

/// Closed-form answers in the body's own frame.
struct Exact {
    volume: f64,
    area: f64,
    centroid: DVec3,
    inertia: DMat3,
}

fn diag(x: f64, y: f64, z: f64) -> DMat3 {
    DMat3::from_diagonal(DVec3::new(x, y, z))
}

fn norm(m: DMat3) -> f64 {
    (m.x_axis.length_squared() + m.y_axis.length_squared() + m.z_axis.length_squared()).sqrt()
}

fn verify(body: &Body, f: Frame, e: &Exact) {
    let got = mass_properties(body, ACCURACY).unwrap();
    let r = DMat3::from_cols(f.x, f.y, f.z);
    let want_inertia = r * e.inertia * r.transpose();
    let size = e.volume.cbrt();
    let errors = [
        (got.volume - e.volume).abs() / e.volume,
        (got.area - e.area).abs() / e.area,
        got.centroid.distance(f.point_to_world(e.centroid)) / size,
        norm(got.inertia - want_inertia) / norm(want_inertia),
    ];
    for (name, err) in ["volume", "area", "centroid", "inertia"].iter().zip(errors) {
        assert!(err <= LIMIT, "{name} off by {err:e}");
    }
    check_principal(&got);
}

fn check_principal(m: &MassProps) {
    let a = m.principal_axes;
    assert!((a.determinant() - 1.0).abs() < 1e-12);
    let back = a * DMat3::from_diagonal(m.principal_moments) * a.transpose();
    assert!(norm(back - m.inertia) <= 1e-12 * norm(m.inertia));
    let w = m.principal_moments;
    assert!(w.x > 0.0 && w.x <= w.y && w.y <= w.z);
}

fn box_exact(a: f64, b: f64, c: f64) -> Exact {
    let m = a * b * c;
    Exact {
        volume: m,
        area: 2.0 * (a * b + b * c + c * a),
        centroid: DVec3::new(a, b, c) / 2.0,
        inertia: diag(b * b + c * c, a * a + c * c, a * a + b * b) * (m / 12.0),
    }
}

/// Frustum of radius `a` at the base and `b` at height `h`.
fn frustum_exact(a: f64, b: f64, h: f64) -> Exact {
    let volume = PI * h * (a * a + a * b + b * b) / 3.0;
    let z = h * (a * a + 2.0 * a * b + 3.0 * b * b) / (4.0 * (a * a + a * b + b * b));
    let quartic = a.powi(4) + a.powi(3) * b + a * a * b * b + a * b.powi(3) + b.powi(4);
    let axial = PI * h * quartic / 10.0;
    // Disc slices: r^4/4 about their own diameter plus r^2 z^2.
    let base = PI * (h * quartic / 20.0 + h.powi(3) * (a * a / 30.0 + a * b / 10.0 + b * b / 5.0));
    let cross = base - volume * z * z;
    Exact {
        volume,
        area: PI * (a + b) * (a - b).hypot(h) + PI * (a * a + b * b),
        centroid: DVec3::new(0.0, 0.0, z),
        inertia: diag(cross, cross, axial),
    }
}

/// Parts `(corner, size)` of the L section extruded by `h`.
fn ell_exact(a: f64, b: f64, t: f64, h: f64) -> Exact {
    let parts = [
        (DVec3::ZERO, DVec3::new(a, t, h)),
        (DVec3::new(0.0, t, 0.0), DVec3::new(t, b - t, h)),
    ]
    .map(|(o, d)| (o + d / 2.0, box_exact(d.x, d.y, d.z)));
    let volume: f64 = parts.iter().map(|p| p.1.volume).sum();
    let centroid = parts.iter().map(|p| p.0 * p.1.volume).sum::<DVec3>() / volume;
    let mut inertia = DMat3::ZERO;
    for (c, e) in &parts {
        let d = *c - centroid;
        let shift = DMat3::from_diagonal(DVec3::splat(d.length_squared()))
            - DMat3::from_cols(d * d.x, d * d.y, d * d.z);
        inertia += e.inertia + shift * e.volume;
    }
    Exact {
        volume,
        area: 2.0 * (a * t + t * (b - t)) + h * 2.0 * (a + b),
        centroid,
        inertia,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn block(f in frames(), a in sizes(), b in sizes(), c in sizes()) {
        let body = primitives::block(f, a, b, c, &tol()).unwrap();
        verify(&body, f, &box_exact(a, b, c));
    }

    #[test]
    fn cylinder(f in frames(), r in sizes(), h in sizes()) {
        let body = primitives::cylinder(f, r, h, &tol()).unwrap();
        verify(&body, f, &frustum_exact(r, r, h));
    }

    #[test]
    fn frustum(f in frames(), a in sizes(), b in sizes(), h in sizes()) {
        prop_assume!((a - b).abs() > 1e-3);
        let body = primitives::cone(f, a, b, h, &tol()).unwrap();
        verify(&body, f, &frustum_exact(a, b, h));
    }

    #[test]
    fn full_cone(f in frames(), r in sizes(), h in sizes(), up in any::<bool>()) {
        let (a, b) = if up { (r, 0.0) } else { (0.0, r) };
        let body = primitives::cone(f, a, b, h, &tol()).unwrap();
        verify(&body, f, &frustum_exact(a, b, h));
    }

    #[test]
    fn sphere(f in frames(), r in sizes()) {
        let body = primitives::sphere(f, r, &tol()).unwrap();
        let volume = 4.0 / 3.0 * PI * r.powi(3);
        let i = 0.4 * volume * r * r;
        verify(&body, f, &Exact {
            volume,
            area: 4.0 * PI * r * r,
            centroid: DVec3::ZERO,
            inertia: diag(i, i, i),
        });
    }

    #[test]
    fn torus(f in frames(), major in 2.0f64..80.0, ratio in 0.02f64..0.95) {
        let minor = major * ratio;
        let body = primitives::torus(f, major, minor, &tol()).unwrap();
        let volume = 2.0 * PI * PI * major * minor * minor;
        let across = volume * (major * major / 2.0 + 0.625 * minor * minor);
        let axial = volume * (major * major + 0.75 * minor * minor);
        verify(&body, f, &Exact {
            volume,
            area: 4.0 * PI * PI * major * minor,
            centroid: DVec3::ZERO,
            inertia: diag(across, across, axial),
        });
    }

    #[test]
    fn ell_prism(
        f in frames(),
        a in 2.0f64..50.0,
        b in 2.0f64..50.0,
        t in 0.3f64..1.5,
        h in sizes(),
    ) {
        let body = primitives::prism(f, &ell(a, b, t), h, &tol()).unwrap();
        verify(&body, f, &ell_exact(a, b, t, h));
    }

    #[test]
    fn block_with_a_hole(f in frames(), a in 4.0f64..30.0, b in 4.0f64..30.0, c in sizes()) {
        let r = 0.3 * a.min(b);
        let body = topo_common::try_build(f, DVec3::new(a, b, c), Some(r), BodyKind::Solid).unwrap();
        let block = box_exact(a, b, c);
        let core = frustum_exact(r, r, c);
        let volume = block.volume - core.volume;
        verify(&body, f, &Exact {
            volume,
            area: block.area - 2.0 * PI * r * r + 2.0 * PI * r * c,
            centroid: block.centroid,
            inertia: block.inertia - core.inertia,
        });
    }

    #[test]
    fn inertia_turns_with_the_body(
        axis in prop::array::uniform3(-1.0f64..1.0),
        angle in -6.0f64..6.0,
        shift in prop::array::uniform3(-200.0f64..200.0),
    ) {
        let axis = DVec3::from_array(axis) + DVec3::new(0.0, 0.0, 1.5);
        let turn = Transform::rotation(axis, angle).unwrap();
        let t = turn.then(&Transform::translation(DVec3::from_array(shift)));
        let r = DMat3::from_cols(turn.vector(DVec3::X), turn.vector(DVec3::Y), turn.vector(DVec3::Z));
        for (name, b) in all(Frame::world()) {
            let before = mass_properties(&b, ACCURACY).unwrap();
            let moved = b.transformed(&t, &tol()).unwrap();
            prop_assert_eq!(moved.check(&tol()), vec![], "{}", name);
            let after = mass_properties(&moved, ACCURACY).unwrap();
            let want = r * before.inertia * r.transpose();
            prop_assert!(norm(after.inertia - want) <= LIMIT * norm(want), "{}", name);
            prop_assert!(after.centroid.distance(t.point(before.centroid)) <= LIMIT * 10.0);
            prop_assert!(after.principal_moments.distance(before.principal_moments)
                <= LIMIT * before.principal_moments.z);
        }
    }

    #[test]
    fn scaling_and_mirroring(
        f in frames(),
        k in 0.05f64..20.0,
        axis in 0usize..3,
    ) {
        let mut factors = DVec3::splat(k);
        factors[axis] = -k;
        let mirror = Transform::scale(factors).unwrap();
        let scale = Transform::scale(DVec3::splat(k)).unwrap();
        for (name, b) in all(f) {
            let before = mass_properties(&b, ACCURACY).unwrap();
            for t in [scale, mirror] {
                let out = b.transformed(&t, &tol()).unwrap();
                prop_assert_eq!(out.check(&tol()), vec![], "{}", name);
                let after = mass_properties(&out, ACCURACY).unwrap();
                prop_assert!(after.volume > 0.0);
                let close = |x: f64, y: f64| (x - y).abs() <= LIMIT * y;
                prop_assert!(close(after.volume, before.volume * k * k * k), "{}", name);
                prop_assert!(close(after.area, before.area * k * k), "{}", name);
                let c = t.point(before.centroid);
                prop_assert!(after.centroid.distance(c) <= LIMIT * before.volume.cbrt() * k * 10.0);
                prop_assert!(after.principal_moments.distance(before.principal_moments * k.powi(5))
                    <= LIMIT * before.principal_moments.z * k.powi(5), "{}", name);
                // Mirroring twice restores the shape.
                let back = out.transformed(&t.inverse(), &tol()).unwrap();
                prop_assert_eq!(back.check(&tol()), vec![], "{}", name);
            }
        }
    }
}

#[test]
fn face_areas_of_a_frustum() {
    let b = primitives::cone(Frame::world(), 3.0, 1.0, 4.0, &tol()).unwrap();
    let want = [PI * 4.0 * 20f64.sqrt(), 9.0 * PI, PI];
    for (i, w) in want.into_iter().enumerate() {
        let a = face_area(&b, FaceId(i as u32), ACCURACY).unwrap();
        assert!((a - w).abs() < 1e-10 * w, "face {i}: {a}");
    }
}

#[test]
fn cavity_is_subtracted() {
    let m = mass_properties(&topo_common::hollow(), ACCURACY).unwrap();
    assert!((m.volume - 976.0).abs() < 1e-9);
    assert!((m.area - (600.0 + 52.0)).abs() < 1e-9);
    let centroid = (DVec3::splat(5000.0) - DVec3::new(4.0, 4.5, 5.0) * 24.0) / 976.0;
    assert!(m.centroid.distance(centroid) < 1e-10);
}

#[test]
fn small_and_large_sizes() {
    for k in [1e-2, 1e4] {
        let b = primitives::sphere(Frame::world(), k, &tol()).unwrap();
        let m = mass_properties(&b, ACCURACY).unwrap();
        assert!((m.volume / (4.0 / 3.0 * PI * k * k * k) - 1.0).abs() < 1e-10);
    }
}

#[test]
fn results_are_bit_identical() {
    let f = Frame::world();
    for (_, b) in all(f) {
        assert_eq!(mass_properties(&b, 1e-9), mass_properties(&b, 1e-9));
    }
}

#[test]
fn bad_requests_are_errors() {
    let b = primitives::sphere(Frame::world(), 1.0, &tol()).unwrap();
    for a in [0.0, -1.0, 2.0, f64::NAN] {
        assert!(mass_properties(&b, a).is_err());
        assert!(face_area(&b, FaceId(0), a).is_err());
    }
    assert!(face_area(&b, FaceId(9), 1e-9).is_err());
    let sheet = topo_common::try_build(Frame::world(), DVec3::ONE, None, BodyKind::Sheet).unwrap();
    assert!(mass_properties(&sheet, 1e-9).is_err());
}
