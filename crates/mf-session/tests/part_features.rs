//! Hole, Edge Fillet and Chamfer, the "up to" limits of Pad and Pocket, face
//! merging and the consistency of parameter commands.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;
use std::path::PathBuf;

use common::*;
use mf_session::{Mode, NodeId, Report, Session, SessionOptions, TreeNode};
use serde_json::{Value, json};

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
fn error_of(r: &Report, id: NodeId) -> String {
    let found = r.errors.iter().find(|e| e.node == id);
    found
        .unwrap_or_else(|| panic!("no error on {id}: {:?}", r.errors))
        .message
        .clone()
}

fn manifest(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn script() -> Vec<(String, Value)> {
    std::fs::read_to_string(manifest("tests/scripts/part_features.jsonl"))
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            (v["id"].as_str().unwrap().to_owned(), v["args"].clone())
        })
        .collect()
}

/// The filleted plate of length `length`.
fn filleted(length: f64) -> f64 {
    (length * 50.0 - (4.0 - PI) * 36.0) * 10.0
}

/// The plate of the script: filleted, the rim chamfered and six holes drilled.
fn drilled(length: f64) -> f64 {
    // Pappus: a triangle of area 1/2 whose centroid lies 1/3 inside the rim.
    let straight = 2.0 * (length - 12.0) + 2.0 * 38.0;
    let chamfer = 0.5 * (straight + 2.0 * PI * (6.0 - 1.0 / 3.0));
    let simple = 4.0 * PI * 9.0 * 10.0;
    let counterbored = PI * (16.0 * 10.0 + (49.0 - 16.0) * 4.0);
    // A cylinder of radius 2.5 and, over 2.5, the cone to radius 5 around it.
    let cone = PI * 2.5 / 3.0 * (25.0 + 12.5 + 6.25) - PI * 6.25 * 2.5;
    let countersunk = PI * 6.25 * 10.0 + cone;
    filleted(length) - chamfer - simple - counterbored - countersunk
}

fn plate(steps: usize) -> (Session, Vec<Report>) {
    let mut s = session();
    let mut reports = Vec::new();
    for (id, args) in script().into_iter().take(steps) {
        let r = run(&mut s, &id, args);
        good(&r);
        reports.push(r);
    }
    (s, reports)
}

#[test]
fn script_plate_with_fillet_chamfer_and_holes() {
    let lines = script();
    let (mut s, reports) = plate(5);
    volume(&mut s, filleted(80.0));
    assert_eq!(reports[4].node, Some(NodeId(8)));
    good(&run(&mut s, &lines[5].0, lines[5].1.clone()));
    volume(&mut s, filleted(80.0) - (106.0 + 17.0 * PI / 3.0));
    for (id, args) in &lines[6..lines.len() - 2] {
        good(&run(&mut s, id, args.clone()));
    }
    volume(&mut s, drilled(80.0));
    for (id, args) in &lines[lines.len() - 2..] {
        good(&run(&mut s, id, args.clone()));
    }
    volume(&mut s, drilled(100.0));
    // The positioning sketches are hidden.
    let tree = s.tree().unwrap();
    assert!(!find(&tree, "Sketch.3").unwrap().visible);
    good(&run(&mut s, "edit.undo", json!({})));
    volume(&mut s, drilled(80.0));
}

/// A part with a rectangle on the xy plane (node 6) padded to `height`
/// (node 7).
fn block(x: f64, y: f64, height: f64) -> Session {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    sketch_rectangle(&mut s, json!(2), [0.0, 0.0, x, y]);
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": height }),
    ));
    s
}

