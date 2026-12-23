//! `sketch.edit` and `sketch.measure`: every operation, rollback, undo, hostile
//! input, and files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::*;
use mf_session::{Report, Session};
use serde_json::{Value, json};

fn part() -> Session {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    run(
        &mut s,
        "sketch.create",
        json!({ "support": 2, "name": "S" }),
    );
    s
}

fn edit(s: &mut Session, ops: Value) -> Report {
    run(s, "sketch.edit", json!({ "node": 6, "ops": ops }))
}

/// The stored sketch of node 6.
fn data(s: &Session) -> String {
    let doc = s.active().unwrap().document();
    let node = doc.node(mf_session::NodeId(6)).unwrap();
    serde_json::to_string(&node.params.value("sketch")).unwrap()
}

/// Two lines meeting at a right angle: points 0 1 2, lines 3 4.
fn corner() -> Value {
    json!([
        { "op": "add_point", "at": [20, 0] },
        { "op": "add_point", "at": [0, 0] },
        { "op": "add_point", "at": [0, 20] },
        { "op": "add_line", "start": 0, "end": 1 },
        { "op": "add_line", "start": 1, "end": 2 },
    ])
}

fn ids(report: &Report, op: usize, key: &str) -> Vec<u64> {
    serde_json::from_value(report.data["ops"][op][key].clone()).unwrap()
}

/// Applies `ops` to a sketch holding `first`; the edit must succeed.
#[track_caller]
fn works(first: Value, ops: Value) -> (Session, Report) {
    let mut s = part();
    edit(&mut s, first);
    let r = edit(&mut s, ops);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.data["solve"]["status"], "solved");
    (s, r)
}

#[test]
fn creating_operations_return_their_ids() {
    let (_, r) = works(
        json!([]),
        json!([
            { "op": "add_point", "at": [0, 0] },
            { "op": "add_point", "at": [5, 0] },
            { "op": "add_point", "at": [0, 5] },
            { "op": "add_line", "start": 0, "end": 1 },
            { "op": "add_circle", "center": 0, "radius": 2 },
            { "op": "add_arc", "center": 0, "start": 1, "end": 2 },
            { "op": "add_ellipse", "center": 2, "radius_x": 3, "radius_y": 1, "angle": 0.5 },
            { "op": "add_spline", "points": [0, 1, 2] },
            { "op": "add_constraint", "kind": { "Horizontal": { "line": 3 } } },
            { "op": "add_constraint", "kind": { "Length": { "line": 3, "value": 5 } },
              "driving": false },
            { "op": "set_driving", "constraint": 1, "driving": true },
            { "op": "set_value", "constraint": 1, "value": 8 },
            { "op": "set_construction", "entity": 3, "on": true },
        ]),
    );
    for (op, id) in (0..8).zip(0..) {
        assert_eq!(ids(&r, op, "entities"), [id], "op {op}");
    }
    assert_eq!(ids(&r, 8, "constraints"), [0]);
    assert_eq!(ids(&r, 9, "constraints"), [1]);
    assert_eq!(r.data["created"]["constraints"], json!([0, 1]));
}

#[test]
fn editing_operations() {
    let cases = [
        json!({ "op": "trim", "entity": 3, "pick": [15, 0] }),
        json!({ "op": "extend", "entity": 3, "end": "end" }),
        json!({ "op": "break", "entity": 3, "at": [10, 0] }),
        json!({ "op": "fillet", "a": 3, "b": 4, "radius": 4 }),
        json!({ "op": "chamfer", "a": 3, "b": 4, "d1": 3, "d2": 3 }),
        json!({ "op": "offset", "entities": [3, 4], "distance": 2, "side": "left" }),
        json!({ "op": "offset", "entities": [3, 4], "distance": 2, "side": "right", "join": "arc" }),
        json!({ "op": "translate_copy", "entities": [3], "by": [0, 7] }),
        json!({ "op": "rotate_copy", "entities": [3], "center": [0, 0], "count": 2, "angle": 0.4 }),
        json!({ "op": "scale_copy", "entities": [3], "center": [0, 0], "factor": 2 }),
        json!({ "op": "drag", "point": 0, "to": [30, 1] }),
        json!({ "op": "remove", "entity": 4 }),
    ];
    // Extending needs something to reach: a line at x = 30.
    let target = [
        json!({ "op": "add_point", "at": [-30, -5] }),
        json!({ "op": "add_point", "at": [-30, 5] }),
        json!({ "op": "add_line", "start": 5, "end": 6 }),
    ];
    for case in cases {
        let mut first = corner().as_array().unwrap().clone();
        if case["op"] == "extend" || case["op"] == "trim" {
            first.extend(target.clone());
            if case["op"] == "trim" {
                // Something that crosses line 3 at x = 10.
                first.extend([
                    json!({ "op": "add_point", "at": [10, -5] }),
                    json!({ "op": "add_point", "at": [10, 5] }),
                    json!({ "op": "add_line", "start": 8, "end": 9 }),
                ]);
            }
        }
        let mut s = part();
        edit(&mut s, json!(first));
        let before = data(&s);
        let r = edit(&mut s, json!([case]));
        assert!(r.errors.is_empty(), "{case}: {:?}", r.errors);
        assert_ne!(data(&s), before, "{case}");
    }
    let (_, r) = works(
        json!([
            { "op": "add_point", "at": [0, -5] },
            { "op": "add_point", "at": [0, 5] },
            { "op": "add_line", "start": 0, "end": 1 },
            { "op": "add_point", "at": [3, 0] },
            { "op": "add_circle", "center": 3, "radius": 1 },
        ]),
        json!([{ "op": "mirror", "entities": [4], "axis": 2, "keep_symmetry": true }]),
    );
    assert!(!ids(&r, 0, "entities").is_empty());
    let (s, r) = works(
        json!([
            { "op": "add_point", "at": [0, 0] },
            { "op": "add_circle", "center": 0, "radius": 1 },
            { "op": "add_constraint", "kind": { "Radius": { "curve": 1, "value": 1 } } },
        ]),
        json!([{ "op": "remove", "constraint": 0 }]),
    );
    assert_eq!(r.data["solve"]["degrees_of_freedom"], 3);
    drop(s);
}

