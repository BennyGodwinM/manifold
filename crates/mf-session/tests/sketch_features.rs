//! Sketches and the features built from them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;
use std::path::PathBuf;

use common::*;
use mf_session::{NodeId, Report, Session, TreeState};
use serde_json::{Value, json};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{a} != {b}");
}

#[track_caller]
fn mass(s: &mut Session, id: NodeId, volume: f64, area: f64) {
    let m = s.mass_of(id).unwrap();
    close(m.volume, volume);
    if area > 0.0 {
        close(m.area, area);
    }
}

fn script_lines() -> Vec<(String, Value)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/scripts/sketch_pads.jsonl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            (v["id"].as_str().unwrap().to_owned(), v["args"].clone())
        })
        .collect()
}

#[track_caller]
fn good(r: &Report) {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[track_caller]
fn error_of(r: &Report, id: NodeId) -> String {
    let found = r.errors.iter().find(|e| e.node == id);
    found.expect("an error on the node").message.clone()
}

/// Runs the first `steps` lines of the script.
fn plate(steps: usize) -> (Session, Vec<Report>) {
    let mut s = session();
    let mut reports = Vec::new();
    for (id, args) in script_lines().into_iter().take(steps) {
        let r = run(&mut s, &id, args);
        good(&r);
        reports.push(r);
    }
    (s, reports)
}

fn centre_of_circle(s: &mut Session, sketch: NodeId) -> [f64; 3] {
    let data = run(s, "sketch.measure", json!({ "node": sketch.0 })).data;
    let f = |key: &str, i: usize| data["frame"][key][i].as_f64().unwrap();
    [0, 1, 2].map(|i| f("origin", i) + 40.0 * f("x", i) + 25.0 * f("y", i))
}

#[test]
fn script_two_pads() {
    let (mut s, reports) = plate(3);
    let solve = &reports[2].data["solve"];
    assert_eq!(solve["status"], "solved");
    assert_eq!(solve["degrees_of_freedom"], 0);
    assert_eq!(
        reports[2].data["created"]["entities"],
        json!([0, 1, 2, 3, 4, 5, 6, 7])
    );

    let lines = script_lines();
    for (id, args) in &lines[3..4] {
        good(&run(&mut s, id, args.clone()));
    }
    let body = node(&s, "PartBody");
    mass(&mut s, body, 80_000.0, 2.0 * 4_000.0 + 260.0 * 20.0);

    for (id, args) in &lines[5..8] {
        good(&run(&mut s, id, args.clone()));
    }
    mass(&mut s, body, 80_000.0 + 1_500.0 * PI, 0.0);
    let second = NodeId(8);
    let before = centre_of_circle(&mut s, second);
    assert_eq!(before, [40.0, 25.0, 20.0]);

    let r = run(&mut s, "sketch.edit", lines[9].1.clone());
    good(&r);
    mass(&mut s, body, 100_000.0 + 1_500.0 * PI, 0.0);
    assert_eq!(centre_of_circle(&mut s, second), before);
    let tree = s.tree().unwrap();
    // Consumed sketches are hidden.
    for name in ["Sketch.1", "Sketch.2"] {
        let t = find(&tree, name).unwrap();
        assert_eq!(t.state, TreeState::Ok, "{name}: {:?}", t.message);
        assert!(!t.visible, "{name}");
    }

    run(&mut s, "edit.undo", json!({}));
    mass(&mut s, body, 80_000.0 + 1_500.0 * PI, 0.0);
}

/// A part with one sketch on the xy plane (node 6).
fn sketch_part(ops: Value) -> Session {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    run(&mut s, "sketch.create", json!({ "support": 2 }));
    good(&run(
        &mut s,
        "sketch.edit",
        json!({ "node": 6, "ops": ops }),
    ));
    s
}

/// Points and lines of a closed polygon, starting at entity `first`.
fn polygon(points: &[[f64; 2]], first: u64) -> Vec<Value> {
    let n = points.len() as u64;
    let mut ops: Vec<Value> = points
        .iter()
        .map(|p| json!({ "op": "add_point", "at": p }))
        .collect();
    ops.extend(
        (0..n).map(|i| json!({ "op": "add_line", "start": first + i, "end": first + (i + 1) % n })),
    );
    ops
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64, first: u64) -> Vec<Value> {
    polygon(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], first)
}