/// A new sketch holding one rectangle.
fn sketch_rectangle(s: &mut Session, support: Value, [x0, y0, x1, y1]: [f64; 4]) -> u64 {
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

fn pad_on(s: &mut Session, support: Value, rect: [f64; 4], length: f64) -> u64 {
    let sketch = sketch_rectangle(s, support, rect);
    let r = insert(
        s,
        "part.pad",
        json!({ "profile": sketch, "length": length }),
    );
    good(&r);
    r.node.unwrap().0
}

fn top(node: u64) -> Value {
    json!({ "node": node, "face": { "role": "end_cap" } })
}

/// Creates a hole and returns its report.
fn hole(s: &mut Session, support: Value, mut args: Value) -> Report {
    args["support"] = support;
    run(s, "hole.create", args)
}

#[test]
fn hole_variants_against_closed_forms() {
    let tip = 3.0 / 59_f64.to_radians().tan();
    let narrow = 4.0 - 10.0 * 5_f64.to_radians().tan();
    let cases = [
        (json!({ "diameter": 6, "depth": 8 }), PI * 9.0 * 8.0),
        (
            json!({ "diameter": 6, "depth": 8, "bottom": "v_bottom" }),
            PI * 9.0 * 8.0 + PI * 9.0 * tip / 3.0,
        ),
        (
            json!({ "diameter": 8, "depth": 10, "type": "tapered",
                "taper_angle": 5_f64.to_radians() }),
            PI * 10.0 / 3.0 * (16.0 + 4.0 * narrow + narrow * narrow),
        ),
        (
            json!({ "diameter": 6, "extent": "through_all" }),
            PI * 9.0 * 20.0,
        ),
        (
            json!({ "diameter": 6, "extent": "up_to_last" }),
            PI * 9.0 * 20.0,
        ),
    ];
    for (mut args, removed) in cases {
        let mut s = block(40.0, 30.0, 20.0);
        args["at"] = json!([20, 15]);
        good(&hole(&mut s, top(7), args));
        volume(&mut s, 24_000.0 - removed);
        // One step undoes the sketch and the hole.
        good(&run(&mut s, "edit.undo", json!({})));
        volume(&mut s, 24_000.0);
        assert!(find(&s.tree().unwrap(), "Hole.1").is_none());
        assert!(find(&s.tree().unwrap(), "Sketch.2").is_none());
    }
    // A point in space names the place as well, and u, v work without a sketch.
    let mut s = block(40.0, 30.0, 20.0);
    let r = hole(&mut s, top(7), json!({ "point": [10, 10, 57], "depth": 5 }));
    good(&r);
    let sketch = r.data["sketch"].as_u64().unwrap();
    let data = run(&mut s, "sketch.measure", json!({ "node": sketch })).data;
    assert_eq!(data["frame"]["origin"], json!([0.0, 0.0, 20.0]));
    good(&insert(
        &mut s,
        "part.hole",
        json!({ "support": top(7), "u": 30, "v": 20, "depth": 5 }),
    ));
    volume(&mut s, 24_000.0 - 2.0 * PI * 9.0 * 5.0);
}

#[test]
fn hole_through_a_stepped_part() {
    let mut s = block(40.0, 30.0, 20.0);
    let step = pad_on(&mut s, top(7), [0.0, 0.0, 20.0, 30.0], 10.0);
    volume(&mut s, 30_000.0);
    good(&hole(
        &mut s,
        top(step),
        json!({ "at": [10, 15], "extent": "through_all" }),
    ));
    volume(&mut s, 30_000.0 - PI * 9.0 * 30.0);
}

/// Two 40 x 30 x 5 plates joined by a wall at x 0..5: material at z 0..5 and
/// 15..20. Returns the session and the pads of the bottom and top plate.
fn two_plates() -> (Session, u64, u64) {
    let mut s = block(40.0, 30.0, 5.0);
    let wall = pad_on(&mut s, top(7), [0.0, 0.0, 5.0, 30.0], 10.0);
    let upper = pad_on(&mut s, top(wall), [0.0, 0.0, 40.0, 30.0], 5.0);
    volume(&mut s, 13_500.0);
    (s, 7, upper)
}

#[test]
fn hole_up_to_next() {
    let (mut s, _, upper) = two_plates();
    let r = hole(
        &mut s,
        top(upper),
        json!({ "at": [20, 15], "extent": "up_to_next" }),
    );
    good(&r);
    volume(&mut s, 13_500.0 - PI * 9.0 * 5.0);
    let through = json!({ "node": r.node.unwrap().0, "name": "extent", "value": "through_all" });
    good(&run(&mut s, "feature.set_param", through));
    volume(&mut s, 13_500.0 - PI * 9.0 * 10.0);
}

fn plane(s: &mut Session, origin: [f64; 3], normal: [f64; 3]) -> u64 {
    let r = run(
        s,
        "feature.insert",
        json!({ "kind": "ref.plane", "params": { "origin": origin, "normal": normal } }),
    );
    r.node.unwrap().0
}

#[test]
fn pad_up_to_plane() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    let sketch = sketch_rectangle(&mut s, json!(2), [0.0, 0.0, 10.0, 10.0]);
    let flat = plane(&mut s, [0.0, 0.0, 25.0], [0.0, 0.0, 1.0]);
    let r = insert(
        &mut s,
        "part.pad",
        json!({ "profile": sketch, "limit": "up_to_plane", "limit_plane": flat }),
    );
    good(&r);
    let pad = r.node.unwrap().0;
    volume(&mut s, 2_500.0);
    let set = json!({ "node": pad, "name": "offset", "value": 5 });
    good(&run(&mut s, "feature.set_param", set));
    volume(&mut s, 3_000.0);
    // A tilted plane z = 25 + x / 2.
    let tilted = plane(&mut s, [0.0, 0.0, 25.0], [-0.5, 0.0, 1.0]);
    let set = json!({ "node": pad, "params": { "offset": 0, "limit_plane": tilted } });
    let r = run(&mut s, "feature.set_params", set);
    // A plane made after the pad serves as well.
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    volume(&mut s, 2_750.0);
    let behind = plane(&mut s, [0.0, 0.0, -5.0], [0.0, 0.0, 1.0]);
    let set = json!({ "node": pad, "name": "limit_plane", "value": behind });
    let r = run(&mut s, "feature.set_param", set);
    let e = error_of(&r, NodeId(pad));
    assert!(e.contains("behind"), "{e}");
}

