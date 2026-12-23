//! Stage 2 audit: particular degenerate and extreme inputs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod audit_common;

use std::time::Instant;

use audit_common::{Findings, defects, padded, rect_sketch, run};
use mf_session::Session;
use serde_json::{Value, json};

fn timed(s: &mut Session, id: &str, args: Value) -> String {
    let start = Instant::now();
    let out = match s.execute_json(id, &args) {
        Ok(r) if r.errors.is_empty() => format!("ok {}", r.data),
        Ok(r) => format!("node errors {:?}", r.errors),
        Err(e) => format!("refused: {e}"),
    };
    let bad = defects(s);
    let shown: String = format!("{:?} {id} {args} -> {out}", start.elapsed())
        .chars()
        .take(400)
        .collect();
    println!("{shown} {bad:?}");
    out
}

fn circle_sketch(radius: f64) -> (Session, u64) {
    let mut s = Session::default();
    run(&mut s, "doc.new_part", json!({}));
    let sketch = run(&mut s, "sketch.create", json!({"support": 2}))
        .node
        .unwrap()
        .0;
    run(
        &mut s,
        "sketch.edit",
        json!({"node": sketch, "ops": [
        {"op":"add_point","at":[7, -14]}, {"op":"add_circle","center":0,"radius":radius}]}),
    );
    (s, sketch)
}

