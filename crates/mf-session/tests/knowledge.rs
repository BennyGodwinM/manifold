//! User parameters, formulas and relations through the commands.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;

use common::*;
use mf_session::{NodeId, Report, Session, TreeState};
use serde_json::{Value, json};

fn file(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(path)
}

/// The lines of the script, as `(command, arguments)`.
fn script() -> Vec<(String, Value)> {
    std::fs::read_to_string(file("scripts/knowledge.jsonl"))
        .unwrap()
        .lines()
        .map(|line| {
            let step: Value = serde_json::from_str(line).unwrap();
            (
                step["id"].as_str().unwrap().to_owned(),
                step.get("args").cloned().unwrap_or(Value::Null),
            )
        })
        .collect()
}

#[track_caller]
fn volume(s: &mut Session, expected: f64) {
    let body = node(s, "PartBody");
    let got = s.mass_of(body).unwrap().volume;
    assert!((got - expected).abs() <= 1e-9 * expected, "{got}");
}

/// The scripted part: a driven rectangle and pad.
fn built() -> Session {
    let mut s = session();
    for (id, args) in script() {
        if id == "param.set" {
            break;
        }
        if id == "measure.mass_properties" {
            continue;
        }
        let report = run(&mut s, &id, args);
        assert!(report.errors.is_empty(), "{id}: {:?}", report.errors);
    }
    s
}

fn parameter(s: &mut Session, name: &str) -> Value {
    let data = run(s, "param.list", json!({})).data;
    data.as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}"))
        .clone()
}

fn relation(s: &mut Session, owner: &str) -> Value {
    let data = run(s, "relations.list", json!({})).data;
    data.as_array()
        .unwrap()
        .iter()
        .find(|r| r["owner"] == owner)
        .unwrap_or_else(|| panic!("no relation {owner}: {data}"))
        .clone()
}

#[track_caller]
fn one_error(report: &Report, parts: &[&str]) {
    let found = report
        .errors
        .iter()
        .any(|e| parts.iter().all(|p| e.message.contains(p)));
    assert!(found, "no error with {parts:?} in {:?}", report.errors);
}

#[test]
fn script_drives_a_pad_and_undoes() {
    let mut s = session();
    let mut volumes = Vec::new();
    for (id, args) in script() {
        let report = run(&mut s, &id, args);
        assert!(report.errors.is_empty(), "{id}: {:?}", report.errors);
        if id == "measure.mass_properties" {
            let body = node(&s, "PartBody");
            volumes.push(s.mass_of(body).unwrap().volume);
        }
    }
    let expected = [80_000.0, 120_000.0, 80_000.0, 120_000.0];
    assert_eq!(volumes.len(), expected.len());
    for (got, want) in volumes.iter().zip(expected) {
        assert!((got - want).abs() <= 1e-9 * want, "{volumes:?}");
    }
    assert_eq!(parameter(&mut s, "Height")["value"], 60.0);
    assert_eq!(parameter(&mut s, "Height")["display"], "60.000 mm");
    assert_eq!(relation(&mut s, r"PartBody\Sketch.1\wide")["value"], 100.0);
    assert_eq!(relation(&mut s, r"PartBody\Pad.1\length")["state"], "ok");
}

