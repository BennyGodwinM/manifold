//! Shell, Thickness and Draft Angle against volumes derived by hand.
//!
//! The box of the script is 60 x 40 x h. Drafting its four sides by atan(0.1)
//! about z = 0 makes the section at height z (60 - 0.2 z) x (40 - 0.2 z). The
//! area is quadratic in z, so the prismatoid (Simpson) formula is exact:
//! V = (z1 - z0) / 6 (A(z0) + 4 A((z0 + z1) / 2) + A(z1)).
//!
//! Shelling by t with the top open leaves a cavity bounded by the walls moved
//! t along their normals, which narrows the section by t sqrt(1.01) on each
//! side (the walls lean by atan(0.1)), over z from t to h.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;

use common::*;
use mf_session::{Mode, NodeId, Report, Session};
use serde_json::{Value, json};

fn slope() -> f64 {
    0.1_f64.atan()
}

#[track_caller]
fn good(r: &Report) {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[track_caller]
fn volume(s: &mut Session, expected: f64) {
    let body = node(s, "PartBody");
    let got = s.mass_of(body).unwrap().volume;
    println!("volume {got:.9} expected {expected:.9}");
    assert!(
        (got - expected).abs() <= 1e-9 * expected,
        "{got} != {expected}"
    );
}

#[track_caller]
fn error_of(r: &Report, id: u64) -> String {
    let found = r.errors.iter().find(|e| e.node == NodeId(id));
    found
        .unwrap_or_else(|| panic!("no error on {id}: {:?}", r.errors))
        .message
        .clone()
}

/// Simpson's rule for the box whose section at z is
/// (60 - 0.2 (z - n) - cut) x (40 - 0.2 (z - n) - cut).
fn prismatoid(z0: f64, z1: f64, neutral: f64, cut: f64, slope: f64) -> f64 {
    let area = |z: f64| {
        let d = 2.0 * slope * (z - neutral) + cut;
        (60.0 - d) * (40.0 - d)
    };
    (z1 - z0) / 6.0 * (area(z0) + 4.0 * area((z0 + z1) / 2.0) + area(z1))
}

fn drafted(h: f64) -> f64 {
    prismatoid(0.0, h, 0.0, 0.0, 0.1)
}

/// The drafted box of height `h` shelled by `t`, open at the top.
fn tray(h: f64, t: f64) -> f64 {
    drafted(h) - prismatoid(t, h, 0.0, 2.0 * t * 1.01_f64.sqrt(), 0.1)
}

fn manifest(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn script() -> Vec<(String, Value)> {
    std::fs::read_to_string(manifest("tests/scripts/dress_faces.jsonl"))
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            (v["id"].as_str().unwrap().to_owned(), v["args"].clone())
        })
        .collect()
}

/// The first `steps` commands of the script.
fn played(steps: usize) -> Session {
    let mut s = session();
    for (id, args) in script().into_iter().take(steps) {
        good(&run(&mut s, &id, args));
    }
    s
}

/// The bottom thickened by 3 downwards: the slab below the tray keeps the
/// drafted walls, so it widens below z = 0.
fn whole_script() -> f64 {
    tray(30.0, 2.0) + prismatoid(-3.0, 0.0, 0.0, 0.0, 0.1)
}

#[test]
fn script_drafted_tray() {
    let mut s = played(5);
    assert!((prismatoid(0.0, 20.0, 0.0, 0.0, 0.1) - 20.0 / 6.0 * 13_232.0).abs() < 1e-9);
    volume(&mut s, drafted(20.0));
    let lines = script();
    for (id, args) in &lines[5..7] {
        good(&run(&mut s, id, args.clone()));
    }
    volume(&mut s, tray(20.0, 2.0));
    for (id, args) in &lines[7..9] {
        good(&run(&mut s, id, args.clone()));
    }
    volume(&mut s, tray(30.0, 2.0));
    for (id, args) in &lines[9..] {
        good(&run(&mut s, id, args.clone()));
    }
    volume(&mut s, whole_script());
}