#[test]
fn pad_and_pocket_up_to() {
    let (mut s, _, upper) = two_plates();
    let low = plane(&mut s, [0.0, 0.0, -10.0], [0.0, 0.0, 1.0]);
    let sketch = sketch_rectangle(&mut s, json!(low), [20.0, 10.0, 25.0, 15.0]);
    let r = insert(
        &mut s,
        "part.pad",
        json!({ "profile": sketch, "limit": "up_to_next" }),
    );
    good(&r);
    let pad = r.node.unwrap().0;
    volume(&mut s, 13_500.0 + 250.0);
    let set = |s: &mut Session, node: u64, name: &str, value: Value| {
        run(
            s,
            "feature.set_param",
            json!({ "node": node, "name": name, "value": value }),
        )
    };
    // Up to the last face both gaps fill.
    good(&set(&mut s, pad, "limit", json!("up_to_last")));
    volume(&mut s, 13_500.0 + 500.0);
    let r = set(&mut s, pad, "reverse", json!(true));
    let e = error_of(&r, NodeId(pad));
    assert!(e.contains("no material ahead"), "{e}");
    good(&run(&mut s, "edit.undo", json!({})));
    good(&run(&mut s, "edit.undo", json!({})));
    good(&run(&mut s, "edit.undo", json!({})));
    volume(&mut s, 13_500.0);

    let sketch = sketch_rectangle(&mut s, top(upper), [20.0, 10.0, 25.0, 15.0]);
    let r = insert(
        &mut s,
        "part.pocket",
        json!({ "profile": sketch, "limit": "up_to_next" }),
    );
    good(&r);
    let pocket = r.node.unwrap().0;
    volume(&mut s, 13_500.0 - 125.0);
    good(&set(&mut s, pocket, "limit", json!("up_to_last")));
    volume(&mut s, 13_500.0 - 250.0);
    let at = plane(&mut s, [0.0, 0.0, 18.0], [0.0, 0.0, 1.0]);
    let params = json!({ "node": pocket, "params":
        { "limit": "up_to_plane", "limit_plane": at } });
    good(&run(&mut s, "feature.set_params", params));
    volume(&mut s, 13_500.0 - 50.0);
}