#[test]
fn formulas_between_features_follow_renames_and_block_deletion() {
    let mut s = built();
    let sketch = node(&s, "Sketch.1").0;
    let pad = node(&s, "Pad.1");
    let second = insert(
        &mut s,
        "part.pad",
        json!({"profile": sketch, "length": 1, "reverse": true}),
    )
    .node
    .unwrap();
    let text = r"PartBody\Pad.1\length * 2";
    run(
        &mut s,
        "feature.set_formula",
        json!({"node": second.0, "param": "length", "formula": text}),
    );
    // Short names work too and keep their form when renamed.
    run(
        &mut s,
        "param.create",
        json!({"name": "Twice", "type": "length", "formula": r"Pad.1\length + Sketch.1\5"}),
    );
    assert_eq!(parameter(&mut s, "Twice")["value"], 100.0);
    volume(&mut s, 80.0 * 50.0 * 60.0);
    run(
        &mut s,
        "feature.rename",
        json!({"node": pad.0, "name": "Base"}),
    );
    assert_eq!(
        relation(&mut s, r"PartBody\Pad.2\length")["formula"],
        r"PartBody\Base\length * 2"
    );
    assert_eq!(
        parameter(&mut s, "Twice")["formula"],
        r"Base\length + Sketch.1\5"
    );
    volume(&mut s, 80.0 * 50.0 * 60.0);
    // A name with a space is quoted.
    run(
        &mut s,
        "feature.rename",
        json!({"node": pad.0, "name": "The base"}),
    );
    assert_eq!(
        relation(&mut s, r"PartBody\Pad.2\length")["formula"],
        r"`PartBody\The base\length` * 2"
    );
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(relation(&mut s, r"PartBody\Pad.2\length")["formula"], text);
    run(&mut s, "edit.redo", json!({}));
    // A node formulas use cannot go: the message names the user.
    let why = fail(&mut s, "feature.delete", json!({"node": pad.0}));
    assert!(
        why.contains("'Base'") && why.contains(r"PartBody\Pad.2\length"),
        "{why}"
    );
    let why = fail(
        &mut s,
        "feature.rename",
        json!({"node": pad.0, "name": "a`b"}),
    );
    assert!(why.contains("backquote"), "{why}");
    // Renaming a user parameter and a dimension rewrites as well.
    run(
        &mut s,
        "param.rename",
        json!({"name": "Width", "to": "Outer width"}),
    );
    assert_eq!(
        parameter(&mut s, "Height")["formula"],
        "`Outer width` / 2 + 10mm"
    );
    assert_eq!(
        relation(&mut s, r"PartBody\Sketch.1\wide")["formula"],
        "`Outer width`"
    );
    run(
        &mut s,
        "sketch.name_dimension",
        json!({"node": sketch, "constraint": 5, "name": "across"}),
    );
    assert_eq!(
        parameter(&mut s, "Twice")["formula"],
        r"Base\length + Sketch.1\5"
    );
    run(
        &mut s,
        "param.set",
        json!({"name": "Twice", "formula": r"Sketch.1\across"}),
    );
    run(
        &mut s,
        "sketch.name_dimension",
        json!({"node": sketch, "constraint": 5, "name": null}),
    );
    assert_eq!(parameter(&mut s, "Twice")["formula"], r"Sketch.1\5");
    let why = fail(&mut s, "param.delete", json!({"name": "Outer width"}));
    assert!(why.contains("Height"), "{why}");
    run(&mut s, "param.delete", json!({"name": "Twice"}));
    // A dimension that formulas use cannot be removed from its sketch.
    run(
        &mut s,
        "param.create",
        json!({"name": "Uses", "type": "length", "formula": r"Sketch.1\6"}),
    );
    let why = fail(
        &mut s,
        "sketch.edit",
        json!({"node": sketch, "ops": [{"op": "remove", "constraint": 6}]}),
    );
    assert!(why.contains("Uses"), "{why}");
    run(&mut s, "param.delete", json!({"name": "Uses"}));
    let report = run(
        &mut s,
        "sketch.edit",
        json!({"node": sketch, "ops": [{"op": "remove", "constraint": 6}]}),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let data = run(&mut s, "relations.list", json!({})).data;
    assert!(!data.to_string().contains(r"Sketch.1\\6"), "{data}");
}

#[test]
fn driven_values_cannot_be_typed_over() {
    let mut s = built();
    let (sketch, pad) = (node(&s, "Sketch.1").0, node(&s, "Pad.1").0);
    let why = fail(
        &mut s,
        "feature.set_param",
        json!({"node": pad, "name": "length", "value": 3}),
    );
    assert!(
        why.contains("Thickness") && why.contains(r"Pad.1\length"),
        "{why}"
    );
    let why = fail(
        &mut s,
        "feature.set_params",
        json!({"node": pad, "params": {"length": 3}}),
    );
    assert!(why.contains("formula"), "{why}");
    // A panel may send the unchanged value back.
    run(
        &mut s,
        "feature.set_params",
        json!({"node": pad, "params": {"length": 20, "mirrored": false}}),
    );
    assert_eq!(
        relation(&mut s, r"PartBody\Pad.1\length")["formula"],
        "Thickness"
    );
    for op in [
        json!({"op": "set_value", "constraint": 5, "value": 3}),
        json!({"op": "set_driving", "constraint": 5, "driving": false}),
    ] {
        let why = fail(&mut s, "sketch.edit", json!({"node": sketch, "ops": [op]}));
        assert!(why.contains("driven by the formula"), "{why}");
    }
    run(
        &mut s,
        "feature.clear_formula",
        json!({"node": pad, "param": "length"}),
    );
    run(
        &mut s,
        "feature.set_param",
        json!({"node": pad, "name": "length", "value": 10}),
    );
    run(
        &mut s,
        "sketch.set_formula",
        json!({"node": sketch, "constraint": 5, "formula": null}),
    );
    run(
        &mut s,
        "sketch.edit",
        json!({"node": sketch, "ops": [{"op": "set_value", "constraint": 5, "value": 90}]}),
    );
    volume(&mut s, 90.0 * 50.0 * 10.0);
}

#[test]
fn every_failure_keeps_the_last_good_value() {
    let mut s = built();
    let pad = node(&s, "Pad.1").0;
    let set = |s: &mut Session, text: &str| {
        run(
            s,
            "feature.set_formula",
            json!({"node": pad, "param": "length", "formula": text}),
        )
    };
    let owner = r"PartBody\Pad.1\length";
    for (text, why) in [
        ("Nothing * 2", "unknown parameter Nothing"),
        ("Width + 30deg", "a length and an angle"),
        ("30deg", "expects a length"),
        ("Width - 100mm", "below the minimum"),
        (r"PartBody\Pad.1\length + 1mm", "circular definition"),
        ("\"text\"", "expects a length"),
        ("Width / 0", "division by zero"),
    ] {
        let report = set(&mut s, text);
        one_error(&report, &[owner, why]);
        let r = relation(&mut s, owner);
        assert_eq!(
            (r["state"].as_str(), &r["value"]),
            (Some("error"), &json!(20.0)),
            "{text}"
        );
        assert_eq!(
            find(&s.tree().unwrap(), "Pad.1").unwrap().state,
            TreeState::Error
        );
        volume(&mut s, 80_000.0);
        let report = set(&mut s, "Thickness");
        assert!(report.errors.is_empty(), "{:?}", report.errors);
    }
    // Between two user parameters.
    run(
        &mut s,
        "param.create",
        json!({"name": "A", "type": "length", "value": 1}),
    );
    run(
        &mut s,
        "param.create",
        json!({"name": "B", "type": "length", "formula": "A"}),
    );
    let report = run(
        &mut s,
        "param.set",
        json!({"name": "A", "formula": "B + 1mm"}),
    );
    one_error(
        &report,
        &["formula of A", "circular definition: A -> B -> A"],
    );
    one_error(&report, &["formula of B", "circular"]);
    assert_eq!(parameter(&mut s, "A")["value"], 1.0);
    assert_eq!(parameter(&mut s, "B")["value"], 1.0);
    let report = run(&mut s, "param.set", json!({"name": "A", "formula": "2mm"}));
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(parameter(&mut s, "B")["value"], 2.0);
    // A range, and a whole number.
    let report = run(
        &mut s,
        "param.set",
        json!({"name": "Thickness", "formula": "Width * 3"}),
    );
    one_error(&report, &["formula of Thickness", "above the maximum 200"]);
    assert_eq!(parameter(&mut s, "Thickness")["value"], 20.0);
    volume(&mut s, 80_000.0);
    // A typed value needs the formula cleared first.
    run(&mut s, "param.clear_formula", json!({"name": "Thickness"}));
    let why = fail(
        &mut s,
        "param.set",
        json!({"name": "Thickness", "value": "1m"}),
    );
    assert!(why.contains("outside"), "{why}");
    let report = run(
        &mut s,
        "param.set",
        json!({"name": "Thickness", "formula": "Width / 4"}),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    run(
        &mut s,
        "param.create",
        json!({"name": "Count", "type": "integer", "value": 3}),
    );
    let report = run(
        &mut s,
        "param.set",
        json!({"name": "Count", "formula": "2.5"}),
    );
    one_error(&report, &["formula of Count", "'2.5'", "whole number"]);
    assert_eq!(parameter(&mut s, "Count")["value"], 3);
    run(&mut s, "param.clear_formula", json!({"name": "Count"}));
    let why = fail(&mut s, "param.set", json!({"name": "Count", "value": 2.5}));
    assert!(why.contains("whole number"), "{why}");
    let report = run(
        &mut s,
        "param.set",
        json!({"name": "Count", "formula": "Width / 10mm"}),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(parameter(&mut s, "Count")["value"], 8);
    // What cannot be parsed is refused outright.
    let why = fail(
        &mut s,
        "param.set",
        json!({"name": "Count", "formula": "1 +"}),
    );
    assert!(why.contains("formula"), "{why}");
    // A sketch dimension reports in the same way.
    let sketch = node(&s, "Sketch.1").0;
    let report = run(
        &mut s,
        "sketch.set_formula",
        json!({"node": sketch, "constraint": 6, "formula": "-Width"}),
    );
    one_error(&report, &[r"PartBody\Sketch.1\6", "-Width"]);
    volume(&mut s, 80.0 * 50.0 * 20.0);
}

#[test]
fn every_type_has_units() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({"name": "Types"}));
    let mut make = |name: &str, ty: &str, value: Value| {
        run(
            &mut s,
            "param.create",
            json!({"name": name, "type": ty, "value": value}),
        );
    };
    make("a", "angle", json!("90deg"));
    make("r", "real", json!(1.5));
    make("b", "boolean", json!(true));
    make("t", "string", json!("steel"));
    make("m", "mass", json!("2kg"));
    make("s", "area", json!("5mm^2"));
    make("v", "volume", json!("2cm^3"));
    make("d", "density", json!("7850kg/m^3"));
    run(
        &mut s,
        "param.create",
        json!({"name": "w", "type": "mass", "formula": "d * v"}),
    );
    assert!((parameter(&mut s, "w")["value"].as_f64().unwrap() - 0.0157).abs() < 1e-12);
    run(
        &mut s,
        "param.create",
        json!({"name": "half", "type": "angle", "formula": "a / 2 + 30deg"}),
    );
    let half = parameter(&mut s, "half");
    assert!((half["value"].as_f64().unwrap() - 75f64.to_radians()).abs() < 1e-12);
    assert_eq!(half["display"], "75.00 deg");
    assert_eq!(parameter(&mut s, "t")["display"], "steel");
    assert_eq!(parameter(&mut s, "v")["value"], 2000.0);
}

#[test]
fn only_what_depends_on_a_parameter_is_rebuilt() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({"name": "Many"}));
    run(
        &mut s,
        "param.create",
        json!({"name": "W", "type": "length", "value": 5}),
    );
    run(
        &mut s,
        "param.create",
        json!({"name": "Other", "type": "length", "value": 5}),
    );
    let root = 1;
    let blocks: Vec<NodeId> = (0..200)
        .map(|_| {
            run(
                &mut s,
                "feature.insert",
                json!({"kind": "prim.block", "parent": root}),
            )
            .node
            .unwrap()
        })
        .collect();
    for &block in &blocks[10..13] {
        run(
            &mut s,
            "feature.set_formula",
            json!({"node": block.0, "param": "dx", "formula": "W"}),
        );
    }
    let before = s.features().evaluation_count();
    run(&mut s, "param.set", json!({"name": "W", "value": 7}));
    let three = s.features().evaluation_count() - before;
    // One more block follows one of the three.
    let label = s
        .active()
        .unwrap()
        .document()
        .node(blocks[10])
        .unwrap()
        .name
        .clone();
    run(
        &mut s,
        "feature.set_formula",
        json!({"node": blocks[50].0, "param": "dy", "formula": format!("`{label}\\dx`")}),
    );
    let before = s.features().evaluation_count();
    run(&mut s, "param.set", json!({"name": "W", "value": 9}));
    let four = s.features().evaluation_count() - before;
    let before = s.features().evaluation_count();
    run(&mut s, "param.set", json!({"name": "Other", "value": 9}));
    let none = s.features().evaluation_count() - before;
    println!("evaluations of 200: {three} with three users, {four} with a chain, {none} unused");
    assert_eq!((three, four, none), (3, 4, 0));
}

