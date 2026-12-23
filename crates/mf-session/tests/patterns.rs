//! Rectangular Pattern, Circular Pattern and Mirror, against hand volumes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;
use std::sync::Arc;

use common::*;
use mf_doc::Value as Stored;
use mf_feat::FeatureOutput;
use mf_math::Tol;
use mf_session::{NodeId, Report, Session};
use mf_topo::{Body, NameIndex, Resolution, SubShapeName};
use serde_json::{Value, json};

const RECT: &str = "part.rect_pattern";
const CIRC: &str = "part.circ_pattern";
const MIRROR: &str = "part.mirror";
/// The body of a new part.
const BODY: u64 = 5;

#[track_caller]
fn good(r: &Report) {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[track_caller]
fn added(s: &mut Session, kind: &str, params: Value) -> u64 {
    let r = insert(s, kind, params);
    good(&r);
    r.node.unwrap().0
}

#[track_caller]
fn set(s: &mut Session, node: u64, name: &str, value: Value) {
    good(&run(
        s,
        "feature.set_param",
        json!({ "node": node, "name": name, "value": value }),
    ));
}

fn solid(s: &Session, node: u64) -> Arc<Body> {
    let doc = s.active().unwrap().document();
    match doc.output_as::<FeatureOutput>(NodeId(node)) {
        Some(FeatureOutput::Solid(body)) => body.clone(),
        other => panic!("node {node}: {other:?}"),
    }
}

/// The body passes the check, has this volume and this many lumps.
#[track_caller]
fn expect(s: &mut Session, volume: f64, lumps: usize) {
    let got = s.mass_of(NodeId(BODY)).unwrap().volume;
    println!("volume {got:.9} expected {volume:.9}");
    assert!((got - volume).abs() <= 1e-9 * volume, "{got} != {volume}");
    let body = solid(s, BODY);
    let defects = body.check(&Tol::default());
    assert!(defects.is_empty(), "{defects:?}");
    assert_eq!(body.shell_ids().len(), lumps);
}

fn new_part() -> Session {
    let mut s = session();
    good(&run(&mut s, "doc.new_part", json!({ "name": "P" })));
    s
}

#[track_caller]
fn sketch(s: &mut Session, support: Value, ops: Vec<Value>) -> u64 {
    let r = run(s, "sketch.create", json!({ "support": support }));
    good(&r);
    let node = r.node.unwrap().0;
    good(&run(s, "sketch.edit", json!({ "node": node, "ops": ops })));
    node
}

fn polygon(points: &[[f64; 2]]) -> Vec<Value> {
    let n = points.len();
    let mut ops: Vec<Value> = points
        .iter()
        .map(|p| json!({ "op": "add_point", "at": p }))
        .collect();
    ops.extend((0..n).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % n })));
    ops
}

