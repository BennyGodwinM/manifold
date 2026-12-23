//! Independent review cases for shell, thickness and draft, with volumes and
//! areas derived by hand, separately from the implementation's own tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use mf_geom::{Plane, Surface};
use mf_math::{DVec3, Frame, Tol};
use mf_ops::{
    BooleanOptions, OffsetOptions, draft_faces, mass_properties, offset_faces, primitives, shell,
    union,
};
use mf_topo::{Body, FaceId};

fn tol() -> Tol {
    Tol::default()
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

/// The planar face with outward normal `n` through `p`.
fn plane(body: &Body, n: DVec3, p: DVec3) -> FaceId {
    let found: Vec<FaceId> = body
        .face_ids()
        .filter(|&id| {
            let f = body.face(id).unwrap();
            let Surface::Plane(s) = &f.surface else {
                return false;
            };
            let z = if f.reversed {
                -s.frame().z
            } else {
                s.frame().z
            };
            z.distance(n) < 1e-9 && (p - s.frame().origin).dot(z).abs() < 1e-6
        })
        .collect();
    assert_eq!(found.len(), 1, "planes {n} at {p}");
    found[0]
}

fn curved(body: &Body) -> Vec<FaceId> {
    body.face_ids()
        .filter(|&id| !matches!(body.face(id).unwrap().surface, Surface::Plane(_)))
        .collect()
}

fn expect(what: &str, body: &Body, volume: f64, area: Option<f64>) {
    let defects = body.check(&tol());
    assert!(defects.is_empty(), "{what}: {defects:?}");
    let p = mass_properties(body, 1e-11).unwrap();
    println!(
        "{what}: volume {} (hand {volume}), area {} (hand {area:?})",
        p.volume, p.area
    );
    assert!(
        (p.volume - volume).abs() <= 1e-9 * volume,
        "{what}: volume {}",
        p.volume
    );
    if let Some(area) = area {
        assert!(
            (p.area - area).abs() <= 1e-9 * area,
            "{what}: area {}",
            p.area
        );
    }
}

fn cube() -> Body {
    primitives::block(at(0.0, 0.0, 0.0), 10.0, 10.0, 10.0, &tol()).unwrap()
}

#[test]
fn open_box_from_a_cube() {
    let c = cube();
    let top = plane(&c, DVec3::Z, DVec3::new(0.0, 0.0, 10.0));
    let o = OffsetOptions::default();
    let tray = shell(&c, &[top], 1.0, &tol(), &o).unwrap();
    // Cavity 8 x 8 x 9. Outside 500, rim 36, inner walls 288, inner floor 64.
    expect(
        "tray",
        &tray,
        1_000.0 - 576.0,
        Some(500.0 + 36.0 + 288.0 + 64.0),
    );
    for bad in [0.0, -1.0, 5.0, 6.0, f64::NAN] {
        assert!(
            shell(&c, &[top], bad, &tol(), &o).is_err(),
            "thickness {bad} accepted"
        );
    }
}

#[test]
fn drafted_cube_is_a_frustum() {
    let c = cube();
    let sides: Vec<FaceId> = [DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y]
        .into_iter()
        .map(|n| {
            plane(
                &c,
                n,
                if n.x + n.y > 0.0 {
                    DVec3::splat(10.0)
                } else {
                    DVec3::ZERO
                },
            )
        })
        .collect();
    let neutral = Plane::new(at(0.0, 0.0, 0.0));
    let o = OffsetOptions::default();
    let angle = 0.1f64.atan();
    // Each wall leans in by 1 over the height: base 10 x 10, top 8 x 8.
    let narrow = draft_faces(&c, &sides, DVec3::Z, neutral, angle, &tol(), &o).unwrap();
    let slant = 101f64.sqrt();
    expect(
        "narrowing",
        &narrow,
        10.0 / 3.0 * (100.0 + 64.0 + 80.0),
        Some(100.0 + 64.0 + 4.0 * 0.5 * (10.0 + 8.0) * slant),
    );
    let wide = draft_faces(&c, &sides, DVec3::Z, neutral, -angle, &tol(), &o).unwrap();
    expect(
        "widening",
        &wide,
        10.0 / 3.0 * (100.0 + 144.0 + 120.0),
        None,
    );
}

#[test]
fn thicker_and_thinner_rod() {
    let rod = primitives::cylinder(at(0.0, 0.0, 0.0), 5.0, 10.0, &tol()).unwrap();
    let side = curved(&rod);
    assert_eq!(side.len(), 1);
    let o = OffsetOptions::default();
    let fat = offset_faces(&rod, &[(side[0], 1.0)], &tol(), &o).unwrap();
    expect(
        "fat rod",
        &fat,
        360.0 * PI,
        Some(2.0 * PI * 36.0 + 120.0 * PI),
    );
    let thin = offset_faces(&rod, &[(side[0], -1.0)], &tol(), &o).unwrap();
    expect(
        "thin rod",
        &thin,
        160.0 * PI,
        Some(2.0 * PI * 16.0 + 80.0 * PI),
    );
    assert!(offset_faces(&rod, &[(side[0], -5.0)], &tol(), &o).is_err());
}

#[test]
fn hollow_plate_with_a_boss() {
    let plate = primitives::block(at(0.0, 0.0, 0.0), 20.0, 20.0, 5.0, &tol()).unwrap();
    let boss = primitives::cylinder(at(10.0, 10.0, 5.0), 3.0, 5.0, &tol()).unwrap();
    let part = union(&plate, &boss, &tol(), &BooleanOptions::default()).unwrap();
    let bottom = plane(&part, -DVec3::Z, DVec3::ZERO);
    let hollow = shell(&part, &[bottom], 1.0, &tol(), &OffsetOptions::default()).unwrap();
    // Cavity: 18 x 18 x 4 under the plate, and a bore of radius 2 from the
    // plate's inner top (z = 4) to 1 below the boss's top (z = 9).
    expect(
        "hollow part",
        &hollow,
        2_000.0 + 45.0 * PI - 1_296.0 - 20.0 * PI,
        None,
    );
}