#[test]
fn limits_that_are_refused() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    let sketch = sketch_rectangle(&mut s, json!(2), [0.0, 0.0, 10.0, 10.0]);
    for (params, expect) in [
        (json!({ "limit": "up_to_next" }), "no solid"),
        (json!({ "limit": "up_to_next", "draft": 0.1 }), "draft"),
        (
            json!({ "limit": "up_to_last", "mirrored": true }),
            "mirrored",
        ),
        (
            json!({ "limit": "up_to_last", "second_length": 2 }),
            "second length",
        ),
        (json!({ "limit": "up_to_plane" }), "limit_plane"),
        (json!({ "offset": 3 }), "up_to_plane"),
    ] {
        let mut params = params;
        params["profile"] = json!(sketch);
        let r = insert(&mut s, "part.pad", params);
        let e = error_of(&r, r.node.unwrap());
        assert!(e.contains(expect), "{expect}: {e}");
        run(&mut s, "edit.undo", json!({}));
    }
    let e = fail(
        &mut s,
        "feature.insert",
        json!({ "kind": "part.pad", "params": { "profile": sketch, "limit": "sideways" } }),
    );
    assert!(e.contains("not one of"), "{e}");
    let e = fail(&mut s, "hole.create", json!({ "support": 2, "at": [0, 0] }));
    assert!(e.contains("planar face"), "{e}");
}

/// The 80 x 50 x 10 plate with the edge at (80, 0) filleted (node 8).
fn one_fillet() -> Session {
    let mut s = block(80.0, 50.0, 10.0);
    let edges = json!([{ "node": 7, "edge": { "faces": [
        { "role": "side", "element": 4 }, { "role": "side", "element": 5 } ] } }]);
    good(&insert(
        &mut s,
        "part.fillet",
        json!({ "edges": edges, "radius": 6 }),
    ));
    s
}

fn one_corner() -> f64 {
    40_000.0 - (1.0 - PI / 4.0) * 36.0 * 10.0
}

#[test]
fn a_lost_edge_names_the_feature_and_undo_restores() {
    let mut s = one_fillet();
    volume(&mut s, one_corner());
    let ops = json!([
        { "op": "remove", "entity": 5 },
        { "op": "add_line", "start": 1, "end": 2 },
    ]);
    let r = run(&mut s, "sketch.edit", json!({ "node": 6, "ops": ops }));
    let e = error_of(&r, NodeId(8));
    println!("{e}");
    for part in [
        "Edge Fillet.1: the edge between",
        "no longer exists",
        "side face 5",
    ] {
        assert!(e.contains(part), "{part}: {e}");
    }
    good(&run(&mut s, "edit.undo", json!({})));
    volume(&mut s, one_corner());
}

#[test]
fn a_radius_too_large_is_the_kernels_message() {
    let mut s = one_fillet();
    let set = json!({ "node": 8, "name": "radius", "value": 200 });
    let r = run(&mut s, "feature.set_param", set);
    let e = error_of(&r, NodeId(8));
    println!("{e}");
    assert!(
        e.starts_with("Edge Fillet.1: the fillet of radius 200 mm cannot be built"),
        "{e}"
    );
    // The body keeps showing the last good solid.
    let scene = s.scene().unwrap();
    assert!(!scene.instances.is_empty());
    // The body falls back to the solid before the failed fillet: the pad.
    volume(&mut s, 40_000.0);
    good(&run(&mut s, "edit.undo", json!({})));
    volume(&mut s, one_corner());
}

