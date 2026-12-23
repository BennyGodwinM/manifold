//! Cases the stage 2 acceptance parts met.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::f64::consts::{FRAC_PI_2, PI};

use boolean_common::*;
use mf_geom::{Circle2, Curve2};
use mf_math::{DVec2, Interval};
use mf_ops::{
    BooleanOptions, OpsError, Profile, ProfileCurve, extrude, intersect, mass_properties, subtract,
    union,
};
use mf_topo::Body;

type Operation = fn(&Body, &Body, &mf_math::Tol, &BooleanOptions) -> Result<Body, OpsError>;

/// The rectangle `[lo, hi]` with the corners named in `round` (counted
/// counter-clockwise from `lo`) rounded to radius `r`.
fn rounded(lo: [f64; 2], hi: [f64; 2], r: f64, round: [bool; 4]) -> Profile {
    let corners = [
        DVec2::new(lo[0], lo[1]),
        DVec2::new(hi[0], lo[1]),
        DVec2::new(hi[0], hi[1]),
        DVec2::new(lo[0], hi[1]),
    ];
    let dirs = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
    let setback = |i: usize| if round[i % 4] { r } else { 0.0 };
    let mut outer = Vec::new();
    for i in 0..4 {
        let d = dirs[i];
        let from = corners[i] + d * setback(i);
        let to = corners[(i + 1) % 4] - d * setback(i + 1);
        if from.distance(to) > 1e-9 {
            outer.push(ProfileCurve::segment(from, to, i as u64).unwrap());
        }
        if round[(i + 1) % 4] {
            let next = dirs[(i + 1) % 4];
            let centre = to + next * r;
            let start = FRAC_PI_2 * (i as f64 - 1.0);
            let start = if start < 0.0 { start + 2.0 * PI } else { start };
            let circle = Circle2::new(centre, DVec2::X, r, false).unwrap();
            let range = Interval::new(start, start + FRAC_PI_2);
            outer.push(ProfileCurve::new(
                Curve2::Circle(circle),
                range,
                10 + i as u64,
            ));
        }
    }
    Profile {
        outer,
        holes: Vec::new(),
    }
}

fn prism(p: &Profile, z0: f64, z1: f64) -> Body {
    extrude(p, at([0.0; 3]), z0, z1, None, 0.0, &tol()).unwrap()
}

/// Every operation of the block and the prism against hand volumes, and the
/// faults found.
fn all_three(what: &str, a: &Body, tool: &Body, common: f64, faults: &mut Vec<String>) {
    let va = mass_properties(a, 1e-11).unwrap().volume;
    let vb = mass_properties(tool, 1e-11).unwrap().volume;
    for merge in [false, true] {
        let opts = BooleanOptions {
            merge_faces: merge,
            ..BooleanOptions::default()
        };
        for (name, op, expected) in [
            ("subtract", subtract as Operation, va - common),
            ("union", union, va + vb - common),
            ("intersect", intersect, common),
        ] {
            match op(a, tool, &tol(), &opts) {
                Err(e) => faults.push(format!("{what} {name} merge={merge}: {e}")),
                Ok(r) => {
                    let defects = r.check(&tol());
                    let v = mass_properties(&r, 1e-11).unwrap().volume;
                    if !defects.is_empty() || (v - expected).abs() > 1e-9 * expected.max(1.0) {
                        faults.push(format!(
                            "{what} {name} merge={merge}: {v} expected {expected} {defects:?}"
                        ));
                    }
                }
            }
        }
    }
}

#[test]
fn rounded_pockets() {
    let plate = block([0.0; 3], [60.0, 40.0, 12.0]);
    let corner = (4.0 - PI) / 4.0 * 25.0;
    let mut faults = Vec::new();
    for (what, round) in [
        ("one", [true, false, false, false]),
        ("two", [true, true, false, false]),
        ("opposite", [true, false, true, false]),
        ("four", [true; 4]),
    ] {
        let n = round.iter().filter(|r| **r).count() as f64;
        for (place, lo, hi) in [
            ("inside", [10.0, 10.0], [30.0, 30.0]),
            ("corner", [0.0, 0.0], [30.0, 20.0]),
            ("edge", [0.0, 10.0], [30.0, 30.0]),
        ] {
            let p = rounded(lo, hi, 5.0, round);
            let area = (hi[0] - lo[0]) * (hi[1] - lo[1]) - n * corner;
            for (depth, z0, z1) in [
                ("pocket", 8.0, 12.0),
                ("over", 8.0, 14.0),
                ("through", 0.0, 12.0),
            ] {
                let tool = prism(&p, z0, z1);
                let common = area * (z1.min(12.0) - z0);
                all_three(
                    &format!("{what} {place} {depth}"),
                    &plate,
                    &tool,
                    common,
                    &mut faults,
                );
            }
        }
    }
    // A slot: two lines and two half circles.
    let slot = {
        let (l, r) = (DVec2::new(20.0, 20.0), DVec2::new(40.0, 20.0));
        let half = |c: DVec2, from: f64, e: u64| {
            let circle = Circle2::new(c, DVec2::X, 5.0, false).unwrap();
            ProfileCurve::new(Curve2::Circle(circle), Interval::new(from, from + PI), e)
        };
        Profile {
            outer: vec![
                ProfileCurve::segment(l - DVec2::Y * 5.0, r - DVec2::Y * 5.0, 0).unwrap(),
                half(r, 1.5 * PI, 1),
                ProfileCurve::segment(r + DVec2::Y * 5.0, l + DVec2::Y * 5.0, 2).unwrap(),
                half(l, FRAC_PI_2, 3),
            ],
            holes: Vec::new(),
        }
    };
    for (depth, z0) in [("pocket", 8.0), ("through", 0.0)] {
        let common = (200.0 + 25.0 * PI) * (12.0 - z0);
        all_three(
            &format!("slot {depth}"),
            &plate,
            &prism(&slot, z0, 12.0),
            common,
            &mut faults,
        );
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Face, edge and vertex counts.
fn counts(b: &Body) -> [usize; 3] {
    [b.face_ids().len(), b.edge_ids().len(), b.vertex_ids().len()]
}

#[test]
fn a_through_slot_leaves_no_divided_edges() {
    let plate = block([0.0; 3], [60.0, 40.0, 12.0]);
    let merging = BooleanOptions {
        merge_faces: true,
        ..BooleanOptions::default()
    };
    // Flush with the top, and standing out of it.
    for z1 in [12.0, 14.0] {
        let tool = block([-5.0, 15.0, 8.0], [70.0, 10.0, z1 - 8.0]);
        let r = subtract(&plate, &tool, &tol(), &merging).unwrap();
        assert!(r.check(&tol()).is_empty());
        assert_eq!(counts(&r), [10, 24, 16]);
        // Filling the slot again gives the block back.
        let fill = block([0.0, 15.0, 8.0], [60.0, 10.0, 4.0]);
        let whole = union(&r, &fill, &tol(), &merging).unwrap();
        assert_eq!(counts(&whole), [6, 12, 8]);
    }
}