/// Profile x 10..20, y 0..5 (entities 0..8) and a construction line on the y
/// axis (entity 10).
fn ring_sketch() -> Session {
    let mut ops = rectangle(10.0, 0.0, 20.0, 5.0, 0);
    ops.extend([
        json!({ "op": "add_point", "at": [0, 0] }),
        json!({ "op": "add_point", "at": [0, 1] }),
        json!({ "op": "add_line", "start": 8, "end": 9 }),
        json!({ "op": "set_construction", "entity": 10, "on": true }),
    ]);
    sketch_part(json!(ops))
}

#[test]
fn shaft_against_pappus() {
    let mut s = ring_sketch();
    let r = insert(&mut s, "part.shaft", json!({ "profile": 6, "axis": 10 }));
    good(&r);
    let body = node(&s, "PartBody");
    // Area 50 at radius 15, perimeter 30 at radius 15.
    mass(&mut s, body, 2.0 * PI * 15.0 * 50.0, 2.0 * PI * 15.0 * 30.0);
    let shaft = r.node.unwrap().0;
    let quarter = json!({ "node": shaft, "name": "first_angle", "value": PI / 2.0 });
    good(&run(&mut s, "feature.set_param", quarter));
    mass(
        &mut s,
        body,
        PI / 2.0 * 15.0 * 50.0,
        PI / 2.0 * 15.0 * 30.0 + 2.0 * 50.0,
    );
    // The same turn split over both sides.
    let halves = json!({ "node": shaft, "params":
        { "first_angle": PI / 4.0, "second_angle": PI / 4.0 } });
    good(&run(&mut s, "feature.set_params", halves));
    mass(&mut s, body, PI / 2.0 * 15.0 * 50.0, 0.0);
}

#[test]
fn shaft_axis_choices() {
    let mut s = ring_sketch();
    let e = fail(
        &mut s,
        "feature.insert",
        json!({ "kind": "part.shaft", "params": { "profile": 6 } }),
    );
    assert!(e.contains("axis"), "{e}");
    let r = insert(&mut s, "part.shaft", json!({ "profile": 6, "axis": 0 }));
    let e = &error_of(&r, r.node.unwrap());
    assert!(e.contains("not a line"), "{e}");
    run(&mut s, "edit.undo", json!({}));
}

#[test]
fn pad_options_and_loop_choice() {
    let mut ops = rectangle(0.0, 0.0, 10.0, 10.0, 0);
    ops.extend(rectangle(20.0, 0.0, 24.0, 4.0, 8));
    let mut s = sketch_part(json!(ops));
    let r = insert(&mut s, "part.pad", json!({ "profile": 6 }));
    good(&r);
    let body = node(&s, "PartBody");
    let pad = r.node.unwrap().0;
    mass(&mut s, body, 1_000.0 + 160.0, 0.0);
    let set = |s: &mut Session, params: Value| {
        run(
            s,
            "feature.set_params",
            json!({ "node": pad, "params": params }),
        )
    };
    // Entity 12 is a line of the small square.
    good(&set(&mut s, json!({ "loops": [12], "mirrored": true })));
    mass(&mut s, body, 16.0 * 20.0, 0.0);
    good(&set(
        &mut s,
        json!({ "mirrored": false, "second_length": 5, "reverse": true }),
    ));
    mass(&mut s, body, 16.0 * 15.0, 0.0);
    let r = set(&mut s, json!({ "loops": [99] }));
    assert!(error_of(&r, NodeId(pad)).contains("#99"), "{:?}", r.errors);
}