/// A new sketch holding one rectangle.
fn rectangle(s: &mut Session, support: Value, [x0, y0, x1, y1]: [f64; 4]) -> u64 {
    let r = run(s, "sketch.create", json!({ "support": support }));
    good(&r);
    let sketch = r.node.unwrap().0;
    let mut ops: Vec<Value> = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        .iter()
        .map(|p| json!({ "op": "add_point", "at": p }))
        .collect();
    ops.extend((0..4).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % 4 })));
    good(&run(
        s,
        "sketch.edit",
        json!({ "node": sketch, "ops": ops }),
    ));
    sketch
}

/// A 60 x 40 x 20 pad (node 7) of a sketch (node 6) on the xy plane.
fn boxed() -> Session {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    rectangle(&mut s, json!(2), [0.0, 0.0, 60.0, 40.0]);
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 20 }),
    ));
    s
}

fn face(node: u64, role: &str, element: u64) -> Value {
    json!({ "node": node, "face": { "role": role, "element": element } })
}

fn top() -> Value {
    face(7, "end_cap", 0)
}

/// The faces over y = 0, x = 60, y = 40 and x = 0.
fn side(element: u64) -> Value {
    face(7, "side", element)
}

fn sides() -> Value {
    json!([side(4), side(5), side(6), side(7)])
}

#[test]
fn shell_of_a_box() {
    let cases = [
        // Cavity 56 x 36 x 18, open at the top.
        (
            json!({ "thickness": 2, "faces_to_remove": [top()] }),
            48_000.0 - 36_288.0,
        ),
        // The bottom 5 thick: cavity 56 x 36 x 15.
        (
            json!({ "thickness": 2, "faces_to_remove": [top()],
                "other_thickness": [{ "faces": [face(7, "start_cap", 0)], "thickness": 5 }] }),
            48_000.0 - 30_240.0,
        ),
        // Closed: cavity 56 x 36 x 16.
        (json!({ "thickness": 2 }), 48_000.0 - 32_256.0),
        // Outwards: 64 x 44 x 22 less the box.
        (
            json!({ "thickness": 0, "outside_thickness": 2, "faces_to_remove": [top()] }),
            61_952.0 - 48_000.0,
        ),
        // Both ways: 62 x 42 x 21 less the cavity 58 x 38 x 19.
        (
            json!({ "thickness": 1, "outside_thickness": 1, "faces_to_remove": [top()] }),
            54_684.0 - 41_876.0,
        ),
        // Both ways, closed: 62 x 42 x 22 less 58 x 38 x 18.
        (
            json!({ "thickness": 1, "outside_thickness": 1 }),
            57_288.0 - 39_672.0,
        ),
        // Both ways with a bottom 3 thick inside: cavity 58 x 38 x 17.
        (
            json!({ "thickness": 1, "outside_thickness": 1, "faces_to_remove": [top()],
                "other_thickness": [{ "faces": [face(7, "start_cap", 0)], "thickness": 3 }] }),
            54_684.0 - 37_468.0,
        ),
    ];
    for (params, expected) in cases {
        let mut s = boxed();
        good(&insert(&mut s, "part.shell", params.clone()));
        println!("{params}");
        volume(&mut s, expected);
        good(&run(&mut s, "edit.undo", json!({})));
        volume(&mut s, 48_000.0);
        good(&run(&mut s, "edit.redo", json!({})));
        volume(&mut s, expected);
    }
}

#[test]
fn closed_shell_has_an_outer_shell_and_a_void() {
    let mut s = boxed();
    good(&insert(&mut s, "part.shell", json!({ "thickness": 2 })));
    let doc = s.active().unwrap().document();
    let out = doc.output_as::<mf_feat::FeatureOutput>(NodeId(8)).unwrap();
    let body = &out.solids()[0];
    assert_eq!(body.shell_ids().count(), 2);
    assert!(body.check(&mf_math::Tol::default()).is_empty());
}

