//! References to faces and edges survive changes to the features they were
//! picked on; offset planes; the point of a hole.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use common::*;
use mf_doc::{SubRef, Value as DocValue};
use mf_session::{NodeId, Report, Session};
use serde_json::{Value, json};

const BODY: NodeId = NodeId(5);

#[track_caller]
fn good(s: &mut Session, id: &str, args: Value) -> Report {
    let r = run(s, id, args);
    assert!(r.errors.is_empty(), "{id}: {:?}", r.errors);
    assert!(r.warnings.is_empty(), "{id}: {:?}", r.warnings);
    r
}

#[track_caller]
fn volume(s: &mut Session, want: f64, what: &str) {
    let got = s.mass_of(BODY).unwrap().volume;
    assert!(
        (got - want).abs() <= 1e-9 * want,
        "{what}: {got}, hand {want}"
    );
}

/// The ops of a closed polygon from point 0.
fn polygon(corners: &[[f64; 2]]) -> Vec<Value> {
    let n = corners.len();
    let points = corners
        .iter()
        .map(|at| json!({ "op": "add_point", "at": at }));
    let lines = (0..n).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % n }));
    points.chain(lines).collect()
}

/// A sketch on `support` holding one rectangle; returns the sketch.
fn rectangle(s: &mut Session, support: Value, lo: [f64; 2], hi: [f64; 2]) -> u64 {
    let sketch = good(s, "sketch.create", json!({ "support": support }))
        .node
        .unwrap()
        .0;
    let ops = polygon(&[lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]);
    good(s, "sketch.edit", json!({ "node": sketch, "ops": ops }));
    sketch
}

fn feature(s: &mut Session, kind: &str, params: Value) -> u64 {
    let r = insert(s, kind, params);
    assert!(r.errors.is_empty(), "{kind}: {:?}", r.errors);
    assert!(r.warnings.is_empty(), "{kind}: {:?}", r.warnings);
    r.node.unwrap().0
}

struct Part {
    s: Session,
    pad: u64,
    fillet: u64,
    hole: u64,
    side_sketch: u64,
}

/// A 40 x 30 x 20 pad, a fillet on the upright edge at the origin, a 6 mm
/// hole picked on the top face and a 10 x 5 x 4 pocket sketched on the side
/// face x = 40, both picked while the fillet's solid was on screen.
fn part() -> Part {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "Refs" }));
    let base = rectangle(&mut s, json!(2), [0.0, 0.0], [40.0, 30.0]);
    let pad = feature(&mut s, "part.pad", json!({ "profile": base, "length": 20 }));
    // The lines are entities 4 to 7: y = 0, x = 40, y = 30, x = 0.
    let edge = json!({ "node": pad, "edge": { "faces": [
        { "role": "side", "element": 7 }, { "role": "side", "element": 4 }] } });
    let fillet = feature(
        &mut s,
        "part.fillet",
        json!({ "edges": [edge], "radius": 4 }),
    );
    let top = json!({ "node": fillet, "face": { "feature": pad, "role": "end_cap" } });
    let r = good(
        &mut s,
        "hole.create",
        json!({ "support": top, "point": [30, 20, 20], "diameter": 6, "extent": "through_all" }),
    );
    let hole = r.node.unwrap().0;
    let side = json!({ "node": fillet, "face": { "feature": pad, "role": "side", "element": 5 } });
    let side_sketch = rectangle(&mut s, side, [10.0, 5.0], [20.0, 10.0]);
    feature(
        &mut s,
        "part.pocket",
        json!({ "profile": side_sketch, "length": 4 }),
    );
    Part {
        s,
        pad,
        fillet,
        hole,
        side_sketch,
    }
}

const PAD: f64 = 24_000.0;
const HOLE: f64 = PI * 9.0 * 20.0;
const POCKET: f64 = 200.0;

fn fillet(r: f64) -> f64 {
    (1.0 - PI / 4.0) * r * r * 20.0
}

fn whole(r: f64) -> f64 {
    PAD - fillet(r) - HOLE - POCKET
}

fn support(s: &Session, node: u64) -> SubRef {
    let doc = s.active().unwrap().document();
    match doc.node(NodeId(node)).unwrap().params.value("support") {
        Some(DocValue::SubShape(r)) => r.clone(),
        other => panic!("no sub-shape support: {other:?}"),
    }
}