#[test]
fn pocket_removes_material() {
    // Pad: x 10..20, y 0..5, z 0..20 (volume 1,000).
    let mut s = ring_sketch();
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 20 }),
    ));
    let body = node(&s, "PartBody");
    // A pocket goes into the material behind the sketch plane; there is none
    // there, so the solid is unchanged.
    let r = insert(&mut s, "part.pocket", json!({ "profile": 6, "length": 5 }));
    good(&r);
    let pocket = r.node.unwrap().0;
    mass(&mut s, body, 1_000.0, 0.0);
    // Reversed it takes the first 5 of the pad, all four walls flush.
    let reversed = json!({ "node": pocket, "name": "reverse", "value": true });
    good(&run(&mut s, "feature.set_param", reversed));
    mass(&mut s, body, 750.0, 2.0 * 50.0 + 30.0 * 15.0);
    // A pad after it builds on the result: a separate 1-thick lump at the base.
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 1 }),
    ));
    mass(&mut s, body, 800.0, 0.0);
    // A pocket through everything is an error and the body keeps its solid.
    let all = insert(
        &mut s,
        "part.pocket",
        json!({ "profile": 6, "length": 50, "reverse": true }),
    );
    let e = error_of(&all, all.node.unwrap());
    assert!(e.contains("whole solid"), "{e}");
    mass(&mut s, body, 800.0, 0.0);
}

#[test]
fn groove_removes_material() {
    // The pad's section x 10..20, y 0..5 turned about the y axis cuts away
    // everything of the pad within radius 20 of that axis.
    let mut s = ring_sketch();
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 20 }),
    ));
    let body = node(&s, "PartBody");
    let r = insert(&mut s, "part.groove", json!({ "profile": 6, "axis": 10 }));
    good(&r);
    // 5 x (200 - integral of sqrt(400 - x2) from 10 to 20).
    let left = 1_000.0 - 1_000.0 * PI / 3.0 + 250.0 * 3f64.sqrt();
    mass(&mut s, body, left, 0.0);
}

/// A pad of one rectangle (entities 0..8) with a sketch on `face` of it.
fn on_face(face: Value) -> (Session, NodeId) {
    let mut s = sketch_part(json!(rectangle(0.0, 0.0, 30.0, 20.0, 0)));
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 10 }),
    ));
    let support = json!({ "node": 7, "face": face });
    let r = run(&mut s, "sketch.create", json!({ "support": support }));
    good(&r);
    (s, r.node.unwrap())
}

#[test]
fn moved_reference_reattaches_by_hint() {
    let (mut s, sketch) = on_face(json!({ "role": "end_cap" }));
    // A second rectangle far away splits the one end cap into two pieces.
    let ops = rectangle(100.0, 0.0, 110.0, 10.0, 8);
    let r = run(&mut s, "sketch.edit", json!({ "node": 6, "ops": ops }));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert_eq!(r.warnings[0].node, sketch);
    assert!(
        r.warnings[0].message.contains("re-attached"),
        "{:?}",
        r.warnings
    );
    let tree = s.tree().unwrap();
    let t = find(&tree, "Sketch.2").unwrap();
    assert_eq!(t.state, TreeState::Warning);
    assert!(t.message.as_ref().unwrap().contains("re-attached"));
    // The hint chose the piece the sketch was on.
    let data = run(&mut s, "sketch.measure", json!({ "node": sketch.0 })).data;
    assert_eq!(data["frame"]["origin"], json!([0.0, 0.0, 10.0]));

    let r = run(&mut s, "edit.undo", json!({}));
    good(&r);
    assert_eq!(
        find(&s.tree().unwrap(), "Sketch.2").unwrap().state,
        TreeState::Ok
    );
}

#[test]
fn lost_reference_names_feature_and_name() {
    // The face swept from line 5, the right side of the rectangle.
    let (mut s, sketch) = on_face(json!({ "role": "side", "element": 5 }));
    let ops = json!([
        { "op": "remove", "entity": 5 },
        { "op": "add_line", "start": 1, "end": 2 },
    ]);
    let r = run(&mut s, "sketch.edit", json!({ "node": 6, "ops": ops }));
    let error = r
        .errors
        .iter()
        .find(|e| e.node == sketch)
        .expect("an error");
    for part in ["no longer exists", "Sketch.2", "Pad.1 / side face 5"] {
        assert!(error.message.contains(part), "{part}: {}", error.message);
    }
    let r = run(&mut s, "edit.undo", json!({}));
    good(&r);
}

