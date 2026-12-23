//! Failing features and random command sequences.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_session::{Session, TreeState};
use proptest::prelude::*;
use serde_json::{Value, json};

#[test]
fn a_failing_feature_is_marked_and_undo_restores_it() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    let torus = insert(&mut s, "prim.torus", json!({})).node.unwrap();
    insert(&mut s, "prim.block", json!({}));
    let good = s.scene().unwrap();
    let report = run(
        &mut s,
        "feature.set_param",
        json!({"node": torus, "name": "minor_radius", "value": 15}),
    );
    let failed: Vec<_> = report.errors.iter().map(|e| e.name.as_str()).collect();
    // The block builds on the torus, so it fails with it.
    assert_eq!(failed, ["PartBody", "Torus.1", "Block.1"]);
    assert!(report.errors[1].message.starts_with("Torus.1:"));
    assert!(report.errors[0].message.contains("Torus.1"));
    assert!(report.errors[2].message.contains("Torus.1"));
    let tree = s.tree().unwrap();
    assert_eq!(find(&tree, "Torus.1").unwrap().state, TreeState::Error);
    assert_eq!(find(&tree, "Block.1").unwrap().state, TreeState::Error);
    // Nothing was built before the failure.
    assert_eq!(s.scene().unwrap().instances.len(), 0);
    let report = run(&mut s, "edit.undo", json!({}));
    assert!(report.errors.is_empty());
    assert_eq!(picture(&s.scene().unwrap()), picture(&good));
}

#[derive(Debug, Clone)]
struct Step {
    command: usize,
    node: u64,
    kind: usize,
    number: f64,
    junk: usize,
}

const COMMANDS: [&str; 17] = [
    "feature.insert",
    "feature.set_param",
    "feature.rename",
    "feature.delete",
    "feature.suppress",
    "node.set_visible",
    "select.set",
    "select.add",
    "select.clear",
    "edit.undo",
    "edit.redo",
    "measure.mass_properties",
    "product.insert_instance",
    "feature.insert",
    "feature.set_param",
    "part.define_in_work",
    "feature.reorder",
];
const KINDS: [&str; 10] = [
    "prim.block",
    "prim.cylinder",
    "prim.cone",
    "prim.sphere",
    "prim.torus",
    "prim.prism",
    "ref.plane",
    "part.body",
    "asm.group",
    "bogus",
];
const PARAMS: [&str; 10] = [
    "dx",
    "radius",
    "height",
    "minor_radius",
    "profile",
    "placement",
    "origin",
    "members",
    "in_work",
    "zz",
];

fn junk(step: &Step) -> Value {
    match step.junk {
        0 => json!("text"),
        1 => json!(null),
        2 => json!([1, 2, 3]),
        3 => json!(-step.number),
        4 => json!([[0, 0], [step.number, 0], [0, 3]]),
        5 => json!(at(step.number, 0.0, 0.0)),
        6 => json!({"x": 1}),
        _ => json!(step.number),
    }
}

fn args(step: &Step) -> Value {
    let node = step.node;
    let kind = KINDS[step.kind % KINDS.len()];
    let name = PARAMS[step.kind % PARAMS.len()];
    match COMMANDS[step.command] {
        "feature.insert" if step.junk > 6 => json!({"kind": kind}),
        "feature.insert" => json!({"kind": kind, "parent": node, "params": {name: junk(step)}}),
        "feature.set_param" => json!({"node": node, "name": name, "value": junk(step)}),
        "feature.rename" => json!({"node": node, "name": junk(step)}),
        "feature.delete" | "measure.mass_properties" | "part.define_in_work" => {
            json!({"node": node})
        }
        "feature.reorder" => json!({"node": node, "index": step.junk % 5}),
        "feature.suppress" => json!({"node": node, "suppressed": step.junk.is_multiple_of(2)}),
        "node.set_visible" => json!({"node": node, "visible": step.junk.is_multiple_of(2)}),
        "select.set" | "select.add" => json!({"nodes": [node, step.kind]}),
        "product.insert_instance" => json!({"definition": node, "parent": step.kind}),
        _ => json!({}),
    }
}

fn step() -> impl Strategy<Value = Step> {
    (
        0..COMMANDS.len(),
        0u64..16,
        0usize..90,
        0.0f64..30.0,
        0usize..10,
    )
        .prop_map(|(command, node, kind, number, junk)| Step {
            command,
            node,
            kind,
            number,
            junk,
        })
}

/// The document's own rules, checked through a save and load.
fn consistent(s: &mut Session) {
    let doc = s.active().unwrap().document();
    assert_eq!(doc.topological_order().len(), doc.len());
    for n in doc.nodes() {
        for &c in &n.children {
            assert_eq!(doc.node(c).unwrap().parent, Some(n.id));
        }
        for (_, p) in n.params.iter() {
            p.validate().unwrap();
            for &r in p.value.refs() {
                assert!(doc.node(r).is_some(), "{} refers to missing {r}", n.name);
            }
        }
        if n.kind == "part.body" {
            consistent_body(doc, n);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.mfd");
    mf_doc::save_document(&path, doc, &[]).unwrap();
    assert_eq!(mf_doc::load_document(&path).unwrap().document, *doc);
    s.scene().unwrap();
    s.tree().unwrap();
}

/// The features of a body form a chain, and the body depends on the last one
/// up to its in-work object.
fn consistent_body(doc: &mf_doc::Document, body: &mf_doc::Node) {
    let is_feature = |c: &mf_doc::NodeId| {
        let c = doc.node(*c).unwrap();
        !c.is_suppressed() && (c.kind.starts_with("prim.") || c.kind == "part.body")
    };
    let end = match body.params.value("in_work") {
        None => body.children.len(),
        Some(v) => {
            let in_work = v.refs()[0];
            let at = body.children.iter().position(|&c| c == in_work);
            at.expect("the in-work object is a child") + 1
        }
    };
    let result = body.children[..end].iter().rfind(|c| is_feature(c));
    assert_eq!(
        doc.result_feature(body.id),
        result.copied(),
        "{}",
        body.name
    );
    if let Some(result) = result {
        assert!(doc.inputs_of(body.id).contains(result), "{}", body.name);
    }
    let mut previous = None;
    for &c in &body.children {
        let kind = &doc.node(c).unwrap().kind;
        if kind.starts_with("prim.") || kind == "part.body" {
            if let Some(previous) = previous {
                assert!(doc.inputs_of(c).contains(&previous), "{}", body.name);
            }
            if is_feature(&c) {
                previous = Some(c);
            }
        }
    }
}

fn run_sequence(product: bool, steps: &[Step]) {
    let mut s = session();
    let new = if product {
        "doc.new_product"
    } else {
        "doc.new_part"
    };
    run(&mut s, new, json!({}));
    let template = s.active().unwrap().document().clone();
    for step in steps {
        let before = s.active().unwrap().document().clone();
        if s.execute_json(COMMANDS[step.command], &args(step)).is_err() {
            assert_eq!(*s.active().unwrap().document(), before, "{step:?}");
        }
    }
    consistent(&mut s);
    while !run(&mut s, "edit.undo", json!({})).data["step"].is_null() {}
    assert_eq!(*s.active().unwrap().document(), template);
    consistent(&mut s);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn random_commands_on_a_part(steps in proptest::collection::vec(step(), 1..40)) {
        run_sequence(false, &steps);
    }

    #[test]
    fn random_commands_on_a_product(steps in proptest::collection::vec(step(), 1..40)) {
        run_sequence(true, &steps);
    }
}