fn suppress(s: &mut Session, node: u64, on: bool) -> Report {
    run(
        s,
        "feature.suppress",
        json!({ "node": node, "suppressed": on }),
    )
}

#[test]
fn a_new_reference_names_the_generating_feature() {
    let part = part();
    assert_eq!(support(&part.s, part.hole).node.0, part.pad);
    assert_eq!(support(&part.s, part.side_sketch).node.0, part.pad);
}

#[test]
fn changing_the_features_between_keeps_later_references() {
    let mut p = part();
    volume(&mut p.s, whole(4.0), "built");
    let x = p.fillet;

    good(&mut p.s, "feature.suppress", json!({ "node": x }));
    volume(&mut p.s, PAD - HOLE - POCKET, "fillet suppressed");
    good(
        &mut p.s,
        "feature.suppress",
        json!({ "node": x, "suppressed": false }),
    );
    volume(&mut p.s, whole(4.0), "fillet restored");

    good(&mut p.s, "feature.delete", json!({ "node": x }));
    volume(&mut p.s, PAD - HOLE - POCKET, "fillet deleted");
    good(&mut p.s, "edit.undo", json!({}));
    volume(&mut p.s, whole(4.0), "delete undone");

    // Body order: sketch, pad, fillet, hole sketch, hole, sketch, pocket.
    good(
        &mut p.s,
        "feature.reorder",
        json!({ "node": x, "index": 4 }),
    );
    let doc = p.s.active().unwrap().document();
    assert_eq!(doc.previous_feature(NodeId(x)), Some(NodeId(p.hole)));
    volume(&mut p.s, whole(4.0), "fillet after the hole");

    good(
        &mut p.s,
        "feature.set_param",
        json!({ "node": x, "name": "radius", "value": 6 }),
    );
    volume(&mut p.s, whole(6.0), "radius 6");

    // The hole cannot go before the feature that made its face.
    let refused = fail(
        &mut p.s,
        "feature.reorder",
        json!({ "node": p.hole, "index": 0 }),
    );
    assert!(refused.contains("cannot come before"), "{refused}");
}

