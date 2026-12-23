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
    assert_eq!(failed, ["PartBody", "Torus.1"]);
    assert!(report.errors[1].message.starts_with("Torus.1:"));
    assert!(report.errors[0].message.contains("Torus.1"));
    let tree = s.tree().unwrap();
    assert_eq!(find(&tree, "Torus.1").unwrap().state, TreeState::Error);
    assert_eq!(find(&tree, "Block.1").unwrap().state, TreeState::Ok);
    assert_eq!(s.scene().unwrap().instances.len(), 1);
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

const COMMANDS: [&str; 15] = [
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
const PARAMS: [&str; 9] = [
    "dx",
    "radius",
    "height",
    "minor_radius",
    "profile",
    "placement",
    "origin",
    "members",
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
        "feature.delete" | "measure.mass_properties" => json!({"node": node}),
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
        if n.kind == "part.body" && !n.is_suppressed() {
            let members = n.params.value("members").map_or(&[][..], |v| v.refs());
            let solids: Vec<_> = n
                .children
                .iter()
                .copied()
                .filter(|&c| {
                    let c = doc.node(c).unwrap();
                    !c.is_suppressed() && (c.kind.starts_with("prim.") || c.kind == "part.body")
                })
                .collect();
            assert_eq!(members, solids, "{}", n.name);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.mfd");
    mf_doc::save_document(&path, doc, &[]).unwrap();
    assert_eq!(mf_doc::load_document(&path).unwrap().document, *doc);
    s.scene().unwrap();
    s.tree().unwrap();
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