#[test]
fn a_failing_operation_rolls_back_the_whole_edit() {
    let mut s = part();
    edit(&mut s, corner());
    let before = data(&s);
    let ops = json!([
        { "op": "add_point", "at": [1, 1] },
        { "op": "add_line", "start": 0, "end": 77 },
        { "op": "add_point", "at": [2, 2] },
    ]);
    let e = fail(&mut s, "sketch.edit", json!({ "node": 6, "ops": ops }));
    assert!(e.contains("op 1 (add_line)"), "{e}");
    assert_eq!(data(&s), before);
}

#[test]
fn undo_and_redo_of_an_edit() {
    let mut s = part();
    let empty = data(&s);
    edit(&mut s, corner());
    let full = data(&s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(data(&s), empty);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(data(&s), full);
}

#[test]
fn hostile_operations_are_errors() {
    let mut s = part();
    edit(&mut s, corner());
    let before = data(&s);
    let cases = [
        json!(null),
        json!(5),
        json!("add_point"),
        json!({}),
        json!({ "op": 3 }),
        json!({ "op": "explode" }),
        json!({ "op": "add_point" }),
        json!({ "op": "add_point", "at": "here" }),
        json!({ "op": "add_point", "at": [1] }),
        json!({ "op": "add_point", "at": [1e308, 0] }),
        json!({ "op": "add_point", "at": [0, 0], "extra": true }),
        json!({ "op": "add_line", "start": -1, "end": 0 }),
        json!({ "op": "add_line", "start": 0, "end": 0 }),
        json!({ "op": "add_line", "start": 3, "end": 0 }),
        json!({ "op": "add_circle", "center": 0, "radius": -1 }),
        json!({ "op": "add_constraint", "kind": { "Nonsense": {} } }),
        json!({ "op": "add_constraint", "kind": { "Horizontal": { "line": 99 } } }),
        json!({ "op": "set_value", "constraint": 99, "value": 1 }),
        json!({ "op": "set_construction", "entity": 99, "on": true }),
        json!({ "op": "remove" }),
        json!({ "op": "remove", "entity": 0, "constraint": 0 }),
        json!({ "op": "remove", "entity": 123456789 }),
        json!({ "op": "trim", "entity": 0, "pick": [0, 0] }),
        json!({ "op": "fillet", "a": 3, "b": 3, "radius": 1 }),
        json!({ "op": "fillet", "a": 3, "b": 4, "radius": 1e9 }),
        json!({ "op": "offset", "entities": [], "distance": 1, "side": "left" }),
        json!({ "op": "rotate_copy", "entities": [], "center": [0, 0],
                "count": 1_000_000_000, "angle": 1 }),
        json!({ "op": "rotate_copy", "entities": [3], "center": [0, 0],
                "count": 1_000_000_000, "angle": 1 }),
        json!({ "op": "add_spline", "points": vec![0; 100_000] }),
        json!({ "op": "drag", "point": 3, "to": [0, 0] }),
    ];
    for case in cases {
        let e = fail(&mut s, "sketch.edit", json!({ "node": 6, "ops": [case] }));
        assert!(e.contains("op 0"), "{case}: {e}");
    }
    for args in [
        json!({ "node": 6 }),
        json!({ "node": 6, "ops": {} }),
        json!({ "node": 5, "ops": [] }),
        json!({ "node": 999, "ops": [] }),
        json!({ "node": 6, "ops": vec![json!({ "op": "add_point", "at": [0, 0] }); 10_001] }),
    ] {
        fail(&mut s, "sketch.edit", args);
    }
    // The sketch and the references of a feature reject junk too.
    for (name, value) in [
        ("sketch", json!("junk")),
        ("sketch", json!({ "entities": 5 })),
        ("support", json!(-3)),
        ("support", json!({ "node": 7, "face": 2 })),
    ] {
        fail(
            &mut s,
            "feature.set_param",
            json!({ "node": 6, "name": name, "value": value }),
        );
    }
    assert_eq!(data(&s), before);
}

#[test]
fn measure_reports_freedom_and_areas() {
    let mut s = part();
    let mut ops = corner().as_array().unwrap().clone();
    ops.extend([
        json!({ "op": "add_line", "start": 2, "end": 0 }),
        json!({ "op": "add_point", "at": [4, 4] }),
        json!({ "op": "add_circle", "center": 6, "radius": 1 }),
    ]);
    edit(&mut s, json!(ops));
    let d = run(&mut s, "sketch.measure", json!({ "node": 6 })).data;
    assert_eq!(d["degrees_of_freedom"], 9);
    assert_eq!(d["entities"][7]["kind"], "circle");
    assert_eq!(d["entities"][7]["status"], "free 3");
    assert_eq!(d["profiles"].as_array().unwrap().len(), 1);
    let area = d["area"].as_f64().unwrap();
    assert!(
        (area - (200.0 - std::f64::consts::PI)).abs() < 1e-9,
        "{area}"
    );
    assert_eq!(d["profiles"][0]["holes"].as_array().unwrap().len(), 1);
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mf-sketch-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two pads, the second on a face of the first, and a shaft on a construction
/// axis, with a visible and two hidden sketches.
fn whole_part(s: &mut Session) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts/sketch_pads.jsonl");
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let step: Value = serde_json::from_str(line).unwrap();
        run(s, step["id"].as_str().unwrap(), step["args"].clone());
    }
    run(s, "sketch.create", json!({ "support": 3 }));
    let ops = json!([
        { "op": "add_point", "at": [0.1, 70] },
        { "op": "add_circle", "center": 0, "radius": 3.3 },
        { "op": "add_point", "at": [0, 0] },
        { "op": "add_point", "at": [1, 0] },
        { "op": "add_line", "start": 2, "end": 3 },
        { "op": "set_construction", "entity": 4, "on": true },
    ]);
    run(s, "sketch.edit", json!({ "node": 10, "ops": ops }));
    let r = insert(
        s,
        "part.shaft",
        json!({ "profile": 10, "axis": 4, "first_angle": 1.0 }),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    run(s, "sketch.create", json!({ "support": 4, "name": "Shown" }));
    let ops = json!([
        { "op": "add_point", "at": [-20, -20] },
        { "op": "add_circle", "center": 0, "radius": 7.5 },
    ]);
    let r = run(s, "sketch.edit", json!({ "node": 12, "ops": ops }));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

/// Everything of the document that a file must keep.
fn nodes(s: &Session) -> Vec<String> {
    let doc = s.active().unwrap().document();
    doc.nodes()
        .map(|n| {
            let params: Vec<String> = n
                .params
                .iter()
                .map(|(name, p)| format!("{name}={}", serde_json::to_string(p).unwrap()))
                .collect();
            format!("{:?} {} {} {} {params:?}", n.id, n.name, n.kind, n.visible)
        })
        .collect()
}

#[test]
fn save_and_reopen_is_identical() {
    let dir = temp("reopen");
    let path = dir.join("part.mfd");
    let mut s = session_in(&dir);
    whole_part(&mut s);
    let body = node(&s, "PartBody");
    let volume = s.mass_of(body).unwrap().volume;
    let before = (nodes(&s), s.tree().unwrap(), picture(&s.scene().unwrap()));
    run(&mut s, "doc.save_as", json!({ "path": path }));

    let mut t = session_in(&dir);
    run(&mut t, "doc.open", json!({ "path": path }));
    assert_eq!(t.features().evaluation_count(), 0);
    assert_eq!(nodes(&t), before.0);
    assert_eq!(picture(&t.scene().unwrap()), before.2);
    run(&mut t, "doc.design_mode", json!({}));
    assert_eq!(nodes(&t), before.0);
    assert_eq!(
        format!("{:?}", t.tree().unwrap()),
        format!("{:?}", before.1)
    );
    assert_eq!(t.mass_of(body).unwrap().volume.to_bits(), volume.to_bits());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Writes the golden file once. A golden file is never written again.
#[test]
#[ignore = "run once to create tests/golden/v3_sketches.mfd"]
fn write_golden() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v3_sketches.mfd");
    assert!(!path.exists(), "golden files are never regenerated");
    let mut s = session_in(&temp("golden"));
    whole_part(&mut s);
    run(&mut s, "doc.save_as", json!({ "path": path }));
}
