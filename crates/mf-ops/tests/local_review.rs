//! The lead's review of local operations: a plate with 144 features made one
//! at a time, checked against volumes and areas worked out by hand, and
//! against the same operations with every check and integral done in full.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use mf_math::{DVec3, Frame, Tol};
use mf_ops::{
    BlendOptions, BooleanOptions, fillet_edges, mass_properties, primitives, subtract, union,
};
use mf_topo::Body;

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

fn block(o: [f64; 3], s: [f64; 3]) -> Body {
    primitives::block(at(o[0], o[1], o[2]), s[0], s[1], s[2], &tol()).unwrap()
}

/// A 200 x 200 x 10 plate with a 12 x 12 grid of features at 15 mm pitch:
/// in turn a 6 x 6 pad 4 high, a 6 x 6 pocket 3 deep and a through hole of
/// radius 2.5; then a fillet of radius 2 on the upright edge at the origin.
fn plate(full: bool) -> Body {
    let opts = BooleanOptions {
        merge_faces: true,
        full_check: full,
        ..BooleanOptions::default()
    };
    let mut body = block([0.0, 0.0, 0.0], [200.0, 200.0, 10.0]);
    for k in 0..144usize {
        let x = 10.0 + 15.0 * (k / 12) as f64;
        let y = 10.0 + 15.0 * (k % 12) as f64;
        body = match k % 3 {
            0 => union(&body, &block([x, y, 9.0], [6.0, 6.0, 5.0]), &tol(), &opts),
            1 => subtract(&body, &block([x, y, 7.0], [6.0, 6.0, 5.0]), &tol(), &opts),
            _ => {
                let hole =
                    primitives::cylinder(at(x + 3.0, y + 3.0, -1.0), 2.5, 12.0, &tol()).unwrap();
                subtract(&body, &hole, &tol(), &opts)
            }
        }
        .unwrap_or_else(|e| panic!("feature {k}: {e}"));
    }
    let edge = body
        .edge_ids()
        .find(|&e| {
            let e = body.edge(e).unwrap();
            let p = body.vertex(e.start).unwrap().point;
            let q = body.vertex(e.end).unwrap().point;
            p.x.abs() < 1e-9
                && p.y.abs() < 1e-9
                && q.x.abs() < 1e-9
                && q.y.abs() < 1e-9
                && (p.z - q.z).abs() > 9.9
        })
        .expect("the upright edge at the origin");
    let blend = BlendOptions {
        full_check: full,
        ..BlendOptions::default()
    };
    fillet_edges(&body, &[edge], 2.0, &tol(), &blend).unwrap()
}

#[test]
fn a_plate_of_144_features_has_the_volume_and_area_worked_out_by_hand() {
    // Volume: 400000 + 48 * 144 - 48 * 108 - 48 * 62.5 pi - (40 - 10 pi).
    let volume = 401_688.0 - 2_990.0 * PI;
    // Area: 88000 + 48 * 96 + 48 * 72 + 48 * 37.5 pi - 48 + 12 pi.
    let area = 96_016.0 + 1_812.0 * PI;
    let mut seen = Vec::new();
    for full in [false, true] {
        let body = plate(full);
        let defects = body.check(&tol());
        assert!(defects.is_empty(), "full = {full}: {defects:?}");
        let m = mass_properties(&body, 1e-12).unwrap();
        assert!(
            (m.volume - volume).abs() < 1e-9 * volume,
            "full = {full}: volume {} against {volume}",
            m.volume
        );
        assert!(
            (m.area - area).abs() < 1e-9 * area,
            "full = {full}: area {} against {area}",
            m.area
        );
        seen.push((body.face_ids().len(), body.edge_ids().count(), m.volume));
    }
    assert_eq!(seen[0].0, seen[1].0, "face counts");
    assert_eq!(seen[0].1, seen[1].1, "edge counts");
    assert_eq!(seen[0].2.to_bits(), seen[1].2.to_bits(), "volumes");
}
