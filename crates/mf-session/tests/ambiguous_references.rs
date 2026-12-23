//! A reference that several pieces answer to equally well is an error on the
//! feature holding it, never a silent choice.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_session::{Report, Session};
use serde_json::{Value, json};

fn feature(s: &mut Session, kind: &str, params: Value) -> u64 {
    let r = insert(s, kind, params);
    assert!(r.errors.is_empty(), "{kind}: {:?}", r.errors);
    r.node.unwrap().0
}

fn rectangle(s: &mut Session, support: Value, lo: [f64; 2], hi: [f64; 2]) -> u64 {
    let sketch = run(s, "sketch.create", json!({ "support": support }))
        .node
        .unwrap()
        .0;
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    let points = corners
        .iter()
        .map(|at| json!({ "op": "add_point", "at": at }));
    let lines = (0..4).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % 4 }));
    let ops: Vec<Value> = points.chain(lines).collect();
    run(s, "sketch.edit", json!({ "node": sketch, "ops": ops }));
    sketch
}

/// A 40 x 30 x 20 pad.
fn pad() -> (Session, u64) {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "Split" }));
    let base = rectangle(&mut s, json!(2), [0.0, 0.0], [40.0, 30.0]);
    let pad = feature(&mut s, "part.pad", json!({ "profile": base, "length": 20 }));
    (s, pad)
}

/// Cuts a slot along x right across the top face, from `lo` to `hi` in y,
/// splitting it, the pad's two end walls' top edges and more.
fn slot_after(s: &mut Session, pad: u64, lo: f64, hi: f64) -> Report {
    run(s, "part.define_in_work", json!({ "node": pad }));
    let top = json!({ "node": pad, "face": { "feature": pad, "role": "end_cap" } });
    let sketch = rectangle(s, top, [-5.0, lo], [45.0, hi]);
    insert(s, "part.pocket", json!({ "profile": sketch, "length": 4 }))
}

/// A hole on the top face, its reference and its centre picked at `at`.
fn hole(s: &mut Session, pad: u64, at: [f64; 3]) -> u64 {
    let top = json!({ "node": pad, "face": { "feature": pad, "role": "end_cap" },
        "point": at });
    let r = run(
        s,
        "hole.create",
        json!({ "support": top, "point": at, "diameter": 4, "extent": "through_all" }),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r.node.unwrap().0
}

fn message_on(r: &Report, node: u64) -> &str {
    let found = r.errors.iter().find(|e| e.node.0 == node);
    &found
        .unwrap_or_else(|| panic!("no error on {node}: {:?}", r.errors))
        .message
}

#[test]
fn a_face_split_evenly_about_the_point_is_ambiguous_on_the_consumer() {
    let (mut s, pad) = pad();
    let hole = hole(&mut s, pad, [20.0, 15.0, 20.0]);
    let r = slot_after(&mut s, pad, 12.0, 18.0);
    let why = message_on(&r, hole);
    assert!(why.contains("ambiguous reference"), "{why}");
    assert!(why.contains("2 candidates"), "{why}");
    assert!(
        why.contains("Pad.1 / end face.1") && why.contains("Pad.1 / end face.2"),
        "{why}"
    );
    assert!(
        r.warnings.is_empty(),
        "nothing was picked: {:?}",
        r.warnings
    );
}

#[test]
fn a_point_nearer_one_piece_singles_it_out() {
    let (mut s, pad) = pad();
    let hole = hole(&mut s, pad, [20.0, 5.0, 20.0]);
    let r = slot_after(&mut s, pad, 12.0, 18.0);
    assert!(r.errors.iter().all(|e| e.node.0 != hole), "{:?}", r.errors);
    assert!(!r.warnings.is_empty(), "re-attaching is said");
}

#[test]
fn an_edge_split_evenly_about_the_point_is_ambiguous_on_the_consumer() {
    let (mut s, pad) = pad();
    // The top edge of the wall at x = 0 (sketch line 7), picked in its middle.
    let edge = json!({ "node": pad, "edge": { "faces": [
        { "role": "end_cap" }, { "role": "side", "element": 7 }] },
        "point": [0, 15, 20] });
    let edge = {
        let mut edge = edge;
        for face in edge["edge"]["faces"].as_array_mut().unwrap() {
            face["feature"] = json!(pad);
        }
        edge
    };
    let fillet = feature(
        &mut s,
        "part.fillet",
        json!({ "edges": [edge], "radius": 1 }),
    );
    let r = slot_after(&mut s, pad, 12.0, 18.0);
    let why = message_on(&r, fillet);
    assert!(why.contains("ambiguous reference"), "{why}");
    assert!(why.contains("the edge between Pad.1 /"), "{why}");
}

#[test]
fn a_reference_without_a_point_to_a_split_face_is_refused_with_the_candidates() {
    let (mut s, pad) = pad();
    let r = slot_after(&mut s, pad, 12.0, 18.0);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let pocket = r.node.unwrap().0;
    let top = json!({ "node": pocket, "face": { "feature": pad, "role": "end_cap" } });
    let why = fail(&mut s, "sketch.create", json!({ "support": top }));
    assert!(why.contains("ambiguous reference"), "{why}");
    assert!(
        why.contains("Pad.1 / end face.1") && why.contains("Pad.1 / end face.2"),
        "{why}"
    );
}