#[test]
fn references_are_checked_when_made() {
    let (mut s, _) = on_face(json!({ "role": "start_cap" }));
    for (support, expect) in [
        (
            json!({ "node": 7, "face": { "role": "side", "element": 99 } }),
            "does not exist",
        ),
        (
            json!({ "node": 6, "face": { "role": "end_cap" } }),
            "has no solid",
        ),
        (json!({ "node": 999, "face": { "role": "end_cap" } }), "999"),
        (json!({ "node": 7, "face": { "role": "lid" } }), "role"),
        (json!({ "node": 7 }), "give one of"),
    ] {
        let e = fail(&mut s, "sketch.create", json!({ "support": support }));
        assert!(e.contains(expect), "{expect}: {e}");
    }
    // An edge is not a support.
    let support = json!({ "node": 7, "edge": { "faces": [
        { "role": "end_cap" }, { "role": "side", "element": 4 } ] } });
    let r = run(&mut s, "sketch.create", json!({ "support": support }));
    assert!(
        error_of(&r, r.node.unwrap()).contains("planar face"),
        "{:?}",
        r.errors
    );
}

#[test]
fn a_straight_edge_is_an_axis() {
    let mut s = sketch_part(json!(rectangle(10.0, 0.0, 20.0, 5.0, 0)));
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 1 }),
    ));
    // The edge of the pad's start cap swept from the line at x = 10 lies in
    // the sketch plane.
    let axis = json!({ "node": 7, "edge": { "faces": [
        { "role": "start_cap" }, { "role": "side", "element": 7 } ] } });
    run(&mut s, "sketch.create", json!({ "support": 2 }));
    let mut ops = rectangle(30.0, 0.0, 40.0, 5.0, 0);
    ops.truncate(8);
    good(&run(
        &mut s,
        "sketch.edit",
        json!({ "node": 8, "ops": ops }),
    ));
    let r = insert(&mut s, "part.shaft", json!({ "profile": 8, "axis": axis }));
    good(&r);
    let body = node(&s, "PartBody");
    mass(&mut s, body, 50.0 + 2.0 * PI * 25.0 * 50.0, 0.0);
}

#[test]
fn support_errors() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    let e = fail(&mut s, "feature.insert", json!({ "kind": "sketch.sketch" }));
    assert!(e.contains("required"), "{e}");
    let c = insert(&mut s, "prim.cylinder", json!({})).node.unwrap();
    let support = json!({ "node": c.0, "name": { "Face": [c.0, 0, 0, 0] }, "point": [0, 0, 0] });
    let r = run(&mut s, "sketch.create", json!({ "support": support }));
    assert!(
        error_of(&r, r.node.unwrap()).contains("planar"),
        "{:?}",
        r.errors
    );
    // Conflicting constraints are a node error; a free sketch is not.
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "sketch.create", json!({ "support": 2 }));
    let sketch = node(&s, "Sketch.1");
    let ops = json!([
        { "op": "add_point", "at": [0, 0] },
        { "op": "add_point", "at": [10, 0] },
        { "op": "add_line", "start": 0, "end": 1 },
    ]);
    let r = run(
        &mut s,
        "sketch.edit",
        json!({ "node": sketch.0, "ops": ops }),
    );
    good(&r);
    assert!(
        r.data["solve"]["information"]
            .as_str()
            .unwrap()
            .contains("under-constrained")
    );
    let ops = json!([
        { "op": "add_constraint", "kind": { "Length": { "line": 2, "value": 5 } } },
        { "op": "add_constraint", "kind": { "Length": { "line": 2, "value": 7 } } },
    ]);
    let r = run(
        &mut s,
        "sketch.edit",
        json!({ "node": sketch.0, "ops": ops }),
    );
    assert_eq!(r.data["solve"]["status"], "conflicting");
    assert!(error_of(&r, sketch).contains("conflict"), "{:?}", r.errors);
}