fn rectangle([x0, y0, x1, y1]: [f64; 4]) -> Vec<Value> {
    polygon(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn circle(at: [f64; 2], radius: f64) -> Vec<Value> {
    vec![
        json!({ "op": "add_point", "at": at }),
        json!({ "op": "add_circle", "center": 0, "radius": radius }),
    ]
}

/// A new sketch and its pad.
#[track_caller]
fn pad(s: &mut Session, support: Value, ops: Vec<Value>, length: f64) -> u64 {
    let profile = sketch(s, support, ops);
    added(
        s,
        "part.pad",
        json!({ "profile": profile, "length": length }),
    )
}

/// A part with the 100 x 60 x 8 plate; the pad is returned.
fn plate() -> (Session, u64) {
    let mut s = new_part();
    let pad = pad(&mut s, json!(2), rectangle([0.0, 0.0, 100.0, 60.0]), 8.0);
    (s, pad)
}

/// A through hole of diameter `d` in the top of the plate.
#[track_caller]
fn hole(s: &mut Session, on: u64, at: [f64; 3], d: f64) -> u64 {
    let r = run(
        s,
        "hole.create",
        json!({ "support": { "node": on, "face": { "role": "end_cap" } },
                "point": at, "diameter": d, "extent": "through_all" }),
    );
    good(&r);
    r.node.unwrap().0
}

const PLATE: f64 = 48_000.0;
const HOLE_6: f64 = 9.0 * PI * 8.0;

fn holes(count: u32) -> f64 {
    PLATE - f64::from(count) * HOLE_6
}

fn grid(object: u64, n1: u32, s1: f64, n2: u32, s2: f64) -> Value {
    json!({ "object": object, "direction_1": [1, 0, 0], "instances_1": n1, "spacing_1": s1,
            "instances_2": n2, "spacing_2": s2 })
}

/// No two faces share a name and every name finds its face.
#[track_caller]
fn names_resolve(body: &Body) -> usize {
    let names: Vec<_> = body
        .face_ids()
        .filter_map(|f| body.face(f).and_then(|f| f.name))
        .collect();
    assert_eq!(names.len(), body.face_ids().len());
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    let index = NameIndex::new(body, &Tol::default());
    for name in &names {
        let found = index.resolve(&SubShapeName::Face(*name));
        assert!(matches!(found, Resolution::Exact(_)), "{name:?}");
    }
    names.len()
}

#[test]
fn rectangular_pattern_of_a_hole() {
    let (mut s, plate) = plate();
    good(&run(
        &mut s,
        "param.create",
        json!({ "name": "N", "type": "integer", "value": 5 }),
    ));
    let first = hole(&mut s, plate, [10.0, 10.0, 8.0], 6.0);
    let pattern = added(&mut s, RECT, grid(first, 5, 20.0, 3, 20.0));
    expect(&mut s, holes(15), 1);
    assert_eq!(names_resolve(&solid(&s, BODY)), 6 + 15);

    set(&mut s, pattern, "skip", json!([[2, 2], [5, 3]]));
    expect(&mut s, holes(13), 1);
    // With four instances along x the place (5, 3) no longer exists and is
    // ignored: 12 places less the one skipped.
    good(&run(
        &mut s,
        "feature.set_formula",
        json!({ "node": pattern, "param": "instances_1", "formula": "N - 1" }),
    ));
    expect(&mut s, holes(11), 1);
    good(&run(
        &mut s,
        "param.set",
        json!({ "name": "N", "value": 6 }),
    ));
    expect(&mut s, holes(13), 1);
    good(&run(&mut s, "edit.undo", json!({})));
    expect(&mut s, holes(11), 1);
    good(&run(&mut s, "edit.redo", json!({})));
    expect(&mut s, holes(13), 1);

    good(&run(&mut s, "feature.suppress", json!({ "node": pattern })));
    expect(&mut s, holes(1), 1);
    good(&run(
        &mut s,
        "feature.suppress",
        json!({ "node": pattern, "suppressed": false }),
    ));
    expect(&mut s, holes(13), 1);
    // The object cannot be deleted or moved behind the pattern that uses it.
    fail(&mut s, "feature.delete", json!({ "node": first }));

    good(&run(
        &mut s,
        "part.define_in_work",
        json!({ "node": first }),
    ));
    expect(&mut s, holes(1), 1);
    good(&run(
        &mut s,
        "part.define_in_work",
        json!({ "node": pattern }),
    ));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pattern.mfd");
    good(&run(&mut s, "doc.save_as", json!({ "path": path })));
    let mut again = session();
    good(&run(&mut again, "doc.open", json!({ "path": path })));
    good(&run(&mut again, "doc.design_mode", json!({})));
    expect(&mut again, holes(13), 1);
    assert_eq!(*solid(&again, BODY), *solid(&s, BODY));
}

#[test]
fn second_direction_rows_and_references() {
    let (mut s, plate) = plate();
    let first = hole(&mut s, plate, [90.0, 50.0, 8.0], 6.0);
    // The original in the last row of both: copies run backwards from it. The
    // direction comes from a straight edge of the plate and a plane's normal.
    let edge = json!({ "node": plate, "edge": { "faces": [
        { "role": "end_cap" }, { "role": "side", "element": 4 } ] } });
    let pattern = added(
        &mut s,
        RECT,
        json!({ "object": [first], "direction_1": edge, "instances_1": 3, "spacing_1": 20,
                "direction_2": 4, "instances_2": 2, "spacing_2": 20 }),
    );
    let Ok(_) = s.mass_of(NodeId(BODY)) else {
        panic!("no solid")
    };
    set(&mut s, pattern, "row_1", json!(3));
    set(&mut s, pattern, "row_2", json!(2));
    let body = solid(&s, BODY);
    let b = body.bounding_box();
    assert!((b.max.x - 100.0).abs() < 1e-9 && (b.max.y - 60.0).abs() < 1e-9);
    expect(&mut s, holes(6), 1);
}

#[test]
fn holes_off_the_part_remove_nothing() {
    let (mut s, plate) = plate();
    let first = hole(&mut s, plate, [10.0, 10.0, 8.0], 6.0);
    added(&mut s, RECT, grid(first, 3, 80.0, 1, 0.0));
    expect(&mut s, holes(2), 1);
}

#[test]
fn overlapping_and_touching_instances_are_one_lump() {
    for (spacing, length) in [(6.0, 28.0), (10.0, 40.0), (12.0, 46.0)] {
        let mut s = new_part();
        let block = pad(&mut s, json!(2), rectangle([0.0, 0.0, 10.0, 10.0]), 5.0);
        added(&mut s, RECT, grid(block, 4, spacing, 1, 0.0));
        if spacing > 10.0 {
            expect(&mut s, 4.0 * 500.0, 4);
        } else {
            expect(&mut s, length * 50.0, 1);
        }
        names_resolve(&solid(&s, BODY));
    }
}

#[test]
fn whole_solid_pattern() {
    let mut s = new_part();
    pad(&mut s, json!(2), rectangle([0.0, 0.0, 10.0, 10.0]), 5.0);
    let pattern = added(
        &mut s,
        RECT,
        json!({ "direction_1": [1, 0, 0], "instances_1": 3, "spacing_1": 10 }),
    );
    expect(&mut s, 1500.0, 1);
    // A pattern of the patterned solid: copies of copies keep distinct names.
    added(
        &mut s,
        RECT,
        json!({ "direction_1": [0, 1, 0], "instances_1": 2, "spacing_1": 10 }),
    );
    expect(&mut s, 3000.0, 1);
    names_resolve(&solid(&s, BODY));
    set(&mut s, pattern, "instances_1", json!(2));
    expect(&mut s, 2000.0, 1);
}

/// A disc of radius 40 and height 10.
fn disc() -> (Session, u64) {
    let mut s = new_part();
    let disc = pad(&mut s, json!(2), circle([0.0, 0.0], 40.0), 10.0);
    (s, disc)
}

const DISC: f64 = 16_000.0 * PI;
const HOLE_8: f64 = 160.0 * PI;

#[test]
fn circular_pattern_of_a_hole() {
    let (mut s, disc) = disc();
    let first = hole(&mut s, disc, [25.0, 0.0, 10.0], 8.0);
    let pattern = added(
        &mut s,
        CIRC,
        json!({ "object": first, "axis": [0, 0, 1], "instances": 6,
                "definition": "complete_crown" }),
    );
    expect(&mut s, DISC - 6.0 * HOLE_8, 1);
    names_resolve(&solid(&s, BODY));
    set(&mut s, pattern, "skip", json!([[2, 1]]));
    expect(&mut s, DISC - 5.0 * HOLE_8, 1);
    set(&mut s, pattern, "skip", json!([]));

    // By angular spacing, then by total angle.
    set(&mut s, pattern, "instances", json!(3));
    set(&mut s, pattern, "definition", json!("angular_spacing"));
    set(&mut s, pattern, "angular_spacing", json!(PI / 3.0));
    expect(&mut s, DISC - 3.0 * HOLE_8, 1);
    set(&mut s, pattern, "definition", json!("total_angle"));
    set(&mut s, pattern, "total_angle", json!(PI));
    expect(&mut s, DISC - 3.0 * HOLE_8, 1);

    // Two circles, the second 10 nearer the axis, about the disc's own axis.
    set(&mut s, pattern, "definition", json!("complete_crown"));
    set(&mut s, pattern, "instances", json!(6));
    let wall = json!({ "node": disc, "face": { "role": "side", "element": 1 } });
    set(&mut s, pattern, "axis", wall);
    set(&mut s, pattern, "circle_spacing", json!(-10));
    set(&mut s, pattern, "circles", json!(2));
    expect(&mut s, DISC - 12.0 * HOLE_8, 1);
    names_resolve(&solid(&s, BODY));
}

#[test]
fn circular_pattern_of_a_boss() {
    let (mut s, disc) = disc();
    let top = json!({ "node": disc, "face": { "role": "end_cap" } });
    let boss = pad(&mut s, top, circle([25.0, 0.0], 5.0), 5.0);
    // About the xy plane's normal through the origin.
    let pattern = added(
        &mut s,
        CIRC,
        json!({ "object": boss, "axis": 2, "instances": 4, "angular_spacing": FRAC_PI_2 }),
    );
    expect(&mut s, DISC + 4.0 * 125.0 * PI, 1);
    set(&mut s, pattern, "point", json!([5.0, 0.0, 0.0]));
    expect(&mut s, DISC + 4.0 * 125.0 * PI, 1);
}

#[test]
fn mirrors() {
    // An L about the yz plane, touching it: one lump of twice the volume.
    let mut s = new_part();
    let l = [
        [0.0, 0.0],
        [30.0, 0.0],
        [30.0, 10.0],
        [10.0, 10.0],
        [10.0, 30.0],
        [0.0, 30.0],
    ];
    let shape = pad(&mut s, json!(2), polygon(&l), 5.0);
    let mirror = added(&mut s, MIRROR, json!({ "object": shape, "plane": 3 }));
    expect(&mut s, 5000.0, 1);
    names_resolve(&solid(&s, BODY));
    set(&mut s, mirror, "object", Value::Null);
    expect(&mut s, 5000.0, 1);

    // A pocket about a mid plane.
    let (mut s, plate) = plate();
    let top = json!({ "node": plate, "face": { "role": "end_cap" } });
    let profile = sketch(&mut s, top, rectangle([10.0, 10.0, 30.0, 20.0]));
    let pocket = added(
        &mut s,
        "part.pocket",
        json!({ "profile": profile, "length": 3 }),
    );
    let r = run(
        &mut s,
        "feature.insert",
        json!({ "kind": "ref.plane", "params": { "origin": [50, 0, 0], "normal": [1, 0, 0],
                "x_direction": [0, 1, 0] } }),
    );
    good(&r);
    let mid = r.node.unwrap().0;
    added(&mut s, MIRROR, json!({ "object": [pocket], "plane": mid }));
    expect(&mut s, PLATE - 2.0 * 600.0, 1);
    names_resolve(&solid(&s, BODY));

    // The whole solid about one of its faces.
    let mut s = new_part();
    let block = pad(&mut s, json!(2), rectangle([0.0, 0.0, 20.0, 10.0]), 5.0);
    let side = json!({ "node": block, "face": { "role": "side", "element": 5 } });
    added(&mut s, MIRROR, json!({ "plane": side }));
    expect(&mut s, 2000.0, 1);
    let b = solid(&s, BODY).bounding_box();
    assert!((b.max.x - 40.0).abs() < 1e-9 && b.min.x.abs() < 1e-9);
}

/// The hint of the support of a sketch.
fn hint(s: &Session, node: u64) -> [f64; 3] {
    let doc = s.active().unwrap().document();
    match doc.node(NodeId(node)).unwrap().params.value("support") {
        Some(Stored::SubShape(r)) => r.hint,
        other => panic!("{other:?}"),
    }
}

#[test]
fn references_to_faces_of_instances() {
    let (mut s, plate) = plate();
    let top = json!({ "node": plate, "face": { "role": "end_cap" } });
    let boss = pad(&mut s, top, circle([10.0, 10.0], 5.0), 5.0);
    let pattern = added(&mut s, RECT, grid(boss, 3, 20.0, 2, 20.0));
    let volume = |n: f64| PLATE + n * 125.0 * PI;
    expect(&mut s, volume(6.0), 1);

    let face = json!({ "node": pattern,
        "face": { "feature": boss, "role": "end_cap", "instance": [2, 1] } });
    let on = sketch(&mut s, face, circle([30.0, 10.0], 2.0));
    assert!((hint(&s, on)[0] - 30.0).abs() < 1.0, "{:?}", hint(&s, on));
    set(&mut s, pattern, "spacing_1", json!(30));
    // On the face now centred at x = 40: its nearest point to the old hint.
    assert!(
        (hint(&s, on)[0] - 40.0).abs() <= 5.0 + 1e-3,
        "{:?}",
        hint(&s, on)
    );
    // More and fewer instances leave the name alone.
    set(&mut s, pattern, "instances_2", json!(3));
    set(&mut s, pattern, "instances_1", json!(2));
    expect(&mut s, volume(6.0), 1);
    assert!((hint(&s, on)[0] - 40.0).abs() <= 5.0 + 1e-3);

    let r = run(
        &mut s,
        "feature.set_param",
        json!({ "node": pattern, "name": "skip", "value": [[2, 1]] }),
    );
    let lost = r.errors.iter().find(|e| e.node.0 == on).expect("an error");
    println!("{}", lost.message);
    assert!(
        lost.message.contains("no longer exists") && lost.message.contains("copy (2, 1)"),
        "{}",
        lost.message
    );
    good(&run(&mut s, "edit.undo", json!({})));
    expect(&mut s, volume(6.0), 1);
}

#[test]
fn refusals_name_the_cause() {
    let (mut s, plate) = plate();
    let edge = json!({ "node": plate, "edge": { "faces": [
        { "role": "end_cap" }, { "role": "side", "element": 4 } ] } });
    let fillet = added(
        &mut s,
        "part.fillet",
        json!({ "edges": [edge], "radius": 1 }),
    );
    let error = |s: &mut Session, params: Value| {
        let r = insert(s, RECT, params);
        let node = r.node.unwrap();
        let message = r.errors.iter().find(|e| e.node == node).expect("an error");
        let message = message.message.clone();
        println!("{message}");
        good(&run(s, "edit.undo", json!({})));
        message
    };
    let m = error(&mut s, grid(fillet, 2, 10.0, 1, 0.0));
    assert!(m.contains("cannot be copied"), "{m}");
    let m = error(&mut s, grid(plate, 100_000, 1.0, 1, 0.0));
    assert!(m.contains("1 to 65535"), "{m}");
    let m = error(&mut s, grid(plate, 200, 1.0, 200, 1.0));
    assert!(m.contains("settings allow"), "{m}");
    let m = error(&mut s, grid(plate, 3, 0.0, 1, 0.0));
    assert!(m.contains("spacing_1"), "{m}");
    let mut params = grid(plate, 3, 10.0, 1, 0.0);
    params["skip"] = json!([[1, 1]]);
    let m = error(&mut s, params);
    assert!(m.contains("cannot be skipped"), "{m}");
    for bad in [json!([[0, 1]]), json!([1, 2]), json!("x")] {
        let mut params = grid(plate, 3, 10.0, 1, 0.0);
        params["skip"] = bad;
        fail(
            &mut s,
            "feature.insert",
            json!({ "kind": RECT, "params": params }),
        );
    }
    fail(
        &mut s,
        "feature.insert",
        json!({ "kind": RECT, "params": grid(plate, 0, 10.0, 1, 0.0) }),
    );
    fail(
        &mut s,
        "feature.insert",
        json!({ "kind": MIRROR, "params": {} }),
    );
}

/// The script file gives the volumes of the tests above without a complaint.
#[test]
fn script_runs_clean() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/scripts/patterns.jsonl");
    let mut s = session();
    let mut volumes = Vec::new();
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let step: Value = serde_json::from_str(line).unwrap();
        let id = step["id"].as_str().unwrap();
        let r = run(&mut s, id, step["args"].clone());
        good(&r);
        if id == "measure.mass_properties" {
            volumes.push(r.data["volume"].as_f64().unwrap());
        }
    }
    let expected = [holes(15), holes(13), holes(11), DISC - 6.0 * HOLE_8, 5000.0];
    assert_eq!(volumes.len(), expected.len());
    for (got, want) in volumes.iter().zip(expected) {
        println!("volume {got:.9} expected {want:.9}");
        assert!((got - want).abs() <= 1e-9 * want, "{got} != {want}");
    }
}