#[test]
fn shell_refusals_keep_the_solid() {
    for (params, word) in [
        (
            json!({ "thickness": 30, "faces_to_remove": [top()] }),
            "shell",
        ),
        (json!({ "thickness": 0 }), "thickness"),
        (
            json!({ "thickness": 2, "faces_to_remove": [top()],
                "other_thickness": [{ "faces": [top()], "thickness": 3 }] }),
            "open",
        ),
    ] {
        let mut s = boxed();
        let r = insert(&mut s, "part.shell", params);
        let why = error_of(&r, 8);
        println!("{why}");
        assert!(why.contains("Shell.1") && why.contains(word), "{why}");
        volume(&mut s, 48_000.0);
    }
    let mut s = boxed();
    let args = json!({ "kind": "part.shell", "params": { "faces_to_remove": [
        { "node": 7, "edge": { "faces": [side(4)["face"], side(5)["face"]] } }] } });
    let why = fail(&mut s, "feature.insert", args);
    assert!(why.contains("must be a face"), "{why}");
}

#[test]
fn thickness_on_faces() {
    let mut s = boxed();
    // Top + 3 and the side x = 60 by - 2: 58 x 40 x 23.
    let r = insert(
        &mut s,
        "part.thickness",
        json!({ "faces": [top()], "thickness": 3,
            "other_thickness": [{ "faces": [side(5)], "thickness": -2 }] }),
    );
    good(&r);
    volume(&mut s, 58.0 * 40.0 * 23.0);
    let set = json!({ "node": 8, "name": "thickness", "value": -5 });
    good(&run(&mut s, "feature.set_param", set));
    volume(&mut s, 58.0 * 40.0 * 15.0);
    let none = json!({ "node": 8, "name": "other_thickness", "value": [] });
    good(&run(&mut s, "feature.set_param", none));
    volume(&mut s, 60.0 * 40.0 * 15.0);
    let none = json!({ "node": 8, "name": "faces", "value": [] });
    let why = fail(&mut s, "feature.set_param", none);
    assert!(why.contains("face references"), "{why}");
    let zero = json!({ "node": 8, "name": "thickness", "value": 0 });
    let why = error_of(&run(&mut s, "feature.set_param", zero), 8);
    assert!(why.contains("must not be zero"), "{why}");
}

#[test]
fn thickness_of_a_fillet_face_reports_the_kernel() {
    let mut s = boxed();
    good(&insert(
        &mut s,
        "part.fillet",
        json!({ "radius": 5, "edges": [{ "node": 7, "edge": { "faces":
            [side(4)["face"], side(5)["face"]] } }] }),
    ));
    let rounded = 48_000.0 - (1.0 - std::f64::consts::PI / 4.0) * 25.0 * 20.0;
    volume(&mut s, rounded);
    let doc = s.active().unwrap().document();
    let out = doc.output_as::<mf_feat::FeatureOutput>(NodeId(8)).unwrap();
    let body = &out.solids()[0];
    let blend = body
        .face_ids()
        .filter_map(|f| body.face(f)?.name)
        .find(|n| n.origin.feature == 8)
        .unwrap();
    let blend = json!({ "node": 8, "name": mf_topo::SubShapeName::Face(blend) });
    let r = insert(
        &mut s,
        "part.thickness",
        json!({ "faces": [blend], "thickness": 1 }),
    );
    let why = error_of(&r, 9);
    println!("{why}");
    assert!(
        why.starts_with("Thickness.1: the faces cannot be moved"),
        "{why}"
    );
    volume(&mut s, rounded);
}

fn draft(s: &mut Session, params: Value) -> Report {
    let mut full = json!({ "faces": sides(), "angle": slope(), "neutral": 2 });
    for (k, v) in params.as_object().unwrap() {
        full[k] = v.clone();
    }
    insert(s, "part.draft", full)
}