#[test]
fn scaling_leaves_the_modelling_range() {
    for factor in [1e3, 1e6, 1e9] {
        println!("== factor {factor}");
        let (mut s, sketch) = circle_sketch(4.0);
        for _ in 0..3 {
            timed(
                &mut s,
                "sketch.edit",
                json!({"node": sketch, "ops": [
                {"op":"scale","entities":[1],"center":[0,0],"factor":factor}]}),
            );
        }
        timed(&mut s, "sketch.measure", json!({"node": sketch}));
        timed(
            &mut s,
            "feature.insert",
            json!({"kind":"part.pad","params":{"profile": sketch, "length": 5}}),
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mfd");
        timed(&mut s, "doc.save_as", json!({"path": path}));
        timed(&mut Session::default(), "doc.open", json!({"path": path}));
    }
}

#[test]
fn large_scale_copy_is_bounded_in_time() {
    let (mut s, sketch) = circle_sketch(4.0);
    timed(
        &mut s,
        "sketch.edit",
        json!({"node": sketch, "ops": [
        {"op":"scale_copy","entities":[1],"center":[7,-14],"factor":1e9}]}),
    );
}

#[test]
fn degenerate_solids_are_errors_not_bodies() {
    let mut found = Findings::default();
    // 1e9 mm is left out: see audit finding 2 (rebuild time of huge solids).
    let values = [0.0, 1e-9, 1e-6, 1e-5, 2e-5, 1e-4, 1e-2, 1.0, 1e3];
    for &v in &values {
        for (kind, params) in [
            ("prim.block", json!({"dx": v})),
            ("prim.block", json!({"dx": v, "dy": v, "dz": v})),
            ("prim.cylinder", json!({"radius": v})),
            ("prim.sphere", json!({"radius": v})),
            ("prim.torus", json!({"major_radius": v, "minor_radius": v})),
            ("prim.cone", json!({"radius1": v, "radius2": v})),
        ] {
            let mut s = Session::default();
            run(&mut s, "doc.new_part", json!({}));
            found.try_command(
                &mut s,
                "feature.insert",
                &json!({"kind": kind, "params": params}),
            );
        }
        // Sketch-based features and dress-up at the same sizes.
        let mut s = Session::default();
        run(&mut s, "doc.new_part", json!({}));
        let sketch = run(&mut s, "sketch.create", json!({"support": 2}))
            .node
            .unwrap()
            .0;
        found.try_command(&mut s, "sketch.edit", &rect_sketch(sketch, 0.0, 0.0, v, v));
        found.try_command(
            &mut s,
            "feature.insert",
            &json!({"kind":"part.pad","params":{"profile": sketch, "length": v}}),
        );
        let (mut s, _, pad) = padded();
        let edge = json!([{"node": pad, "edge": {"faces": [
            {"role":"side","element":4},{"role":"side","element":5}]}}]);
        let top = json!([{"node": pad, "face": {"role":"end_cap","element":0}}]);
        for (kind, params) in [
            ("part.fillet", json!({"edges": edge, "radius": v})),
            ("part.chamfer", json!({"edges": edge, "distance": v})),
            ("part.shell", json!({"faces": top, "thickness": v})),
            ("part.thickness", json!({"faces": top, "thickness": v})),
            (
                "part.rect_pattern",
                json!({"direction_1":[1,0,0],"instances_1": 3, "spacing_1": v}),
            ),
            ("part.mirror", json!({"plane": 2})),
        ] {
            if found
                .try_command(
                    &mut s,
                    "feature.insert",
                    &json!({"kind": kind, "params": params}),
                )
                .is_some()
            {
                run(&mut s, "edit.undo", json!({}));
            }
        }
    }
    found.finish("degenerate sizes");
}

#[test]
fn formula_cycles_and_unit_mismatches_are_reported() {
    let mut s = Session::default();
    run(&mut s, "doc.new_part", json!({}));
    for (n, f) in [("A", "1mm"), ("B", "A + 1mm"), ("C", "B + 1mm")] {
        timed(
            &mut s,
            "param.create",
            json!({"name": n, "type":"length", "formula": f}),
        );
    }
    timed(&mut s, "param.set", json!({"name": "A", "formula": "C"}));
    timed(&mut s, "param.set", json!({"name": "A", "formula": "A"}));
    timed(
        &mut s,
        "param.set",
        json!({"name": "A", "formula": "30deg"}),
    );
    timed(
        &mut s,
        "param.set",
        json!({"name": "A", "formula": "1e308mm * 1e308"}),
    );
    timed(&mut s, "param.list", json!({}));
    let block = timed(&mut s, "feature.insert", json!({"kind":"prim.block"}));
    // The report lists every node in error; the block itself is made.
    assert!(!block.starts_with("refused"));
}

#[test]
fn twenty_thousand_points_then_measure() {
    let mut s = Session::default();
    run(&mut s, "doc.new_part", json!({}));
    let sketch = run(&mut s, "sketch.create", json!({"support": 2}))
        .node
        .unwrap()
        .0;
    for k in 0..2 {
        let ops: Vec<Value> = (0..9_999)
            .map(|i| json!({"op":"add_point","at":[i % 100, k * 100 + i / 100]}))
            .collect();
        timed(&mut s, "sketch.edit", json!({"node": sketch, "ops": ops}));
    }
    timed(&mut s, "sketch.measure", json!({"node": sketch}));
}

/// Sizes under the document tolerance (1e-5 mm) make no solid.
#[test]
fn sizes_under_tolerance_are_node_errors() {
    for v in [0.0, 1e-9, 1e-6] {
        let (mut s, _, pad) = padded();
        timed(
            &mut s,
            "feature.set_param",
            json!({"node": pad, "name":"length","value": v}),
        );
        timed(&mut s, "measure.mass_properties", json!({"node": 5}));
        let mut s = Session::default();
        run(&mut s, "doc.new_part", json!({}));
        let out = timed(
            &mut s,
            "feature.insert",
            json!({"kind":"prim.block","params":{"dx": v}}),
        );
        assert!(!out.starts_with("ok"), "block of width {v}: {out}");
    }
}

#[test]
#[ignore = "AUDIT 2: a 100 m keyway tube takes 45 to 60 s to rebuild (release build)"]
fn a_long_keyway_tube_rebuilds_within_ten_seconds() {
    let mut s = Session::default();
    run(&mut s, "doc.new_part", json!({}));
    let tube = run(&mut s, "sketch.create", json!({"support": 2}))
        .node
        .unwrap()
        .0;
    run(
        &mut s,
        "sketch.edit",
        json!({"node": tube, "ops": [{"op":"add_point","at":[0,0]},
        {"op":"add_circle","center":0,"radius":25},{"op":"add_circle","center":0,"radius":15}]}),
    );
    run(
        &mut s,
        "feature.insert",
        json!({"kind":"part.pad","params":{"profile": tube,"length":100000}}),
    );
    let key = run(&mut s, "sketch.create", json!({"support": 2}))
        .node
        .unwrap()
        .0;
    run(
        &mut s,
        "sketch.edit",
        rect_sketch(key, -4.0, 0.0, 8.0, 18.0),
    );
    let start = Instant::now();
    run(
        &mut s,
        "feature.insert",
        json!({"kind":"part.pocket","params":{"profile": key,"reverse":true,"limit":"up_to_last"}}),
    );
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
#[ignore = "AUDIT 4: sketch operations move geometry far beyond MAX_COORDINATE"]
fn sketch_operations_keep_coordinates_in_range() {
    let (mut s, sketch) = circle_sketch(4.0);
    for _ in 0..3 {
        let ops = json!({"node": sketch, "ops": [
            {"op":"scale","entities":[1],"center":[0,0],"factor":1e9}]});
        if s.execute_json("sketch.edit", &ops).is_err() {
            return;
        }
    }
    let area = run(&mut s, "sketch.measure", json!({"node": sketch})).data["area"].as_f64();
    assert!(
        area.unwrap() <= std::f64::consts::PI * 1e18,
        "area {area:?} mm2 was accepted"
    );
}

/// The panel records `feature.set_params` and then `feature.clear_formula` when
/// the user clears a formula and types a value (`mf-app/src/panel/mod.rs`, `ok`).
/// This replays those two lines in that order.
#[test]
#[ignore = "AUDIT 3: the recorded macro of clearing a formula in a panel does not replay"]
fn macro_of_replacing_a_formula_by_a_value_replays() {
    let (mut s, _, pad) = padded();
    run(
        &mut s,
        "feature.set_formula",
        json!({"node": pad, "name":"length","formula":"2mm * 4"}),
    );
    run(
        &mut s,
        "feature.set_params",
        json!({"node": pad, "params": {"length": 25}}),
    );
    run(
        &mut s,
        "feature.clear_formula",
        json!({"node": pad, "name":"length"}),
    );
}