#[test]
fn chamfer_modes() {
    let mut s = block(80.0, 50.0, 10.0);
    let edges = json!([{ "node": 7, "edge": { "faces": [
        { "role": "side", "element": 4 }, { "role": "side", "element": 5 } ] } }]);
    let r = insert(
        &mut s,
        "part.chamfer",
        json!({ "edges": edges, "distance": 2 }),
    );
    good(&r);
    volume(&mut s, 40_000.0 - 2.0 * 10.0);
    let chamfer = r.node.unwrap().0;
    let set = json!({ "node": chamfer, "params":
        { "mode": "two_distances", "second_distance": 3 } });
    good(&run(&mut s, "feature.set_params", set));
    volume(&mut s, 40_000.0 - 3.0 * 10.0);
    let set = json!({ "node": chamfer, "params":
        { "mode": "distance_angle", "angle": PI / 6.0 } });
    good(&run(&mut s, "feature.set_params", set));
    volume(&mut s, 40_000.0 - 0.5 * 4.0 * (PI / 6.0).tan() * 10.0);
}

#[test]
fn editing_the_edge_list() {
    let mut s = one_fillet();
    let corner = |a: u64, b: u64| {
        json!({ "node": 7, "edge": { "faces": [
            { "role": "side", "element": a }, { "role": "side", "element": b } ] } })
    };
    let two = json!({ "node": 8, "name": "edges", "value": [corner(4, 5), corner(5, 6)] });
    good(&run(&mut s, "feature.set_param", two));
    volume(&mut s, 40_000.0 - 2.0 * (1.0 - PI / 4.0) * 36.0 * 10.0);
    // An earlier dimension changes and the edges are found again.
    let longer = json!({ "node": 7, "name": "length", "value": 20 });
    good(&run(&mut s, "feature.set_param", longer));
    volume(&mut s, 80_000.0 - 2.0 * (1.0 - PI / 4.0) * 36.0 * 20.0);
    let none = json!({ "node": 8, "name": "edges", "value": [] });
    let why = fail(&mut s, "feature.set_param", none);
    assert!(why.contains("edge references"), "{why}");
}

/// Every face name of the result of a node.
fn face_names(s: &Session, id: u64) -> Vec<mf_topo::FaceName> {
    let doc = s.active().unwrap().document();
    let out = doc.output_as::<mf_feat::FeatureOutput>(NodeId(id)).unwrap();
    let mf_feat::FeatureOutput::Solid(body) = out else {
        panic!("no solid");
    };
    let mut names: Vec<_> = body
        .face_ids()
        .filter_map(|f| body.face(f).and_then(|f| f.name))
        .collect();
    names.sort_unstable();
    names
}

/// A plate, a pad sunk into its top face (which splits that face) and a sketch
/// on the plate's top face, taken from the result of the second pad.
fn sunk(merge: bool) -> (Session, u64, Report) {
    let mut options = SessionOptions::default();
    assert!(options.boolean.merge_faces);
    options.boolean.merge_faces = merge;
    let mut s = Session::new(options);
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    sketch_rectangle(&mut s, json!(2), [0.0, 0.0, 80.0, 50.0]);
    good(&insert(
        &mut s,
        "part.pad",
        json!({ "profile": 6, "length": 10 }),
    ));
    let inner = sketch_rectangle(&mut s, top(7), [10.0, 10.0, 30.0, 30.0]);
    let r = insert(
        &mut s,
        "part.pad",
        json!({ "profile": inner, "length": 3, "reverse": true }),
    );
    good(&r);
    let pad = r.node.unwrap().0;
    let support = json!({ "node": pad, "face": { "feature": 7, "role": "end_cap" },
        "point": [60.0, 25.0, 10.0] });
    let r = run(&mut s, "sketch.create", json!({ "support": support }));
    (s, pad, r)
}