#[test]
fn draft_signs_neutrals_and_pulls() {
    let bottom = face(7, "start_cap", 0);
    let cases = [
        (json!({}), 0.0, 0.1),
        (json!({ "angle": -slope() }), 0.0, -0.1),
        (json!({ "reverse": true }), 0.0, -0.1),
        // The bottom face pulls along its outward normal, downwards.
        (json!({ "neutral": bottom }), 0.0, -0.1),
        (json!({ "neutral": bottom, "reverse": true }), 0.0, 0.1),
        (json!({ "neutral": bottom, "pull": [0, 0, 2] }), 0.0, 0.1),
        (json!({ "neutral": bottom, "pull": 2 }), 0.0, 0.1),
        (json!({ "pull": bottom }), 0.0, -0.1),
        (json!({ "neutral": top() }), 20.0, 0.1),
    ];
    for (params, neutral, slope) in cases {
        let mut s = boxed();
        good(&draft(&mut s, params.clone()));
        println!("{params}");
        volume(&mut s, prismatoid(0.0, 20.0, neutral, 0.0, slope));
    }
    // A neutral plane at mid height.
    let mut s = boxed();
    let plane = insert(&mut s, "ref.plane", json!({ "origin": [0, 0, 10] }));
    good(&plane);
    let plane = plane.node.unwrap().0;
    good(&draft(&mut s, json!({ "neutral": plane })));
    let at_middle = prismatoid(0.0, 20.0, 10.0, 0.0, 0.1);
    assert!((at_middle - 20.0 / 6.0 * 14_408.0).abs() < 1e-9);
    volume(&mut s, at_middle);
    // The plane moves and the draft follows.
    let set = json!({ "node": plane, "name": "origin", "value": [0, 0, 0] });
    good(&run(&mut s, "feature.set_param", set));
    volume(&mut s, drafted(20.0));
}

#[test]
fn draft_refusals_are_clear() {
    for (params, word) in [
        (json!({ "faces": [top()] }), "parallel to the neutral plane"),
        (json!({ "pull": [0, 0, 0] }), "pulling direction is zero"),
        (json!({ "neutral": 6 }), "plane or a planar face"),
    ] {
        let mut s = boxed();
        let r = draft(&mut s, params);
        let why = error_of(&r, 8);
        println!("{why}");
        assert!(
            why.starts_with("Draft Angle.1: ") && why.contains(word),
            "{why}"
        );
        volume(&mut s, 48_000.0);
    }
    let mut s = boxed();
    let args = json!({ "kind": "part.draft", "params": { "faces": sides() } });
    let why = fail(&mut s, "feature.insert", args);
    assert!(why.contains("'neutral' is required"), "{why}");
}

#[test]
fn suppress_in_work_and_reorder() {
    let mut s = boxed();
    good(&draft(&mut s, json!({})));
    good(&insert(
        &mut s,
        "part.shell",
        json!({ "thickness": 3, "faces_to_remove": [top()] }),
    ));
    volume(&mut s, tray(20.0, 3.0));
    let suppress = |node: u64, on: bool| json!({ "node": node, "suppressed": on });
    good(&run(&mut s, "feature.suppress", suppress(8, true)));
    volume(&mut s, 48_000.0 - 31_212.0);
    good(&run(&mut s, "feature.suppress", suppress(8, false)));
    volume(&mut s, tray(20.0, 3.0));
    good(&run(&mut s, "part.define_in_work", json!({ "node": 8 })));
    volume(&mut s, drafted(20.0));
    good(&run(&mut s, "part.define_in_work", json!({ "node": 5 })));
    volume(&mut s, tray(20.0, 3.0));
    // The shell before the draft: the draft then tilts the outer sides only.
    let r = run(&mut s, "feature.reorder", json!({ "node": 9, "index": 2 }));
    good(&r);
    let outer = drafted(20.0) - 31_212.0;
    volume(&mut s, outer);
    let why = fail(&mut s, "feature.reorder", json!({ "node": 7, "index": 3 }));
    assert!(why.contains("cannot come before"), "{why}");
}