#[test]
fn reorder_and_failed_instances() {
    let (mut s, plate) = plate();
    let first = hole(&mut s, plate, [10.0, 10.0, 8.0], 6.0);
    let pattern = added(&mut s, RECT, grid(first, 3, 20.0, 1, 0.0));
    expect(&mut s, holes(3), 1);
    // The pattern cannot come before its object (the hole's sketch and the pad
    // come first).
    fail(
        &mut s,
        "feature.reorder",
        json!({ "node": pattern, "index": 0 }),
    );
    // Holes that touch their neighbour leave walls of no thickness; the
    // instances refused are named by place.
    let r = run(
        &mut s,
        "feature.set_param",
        json!({ "node": pattern, "name": "spacing_1", "value": 6 }),
    );
    let failed = r.errors.iter().find(|e| e.node.0 == pattern);
    let message = &failed.expect("an error").message;
    println!("{message}");
    assert!(message.contains("instance (2, 1)"), "{message}");
}

#[test]
fn golden_file_with_patterns_and_mirror() {
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v3_patterns.mfd");
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("v3_patterns.mfd");
    std::fs::copy(golden, &copy).unwrap();
    let mut s = session();
    good(&run(&mut s, "doc.open", json!({ "path": copy })));
    good(&run(&mut s, "doc.design_mode", json!({})));
    expect(&mut s, GOLDEN_VOLUME, 1);
    // Six faces of the plate, two of each of six bosses and four hole walls.
    assert_eq!(names_resolve(&solid(&s, BODY)), 6 + 12 + 4);
    let pattern = node(&s, "Rectangular Pattern.1").0;
    set(&mut s, pattern, "instances_1", json!(2));
    expect(&mut s, GOLDEN_VOLUME - 2.0 * 125.0 * PI, 1);
}

/// The plate, six bosses of radius 5 and height 5, and four holes of diameter
/// 6: three of a circular pattern and the mirror image of the first.
const GOLDEN_VOLUME: f64 = PLATE + 6.0 * 125.0 * PI - 4.0 * HOLE_6;

/// How long 10 x 10 and 30 x 30 holes take.
#[test]
#[ignore = "timing: run with --ignored --nocapture"]
fn timing_of_hole_patterns() {
    for n in [10_u32, 30] {
        let mut s = new_part();
        let side = f64::from(n) * 10.0;
        let plate = pad(&mut s, json!(2), rectangle([0.0, 0.0, side, side]), 8.0);
        let first = hole(&mut s, plate, [5.0, 5.0, 8.0], 6.0);
        let start = std::time::Instant::now();
        let pattern = added(&mut s, RECT, grid(first, n, 10.0, n, 10.0));
        let inserted = start.elapsed();
        let start = std::time::Instant::now();
        set(&mut s, pattern, "spacing_1", json!(9.9));
        let rebuilt = start.elapsed();
        expect(&mut s, side * side * 8.0 - f64::from(n * n) * HOLE_6, 1);
        println!("{n} x {n}: insert {inserted:?}, change and rebuild {rebuilt:?}");
    }
}
