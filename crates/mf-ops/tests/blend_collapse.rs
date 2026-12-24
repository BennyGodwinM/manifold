//! Blends whose trim lines meet: a face narrowed, used up exactly (chamfers
//! leave a ridge or a point, fillets are refused) or overlapped (refused).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod blend_common;

use blend_common::*;
use mf_ops::Cause;
use mf_ops::{ChamferSpec, chamfer_edges, fillet_edges, primitives};
use mf_topo::{Body, EdgeId};

/// A rib 6 wide, 20 long and 10 high.
fn rib() -> Body {
    primitives::block(at([0.0; 3]), 6.0, 20.0, 10.0, &tol()).unwrap()
}

fn edges(body: &Body, at: &[[f64; 3]]) -> Vec<EdgeId> {
    at.iter().map(|&p| edge_at(body, p)).collect()
}

const LONG: [[f64; 3]; 2] = [[0.0, 10.0, 10.0], [6.0, 10.0, 10.0]];
const TOP: [[f64; 3]; 4] = [
    [0.0, 10.0, 10.0],
    [6.0, 10.0, 10.0],
    [3.0, 0.0, 10.0],
    [3.0, 20.0, 10.0],
];

/// Chamfers `d` on the edges at `p` and checks the volume and face, edge and
/// vertex counts.
#[track_caller]
fn cut(what: &str, body: &Body, p: &[[f64; 3]], d: f64, volume: f64, counts: [usize; 3]) {
    let out = chamfer(body, &edges(body, p), ChamferSpec::Distance(d));
    let v = mf_ops::mass_properties(&out, 1e-11).unwrap().volume;
    println!("{what}: volume {v} (expected {volume})");
    assert!((v - volume).abs() <= 1e-9 * volume, "{what}: {v}");
    let found = [
        out.face_ids().len(),
        out.edge_ids().len(),
        out.vertex_ids().len(),
    ];
    assert_eq!(found, counts, "{what}");
    all_named(&out);
}

#[test]
fn a_narrowed_face() {
    // Mitred all round, leaving a top of 2 by 16.
    let volume = 960.0 + 440.0 / 3.0;
    cut("narrowed", &rib(), &TOP, 2.0, volume, [10, 20, 12]);
}

#[test]
fn two_chamfers_leave_a_ridge() {
    cut("long ridge", &rib(), &LONG, 3.0, 1020.0, [7, 15, 10]);
    let upright = [[0.0, 0.0, 5.0], [6.0, 0.0, 5.0]];
    cut("upright ridge", &rib(), &upright, 3.0, 1110.0, [7, 15, 10]);
}

#[test]
fn four_chamfers_leave_a_ridge_or_a_point() {
    // A hipped roof on the rib and a pyramid on a square post.
    cut("hipped", &rib(), &TOP, 3.0, 1002.0, [9, 17, 10]);
    let post = primitives::block(at([0.0; 3]), 6.0, 6.0, 10.0, &tol()).unwrap();
    let top = [
        [0.0, 3.0, 10.0],
        [6.0, 3.0, 10.0],
        [3.0, 0.0, 10.0],
        [3.0, 6.0, 10.0],
    ];
    cut("pyramid", &post, &top, 3.0, 288.0, [9, 16, 9]);
}

/// The width the two blends of a refused pair overlap by.
fn overlap(e: &mf_ops::OpsError) -> Option<f64> {
    match e {
        mf_ops::OpsError::InvalidInput {
            reason: mf_ops::Reason::BlendsOverlap { over, .. },
            ..
        } => Some(over.0),
        _ => None,
    }
}

#[test]
fn overlapping_blends_say_by_how_much() {
    let b = rib();
    let long = edges(&b, &LONG);
    let spec = ChamferSpec::Distance(4.0);
    let e = chamfer_edges(&b, &long, spec, &tol(), &options()).unwrap_err();
    assert_eq!(overlap(&e), Some(2.0), "{e}");
    let spec = ChamferSpec::TwoDistances(1.0, 5.5);
    let e = chamfer_edges(&b, &long, spec, &tol(), &options());
    if let Err(e) = e {
        assert_eq!(Cause::ops(&e).code(), "ops.blend.overlap", "{e}");
    }
    let e = fillet_edges(&b, &long, 4.0, &tol(), &options()).unwrap_err();
    assert_eq!(overlap(&e), Some(2.0), "{e}");
    let e = fillet_edges(&b, &long, 3.0, &tol(), &options()).unwrap_err();
    assert_eq!(Cause::ops(&e).code(), "ops.blend.face_used_up", "{e}");
}
