//! Independent review cases for edge fillets and chamfers, with volumes and
//! areas derived by hand, separately from the implementation's own tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use mf_geom::ParamCurve;
use mf_math::{DVec3, Frame, Tol};
use mf_ops::{
    BlendOptions, BooleanOptions, ChamferSpec, chamfer_edges, fillet_edges, mass_properties,
    primitives, subtract, union,
};
use mf_topo::{Body, EdgeId};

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

/// The one edge whose middle point is `p`.
fn edge(body: &Body, p: [f64; 3]) -> EdgeId {
    let p = DVec3::from_array(p);
    let found: Vec<EdgeId> = body
        .edge_ids()
        .filter(|&id| {
            let e = body.edge(id).unwrap();
            e.curve.eval(e.range.mid()).distance(p) < 1e-6
        })
        .collect();
    assert_eq!(found.len(), 1, "edges with middle at {p}");
    found[0]
}

/// The full circle of radius `r` about the vertical through `c`.
fn circle(body: &Body, c: [f64; 3], r: f64) -> EdgeId {
    let c = DVec3::from_array(c);
    body.edge_ids()
        .find(|&id| match &body.edge(id).unwrap().curve {
            mf_geom::Curve3::Circle(k) => {
                k.frame().origin.distance(c) < 1e-6 && (k.radius() - r).abs() < 1e-6
            }
            _ => false,
        })
        .expect("no such circle")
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

fn single() -> BlendOptions {
    BlendOptions {
        propagate: false,
        ..BlendOptions::default()
    }
}

#[test]
fn one_edge_of_a_cube() {
    let cube = primitives::block(at(0.0, 0.0, 0.0), 10.0, 10.0, 10.0, &tol()).unwrap();
    let e = edge(&cube, [10.0, 10.0, 5.0]);
    let round = fillet_edges(&cube, &[e], 2.0, &tol(), &single()).unwrap();
    // Corner strip (4 - pi) over the length; two 2-wide strips become a
    // quarter cylinder; both end faces lose the corner.
    expect(
        "filleted cube",
        &round,
        1_000.0 - (4.0 - PI) * 10.0,
        Some(600.0 - 40.0 + 10.0 * PI - 2.0 * (4.0 - PI)),
    );
    assert_eq!(round.face_ids().len(), 7);
    let cut = chamfer_edges(
        &cube,
        &[e],
        ChamferSpec::TwoDistances(2.0, 3.0),
        &tol(),
        &single(),
    );
    // Triangle 2 x 3 / 2 over the length; strips 2 and 3 become the hypotenuse.
    expect(
        "chamfered cube",
        &cut.unwrap(),
        1_000.0 - 30.0,
        Some(600.0 - 50.0 + 10.0 * 13f64.sqrt() - 6.0),
    );
}

#[test]
fn rim_of_a_cylinder() {
    let rod = primitives::cylinder(at(0.0, 0.0, 0.0), 5.0, 10.0, &tol()).unwrap();
    let rim = circle(&rod, [0.0, 0.0, 10.0], 5.0);
    let round = fillet_edges(&rod, &[rim], 1.0, &tol(), &single()).unwrap();
    // Pappus: the removed section (unit square less a quarter disc) has area
    // 1 - pi/4 and first moment about the axis 4 (1 - pi/4) + 1/6.
    let removed = 2.0 * PI * (4.0 * (1.0 - PI / 4.0) + 1.0 / 6.0);
    // Torus quarter: arc length pi/2 with centroid radius 4 + 2/pi.
    let torus = 2.0 * PI * (4.0 + 2.0 / PI) * (PI / 2.0);
    let area = 2.0 * PI * 5.0 * 9.0 + PI * 25.0 + PI * 16.0 + torus;
    expect("rounded rod", &round, 250.0 * PI - removed, Some(area));
    // A 45 degree chamfer of 1 removes a triangle of area 1/2 centred at
    // radius 5 - 1/3 and leaves a cone band of slant sqrt 2 at mean radius 4.5.
    let cut = chamfer_edges(&rod, &[rim], ChamferSpec::Distance(1.0), &tol(), &single()).unwrap();
    expect(
        "chamfered rod",
        &cut,
        250.0 * PI - 2.0 * PI * (5.0 - 1.0 / 3.0) * 0.5,
        Some(2.0 * PI * 5.0 * 9.0 + PI * 25.0 + PI * 16.0 + 2.0 * PI * 4.5 * 2f64.sqrt()),
    );
}

#[test]
fn foot_of_a_boss_and_a_drilled_hole() {
    let plate = primitives::block(at(0.0, 0.0, 0.0), 20.0, 20.0, 5.0, &tol()).unwrap();
    let boss = primitives::cylinder(at(10.0, 10.0, 5.0), 3.0, 5.0, &tol()).unwrap();
    let o = BooleanOptions::default();
    let part = union(&plate, &boss, &tol(), &o).unwrap();
    let foot = circle(&part, [10.0, 10.0, 5.0], 3.0);
    let part = fillet_edges(&part, &[foot], 1.0, &tol(), &single()).unwrap();
    // Added section: unit square less a quarter disc, hugging the corner at
    // radius 3; first moment 3.5 - (pi/4)(4 - 4/(3 pi)) = 23/6 - pi.
    let added = 2.0 * PI * (23.0 / 6.0 - PI);
    let v = 2_000.0 + 45.0 * PI + added;
    expect("boss with a rounded foot", &part, v, None);
    // Drill down the middle and round the rim of the hole at the top.
    let drill = primitives::cylinder(at(10.0, 10.0, -1.0), 1.0, 12.0, &tol()).unwrap();
    let part = subtract(&part, &drill, &tol(), &o).unwrap();
    expect("drilled", &part, v - 10.0 * PI, None);
    let rim = circle(&part, [10.0, 10.0, 10.0], 1.0);
    let part = fillet_edges(&part, &[rim], 0.5, &tol(), &single()).unwrap();
    // Removed at the hole's rim: square of side 1/2 less a quarter disc, at
    // the corner of radius 1; first moment about the axis by the same method.
    let (s, q) = (0.25, PI / 16.0);
    let moment = s * 1.25 - q * (1.5 - 0.5 * 4.0 / (3.0 * PI));
    expect(
        "rounded hole",
        &part,
        v - 10.0 * PI - 2.0 * PI * moment,
        None,
    );
}

#[test]
fn impossible_requests_are_errors() {
    let cube = primitives::block(at(0.0, 0.0, 0.0), 10.0, 10.0, 10.0, &tol()).unwrap();
    let e = edge(&cube, [10.0, 10.0, 5.0]);
    for radius in [0.0, -1.0, 11.0, f64::NAN, f64::INFINITY] {
        let r = fillet_edges(&cube, &[e], radius, &tol(), &single());
        assert!(r.is_err(), "radius {radius} accepted");
    }
    assert!(fillet_edges(&cube, &[], 1.0, &tol(), &single()).is_err());
    let twice = fillet_edges(&cube, &[e, e], 1.0, &tol(), &single());
    if let Ok(body) = twice {
        expect(
            "same edge twice",
            &body,
            1_000.0 - (1.0 - PI / 4.0) * 10.0,
            None,
        );
    }
}