#[test]
fn a_sketch_on_the_inner_floor_follows() {
    let mut s = boxed();
    good(&insert(
        &mut s,
        "part.shell",
        json!({ "thickness": 2, "faces_to_remove": [top()] }),
    ));
    let floor = face(8, "shell", 0);
    let sketch = rectangle(&mut s, floor, [20.0, 10.0, 30.0, 20.0]);
    let r = insert(
        &mut s,
        "part.pocket",
        json!({ "profile": sketch, "length": 10 }),
    );
    good(&r);
    volume(&mut s, 11_712.0 - 200.0);
    let frame =
        |s: &mut Session| run(s, "sketch.measure", json!({ "node": sketch })).data["frame"].clone();
    assert_eq!(frame(&mut s)["origin"], json!([0.0, 0.0, 2.0]));
    let set =
        |node: u64, name: &str, value: f64| json!({ "node": node, "name": name, "value": value });
    good(&run(&mut s, "feature.set_param", set(8, "thickness", 3.0)));
    assert_eq!(frame(&mut s)["origin"], json!([0.0, 0.0, 3.0]));
    volume(&mut s, 48_000.0 - 54.0 * 34.0 * 17.0 - 300.0);
    good(&run(&mut s, "feature.set_param", set(7, "length", 30.0)));
    volume(&mut s, 72_000.0 - 54.0 * 34.0 * 27.0 - 300.0);
}

#[test]
fn a_lost_face_is_named_on_the_draft() {
    let mut s = boxed();
    good(&draft(&mut s, json!({})));
    volume(&mut s, drafted(20.0));
    // The line x = 60 is replaced by another between the same points.
    let r = run(
        &mut s,
        "sketch.edit",
        json!({ "node": 6, "ops": [
            { "op": "remove", "entity": 5 },
            { "op": "add_line", "start": 1, "end": 2 }] }),
    );
    let why = error_of(&r, 8);
    println!("{why}");
    assert!(why.starts_with("Draft Angle.1: the face "), "{why}");
    assert!(why.contains("no longer exists"), "{why}");
    good(&run(&mut s, "edit.undo", json!({})));
    volume(&mut s, drafted(20.0));
}

/// Draft, shell and thickness, saved to `path`.
fn saved(path: &std::path::Path) -> Session {
    let mut s = played(script().len());
    let args = json!({ "path": path.to_str().unwrap() });
    run(&mut s, "doc.save_as", args);
    s
}

#[test]
fn save_and_reopen_compare() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dress.mfd");
    let mut first = saved(&path);
    let mut again = session();
    again.open(&path).unwrap();
    assert_eq!(again.features().evaluation_count(), 0);
    assert_eq!(
        picture(&again.scene().unwrap()),
        picture(&first.scene().unwrap())
    );
    good(&run(&mut again, "doc.design_mode", json!({})));
    let params = |s: &Session| {
        let nodes = s.active().unwrap().document().nodes();
        nodes
            .map(|n| (n.id, n.name.clone(), n.params.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(params(&again), params(&first));
    volume(&mut again, whole_script());
}

#[test]
fn other_thickness_survives_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.mfd");
    let mut s = boxed();
    good(&insert(
        &mut s,
        "part.shell",
        json!({ "thickness": 2, "faces_to_remove": [top()],
            "other_thickness": [{ "faces": [face(7, "start_cap", 0)], "thickness": 5 }] }),
    ));
    run(
        &mut s,
        "doc.save_as",
        json!({ "path": path.to_str().unwrap() }),
    );
    let mut again = session();
    again.open(&path).unwrap();
    good(&run(&mut again, "doc.design_mode", json!({})));
    let set = json!({ "node": 7, "name": "length", "value": 30 });
    good(&run(&mut again, "feature.set_param", set));
    volume(&mut again, 72_000.0 - 56.0 * 36.0 * 25.0);
}

/// Writes the golden file once; it is never regenerated.
#[test]
#[ignore = "writes the golden file when it does not exist"]
fn write_golden() {
    let path = manifest("tests/golden/v3_part_dressup.mfd");
    assert!(!path.exists(), "golden files are never regenerated");
    saved(&path);
}

#[test]
fn golden_part_dressup_opens_as_saved() {
    let mut s = session();
    s.open(&manifest("tests/golden/v3_part_dressup.mfd"))
        .unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    assert_eq!(s.features().evaluation_count(), 0);
    assert!(!s.scene().unwrap().instances.is_empty());
    good(&run(&mut s, "doc.design_mode", json!({})));
    let tree = s.tree().unwrap();
    for name in ["Pad.1", "Draft Angle.1", "Shell.1", "Thickness.1"] {
        assert!(find(&tree, name).is_some(), "{name}");
    }
    volume(&mut s, whole_script());
}