#[test]
fn a_missing_generating_feature_is_named_and_comes_back_clean() {
    let mut p = part();
    let r = suppress(&mut p.s, p.pad, true);
    let message = &r
        .errors
        .iter()
        .find(|e| e.node.0 == p.fillet)
        .unwrap()
        .message;
    assert!(message.contains("edge"), "{message}");
    assert!(
        message.contains("feature 'Pad.1' is suppressed"),
        "{message}"
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    // Without the fillet, the hole and the sketch name their faces themselves.
    let r = suppress(&mut p.s, p.fillet, true);
    // The first of them says so; those behind it wait for it.
    let first = &r
        .errors
        .iter()
        .find(|e| !e.message.starts_with("depends on"))
        .unwrap();
    assert_eq!(first.node.0, p.hole - 1, "{:?}", r.errors);
    assert!(first.message.contains("end face"), "{}", first.message);
    assert!(
        first.message.contains("feature 'Pad.1' is suppressed"),
        "{}",
        first.message
    );
    for node in [p.hole, p.side_sketch] {
        assert!(r.errors.iter().any(|e| e.node.0 == node), "{:?}", r.errors);
    }
    suppress(&mut p.s, p.fillet, false);
    let r = suppress(&mut p.s, p.pad, false);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    volume(&mut p.s, whole(4.0), "pad restored");

    // Deleting it leaves the consumers, which say so; the file still loads.
    let r = run(
        &mut p.s,
        "feature.delete",
        json!({ "node": p.pad, "dependents": "keep" }),
    );
    let gone = format!("feature #{} was deleted", p.pad);
    assert!(
        r.errors.iter().any(|e| e.message.contains(&gone)),
        "{:?}",
        r.errors
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.mfd");
    run(&mut p.s, "doc.save_as", json!({ "path": path }));
    let mut again = session();
    again.open(&path).unwrap();
    let r = run(&mut again, "doc.design_mode", json!({}));
    assert!(
        r.errors.iter().any(|e| e.message.contains(&gone)),
        "{:?}",
        r.errors
    );
}

/// Rewrites the supports of a saved part to record `node`, as files written
/// before references named the generating feature did.
fn as_old_file(path: &Path, nodes: &[u64], node: u64) {
    let loaded = mf_doc::load_document(path).unwrap();
    let mut doc = loaded.document;
    for &consumer in nodes {
        let consumer = NodeId(consumer);
        let params = &doc.node(consumer).unwrap().params;
        let Some(DocValue::SubShape(mut r)) = params.value("support").cloned() else {
            panic!("no support");
        };
        r.node = NodeId(node);
        doc.transact("old", |tx| {
            tx.set_param(consumer, "support", DocValue::SubShape(r))
        })
        .unwrap();
    }
    mf_doc::save_document(path, &doc, &loaded.extra_sections).unwrap();
}

#[test]
fn a_reference_stored_the_old_way_still_resolves() {
    let mut p = part();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.mfd");
    run(&mut p.s, "doc.save_as", json!({ "path": path }));
    let hole_sketch = p.hole - 1;
    let consumers = [p.hole, hole_sketch, p.side_sketch];
    as_old_file(&path, &consumers, p.fillet);

    let mut s = session();
    s.open(&path).unwrap();
    good(&mut s, "doc.design_mode", json!({}));
    assert_eq!(support(&s, p.hole).node.0, p.fillet);
    volume(&mut s, whole(4.0), "old file");
    good(&mut s, "feature.suppress", json!({ "node": p.fillet }));
    volume(&mut s, PAD - HOLE - POCKET, "old file, fillet suppressed");
    good(
        &mut s,
        "feature.suppress",
        json!({ "node": p.fillet, "suppressed": false }),
    );
    good(&mut s, "feature.delete", json!({ "node": p.fillet }));
    volume(&mut s, PAD - HOLE - POCKET, "old file, fillet deleted");
}

/// Pad of height `Height`, a plane offset from xy by `Height/2`, a sketch on
/// it and a 10 x 10 pocket of depth 3 downwards from it.
fn offset_part(s: &mut Session) -> u64 {
    run(s, "doc.new_part", json!({ "name": "Offset" }));
    run(
        s,
        "param.create",
        json!({ "name": "Height", "type": "length", "value": "20mm" }),
    );
    let base = rectangle(s, json!(2), [0.0, 0.0], [40.0, 30.0]);
    let pad = feature(s, "part.pad", json!({ "profile": base, "length": 1 }));
    good(
        s,
        "feature.set_formula",
        json!({ "node": pad, "param": "length", "formula": "Height" }),
    );
    let plane = feature(s, "ref.plane", json!({ "reference": 2 }));
    good(
        s,
        "feature.set_formula",
        json!({ "node": plane, "param": "offset", "formula": "Height / 2" }),
    );
    let sketch = rectangle(s, json!(plane), [5.0, 5.0], [15.0, 15.0]);
    feature(s, "part.pocket", json!({ "profile": sketch, "length": 3 }));
    plane
}

fn frame_height(s: &mut Session, sketch: &str) -> f64 {
    let id = node(s, sketch).0;
    let data = good(s, "sketch.frame", json!({ "node": id })).data;
    data["frame"]["origin"][2].as_f64().unwrap()
}

#[test]
fn an_offset_plane_follows_its_formula() {
    let mut s = session();
    let plane = offset_part(&mut s);
    let cut = 300.0;
    // The pocket is a void inside the pad: centroid tells where it is.
    let check = |s: &mut Session, height: f64| {
        let want = 1200.0 * height - cut;
        volume(s, want, "offset plane");
        assert_eq!(frame_height(s, "Sketch.2"), height / 2.0);
        let z = s.mass_of(BODY).unwrap().centroid[2];
        let hand = (1200.0 * height * height / 2.0 - cut * (height / 2.0 - 1.5)) / want;
        assert!((z - hand).abs() < 1e-9, "{z} {hand}");
    };
    check(&mut s, 20.0);
    good(
        &mut s,
        "param.set",
        json!({ "name": "Height", "value": "32mm" }),
    );
    check(&mut s, 32.0);
    good(
        &mut s,
        "feature.set_param",
        json!({ "node": plane, "name": "reverse", "value": true }),
    );
    // Below the part, the pocket removes nothing.
    volume(&mut s, 1200.0 * 32.0, "reversed");
    good(&mut s, "edit.undo", json!({}));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("offset.mfd");
    run(&mut s, "doc.save_as", json!({ "path": path }));
    let mut again = session();
    again.open(&path).unwrap();
    good(&mut again, "doc.design_mode", json!({}));
    check(&mut again, 32.0);
    assert_eq!(again.tree().unwrap(), s.tree().unwrap());
    let doc = |s: &Session| {
        let doc = s.active().unwrap().document();
        doc.nodes().map(|n| n.params.clone()).collect::<Vec<_>>()
    };
    assert_eq!(doc(&again), doc(&s));
}

#[test]
fn a_plane_offset_from_a_face_follows_the_face() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "Face" }));
    let base = rectangle(&mut s, json!(2), [0.0, 0.0], [40.0, 30.0]);
    let pad = feature(&mut s, "part.pad", json!({ "profile": base, "length": 20 }));
    let top = json!({ "node": pad, "face": { "role": "end_cap" } });
    let plane = feature(
        &mut s,
        "ref.plane",
        json!({ "reference": top, "offset": 5 }),
    );
    let sketch = rectangle(&mut s, json!(plane), [5.0, 5.0], [15.0, 15.0]);
    assert_eq!(frame_height(&mut s, "Sketch.2"), 25.0);
    good(
        &mut s,
        "feature.set_param",
        json!({ "node": pad, "name": "length", "value": 30 }),
    );
    assert_eq!(frame_height(&mut s, "Sketch.2"), 35.0);
    assert!(sketch > plane);
}