#[test]
fn hostile_formulas_are_errors() {
    let mut s = built();
    let long = format!("1mm{}", " + 1mm".repeat(20_000));
    assert!(long.len() > 100_000);
    for text in [
        long,
        format!("{}1mm{}", "(".repeat(5_000), ")".repeat(5_000)),
        format!("{}1", "-".repeat(100_000)),
        "`".repeat(100_000),
        "x\\".repeat(50_000),
        "a`b".to_owned(),
    ] {
        fail(
            &mut s,
            "param.create",
            json!({"name": "X", "type": "length", "formula": text}),
        );
    }
    for name in ["a\\b", "a`b", "", " x", "dim.1", "a\nb"] {
        fail(
            &mut s,
            "param.create",
            json!({"name": name, "type": "length"}),
        );
    }
    // Quotes and odd names are fine where they can be written.
    run(
        &mut s,
        "param.create",
        json!({"name": "the \"big\" one", "type": "length", "value": 2}),
    );
    run(
        &mut s,
        "param.create",
        json!({"name": "pi", "type": "length", "value": 3}),
    );
    run(
        &mut s,
        "param.create",
        json!({"name": "both", "type": "length", "formula": "`the \"big\" one` + `pi`"}),
    );
    assert_eq!(parameter(&mut s, "both")["value"], 5.0);
    // A node name with a backslash and quotes is still one path.
    let pad = node(&s, "Pad.1").0;
    run(
        &mut s,
        "feature.rename",
        json!({"node": pad, "name": "Pa\\d \"1\""}),
    );
    run(
        &mut s,
        "param.create",
        json!({"name": "from_pad", "type": "length", "formula": "`PartBody\\Pa\\d \"1\"\\length`"}),
    );
    assert_eq!(parameter(&mut s, "from_pad")["state"], "ok");
    assert_eq!(parameter(&mut s, "from_pad")["value"], 20.0);
    fail(&mut s, "feature.insert", json!({"kind": "know.parameters"}));
    for args in [
        json!({"node": pad, "param": "profile", "formula": "1"}),
        json!({"node": 9999, "param": "length", "formula": "1"}),
        json!({"node": 1, "param": "length", "formula": "1"}),
    ] {
        fail(&mut s, "feature.set_formula", args);
    }
}