#[test]
fn a_split_face_heals() {
    let (mut s, pad, r) = sunk(true);
    good(&r);
    let names = face_names(&s, pad);
    // The plate's six faces only, none numbered as a piece.
    assert_eq!(names.len(), 6, "{names:?}");
    assert!(names.iter().all(|n| n.piece == 0), "{names:?}");
    assert_eq!(names, face_names(&s, 7));
    volume(&mut s, 40_000.0);

    // Without merging the top face stays in two pieces and the reference has
    // to be re-attached; the other faces keep their numbers.
    let (s, pad, r) = sunk(false);
    let split = face_names(&s, pad);
    assert_eq!(split.len(), 7, "{split:?}");
    assert_eq!(split.iter().filter(|n| n.piece != 0).count(), 2);
    assert!(!r.warnings.is_empty(), "{r:?}");
}

#[test]
fn a_driven_parameter_is_not_typed_over() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    let create = |s: &mut Session, args: Value| run(s, "param.create", args);
    create(&mut s, json!({ "name": "A", "type": "length", "value": 4 }));
    create(
        &mut s,
        json!({ "name": "B", "type": "length", "formula": "A * 2" }),
    );
    let why = fail(&mut s, "param.set", json!({ "name": "B", "value": 3 }));
    assert!(
        why.contains("formula") && why.contains("param.clear_formula"),
        "{why}"
    );
    good(&run(&mut s, "param.clear_formula", json!({ "name": "B" })));
    let value = |s: &mut Session| run(s, "param.list", json!({})).data[1].clone();
    assert_eq!(value(&mut s)["value"], 8.0);
    assert_eq!(value(&mut s)["formula"], Value::Null);
    good(&run(
        &mut s,
        "param.set",
        json!({ "name": "B", "value": 3 }),
    ));
    assert_eq!(value(&mut s)["value"], 3.0);
    let why = fail(&mut s, "param.clear_formula", json!({ "name": "B" }));
    assert!(why.contains("no formula"), "{why}");
}

fn labels(tree: &TreeNode, depth: usize, out: &mut Vec<String>) {
    out.push(format!("{}{}", "  ".repeat(depth), tree.label));
    for child in &tree.children {
        labels(child, depth + 1, out);
    }
}

/// The whole script, saved to `path`.
fn saved(path: &std::path::Path) -> Session {
    let (mut s, _) = plate(script().len());
    let args = json!({ "path": path.to_str().unwrap() });
    run(&mut s, "doc.save_as", args);
    s
}

#[test]
fn save_and_reopen_compare() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("features.mfd");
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
    volume(&mut again, drilled(100.0));
    let mut a = Vec::new();
    let mut b = Vec::new();
    labels(&again.tree().unwrap(), 0, &mut a);
    labels(&first.tree().unwrap(), 0, &mut b);
    assert_eq!(a, b);
}

/// Writes the golden file once; it is never regenerated.
#[test]
#[ignore = "writes the golden file when it does not exist"]
fn write_golden() {
    let path = manifest("tests/golden/v3_part_design.mfd");
    assert!(!path.exists(), "golden files are never regenerated");
    saved(&path);
}

#[test]
fn golden_part_design_opens_as_saved() {
    let mut s = session();
    s.open(&manifest("tests/golden/v3_part_design.mfd"))
        .unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    assert_eq!(s.features().evaluation_count(), 0);
    assert!(!s.scene().unwrap().instances.is_empty());
    good(&run(&mut s, "doc.design_mode", json!({})));
    let tree = s.tree().unwrap();
    for name in ["Pad.1", "Edge Fillet.1", "Chamfer.1", "Hole.1", "Hole.6"] {
        assert!(find(&tree, name).is_some(), "{name}");
    }
    volume(&mut s, drilled(100.0));
}