fn golden_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v3_offset_plane.mfd")
}

/// Writes the golden file once; it is never regenerated.
#[test]
#[ignore = "writes the golden file when it does not exist"]
fn write_golden() {
    let path = golden_path();
    assert!(!path.exists(), "golden files are never regenerated");
    let mut s = session();
    offset_part(&mut s);
    run(&mut s, "doc.save_as", json!({ "path": path }));
}

#[test]
fn golden_offset_plane_opens_as_saved() {
    let mut s = session();
    s.open(&golden_path()).unwrap();
    assert_eq!(s.features().evaluation_count(), 0);
    good(&mut s, "doc.design_mode", json!({}));
    volume(&mut s, 1200.0 * 20.0 - 300.0, "golden");
    assert_eq!(frame_height(&mut s, "Sketch.2"), 10.0);
}

#[test]
fn a_hole_point_follows_its_constraints() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "Hole" }));
    run(
        &mut s,
        "param.create",
        json!({ "name": "X", "type": "length", "value": "10mm" }),
    );
    let base = rectangle(&mut s, json!(2), [0.0, 0.0], [40.0, 20.0]);
    let pad = feature(&mut s, "part.pad", json!({ "profile": base, "length": 12 }));
    let top = json!({ "node": pad, "face": { "role": "end_cap" } });
    let r = good(
        &mut s,
        "hole.create",
        json!({ "support": top, "point": [10, 10, 12], "diameter": 6, "extent": "through_all" }),
    );
    let sketch = r.node.unwrap().0 - 1;
    // A construction origin and construction line dimension the point.
    let ops = json!([
        { "op": "add_point", "at": [0, 10] },
        { "op": "set_construction", "entity": 1, "on": true },
        { "op": "add_constraint", "kind": { "Fix": { "entity": 1, "values": [0, 10] } } },
        { "op": "add_line", "start": 1, "end": 0 },
        { "op": "set_construction", "entity": 2, "on": true },
        { "op": "add_constraint", "kind": { "Horizontal": { "line": 2 } } },
        { "op": "add_constraint", "kind": { "Length": { "line": 2, "value": 10 } } },
    ]);
    good(&mut s, "sketch.edit", json!({ "node": sketch, "ops": ops }));
    good(
        &mut s,
        "sketch.set_formula",
        json!({ "node": sketch, "constraint": 2, "formula": "X" }),
    );
    let tool = PI * 9.0 * 12.0;
    let check = |s: &mut Session, x: f64| {
        volume(s, 9600.0 - tool, "hole");
        let got = s.mass_of(BODY).unwrap().centroid[0];
        let hand = (9600.0 * 20.0 - tool * x) / (9600.0 - tool);
        assert!((got - hand).abs() < 1e-9, "{got} {hand}");
    };
    check(&mut s, 10.0);
    good(&mut s, "param.set", json!({ "name": "X", "value": "30mm" }));
    check(&mut s, 30.0);
    // A second point that is not construction is refused by name.
    let r = run(
        &mut s,
        "sketch.edit",
        json!({ "node": sketch, "ops": [{ "op": "add_point", "at": [1, 1] }] }),
    );
    assert!(
        r.errors
            .iter()
            .any(|e| e.message.contains("'Sketch.2'") && e.message.contains("not 2")),
        "{:?}",
        r.errors
    );
}