/// Parameters, formulas and last values of the active document.
fn knowledge(s: &mut Session) -> (Value, Value) {
    let parameters = run(s, "param.list", json!({})).data;
    let relations = run(s, "relations.list", json!({})).data;
    (parameters, relations)
}

#[test]
fn saved_and_reopened_alike() {
    let mut s = built();
    // One formula in error keeps its last value through the file.
    run(
        &mut s,
        "param.create",
        json!({"name": "Bad", "type": "length", "formula": "Width"}),
    );
    run(
        &mut s,
        "param.set",
        json!({"name": "Bad", "formula": "Gone"}),
    );
    let before = knowledge(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("k.mfd");
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    let mut again = session();
    again.open(&path).unwrap();
    assert_eq!(again.features().evaluation_count(), 0);
    assert_eq!(knowledge(&mut again), before);
    assert_eq!(parameter(&mut again, "Bad")["value"], 80.0);
    assert_eq!(parameter(&mut again, "Bad")["state"], "error");
    volume(&mut again, 80_000.0);
    run(
        &mut again,
        "param.set",
        json!({"name": "Width", "value": 100}),
    );
    volume(&mut again, 120_000.0);
}

#[test]
fn golden_file_with_knowledge() {
    let mut s = session();
    s.open(&file("golden/v3_knowledge.mfd")).unwrap();
    assert_eq!(parameter(&mut s, "Width")["value"], 100.0);
    assert_eq!(parameter(&mut s, "Width")["comment"], "outer size");
    assert_eq!(parameter(&mut s, "Height")["formula"], "Width / 2 + 10mm");
    assert_eq!(parameter(&mut s, "Height")["value"], 60.0);
    assert_eq!(parameter(&mut s, "Thickness")["max"], 200.0);
    assert_eq!(
        relation(&mut s, r"PartBody\Sketch.1\wide")["formula"],
        "Width"
    );
    assert_eq!(
        relation(&mut s, r"PartBody\Sketch.1\6")["formula"],
        "Height"
    );
    assert_eq!(
        relation(&mut s, r"PartBody\Pad.1\length")["formula"],
        "Thickness"
    );
    let data = run(&mut s, "relations.list", json!({})).data;
    assert!(data.as_array().unwrap().iter().all(|r| r["state"] == "ok"));
    volume(&mut s, 120_000.0);
    run(
        &mut s,
        "param.set",
        json!({"name": "Width", "value": "80mm"}),
    );
    volume(&mut s, 80_000.0);
}

#[test]
fn a_damaged_formula_opens_in_error_with_its_value() {
    let mut s = built();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.mfd");
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    let loaded = mf_doc::load_document(&path).unwrap();
    let mut doc = loaded.document;
    let set = doc.nodes().find(|n| n.name == "Parameters").unwrap().id;
    let mut damaged = doc.node(set).unwrap().params.get("Height").unwrap().clone();
    let pad = doc.nodes().find(|n| n.name == "Pad.1").unwrap().id;
    let mut huge = doc.node(pad).unwrap().params.get("length").unwrap().clone();
    damaged.expr = Some("Width / / (".to_owned());
    huge.expr = Some("(".repeat(100_000));
    doc.transact("damage", |tx| {
        tx.set_param(set, "Height", damaged)?;
        tx.set_param(pad, "length", huge)
    })
    .unwrap();
    mf_doc::save_document(&path, &doc, &loaded.extra_sections).unwrap();
    let mut s = session();
    let report = s.open(&path).unwrap();
    one_error(&report, &["formula of Height", "Width / / ("]);
    one_error(&report, &[r"Pad.1\length", "longer than"]);
    assert_eq!(parameter(&mut s, "Height")["value"], 50.0);
    assert_eq!(parameter(&mut s, "Height")["state"], "error");
    volume(&mut s, 80_000.0);
    let report = run(
        &mut s,
        "param.set",
        json!({"name": "Height", "formula": "Width"}),
    );
    assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
    volume(&mut s, 80.0 * 80.0 * 20.0);
}

fn evaluations(s: &Session) -> u64 {
    s.active().unwrap().document().formula_evaluations()
}

#[test]
fn only_downstream_formulas_are_evaluated() {
    let mut s = built();
    run(
        &mut s,
        "param.create",
        json!({"name": "Free", "type": "length", "value": 1}),
    );
    let pad = node(&s, "Pad.1").0;
    // Nothing a formula reads or writes.
    let before = evaluations(&s);
    run(&mut s, "param.set", json!({"name": "Free", "value": 2}));
    run(
        &mut s,
        "param.set",
        json!({"name": "Free", "comment": "idle"}),
    );
    run(
        &mut s,
        "param.create",
        json!({"name": "Free 2", "type": "real", "value": 1}),
    );
    run(
        &mut s,
        "feature.set_param",
        json!({"node": pad, "name": "mirrored", "value": true}),
    );
    run(
        &mut s,
        "feature.rename",
        json!({"node": pad, "name": "Boss"}),
    );
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.redo", json!({}));
    let second = insert(&mut s, "prim.block", json!({})).node.unwrap();
    run(&mut s, "feature.delete", json!({"node": second.0}));
    assert_eq!(evaluations(&s), before);
    // Height follows Width; the two driven dimensions follow them. The pad
    // reads Thickness only.
    run(&mut s, "param.set", json!({"name": "Width", "value": 90}));
    assert_eq!(evaluations(&s) - before, 3);
    let before = evaluations(&s);
    run(
        &mut s,
        "param.set",
        json!({"name": "Thickness", "value": 25}),
    );
    assert_eq!(evaluations(&s) - before, 1);
}

#[test]
fn formula_commands_take_name_like_set_param() {
    let mut s = built();
    let pad = node(&s, "Pad.1").0;
    let set = json!({"node": pad, "name": "length", "formula": "Thickness * 2"});
    run(&mut s, "feature.set_formula", set);
    volume(&mut s, 80.0 * 50.0 * 40.0);
    run(
        &mut s,
        "feature.clear_formula",
        json!({"node": pad, "name": "length"}),
    );
    for args in [
        json!({"node": pad, "formula": "1mm"}),
        json!({"node": pad, "name": "length", "param": "reverse", "formula": "1mm"}),
    ] {
        fail(&mut s, "feature.set_formula", args);
    }
}
