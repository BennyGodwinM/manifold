//! `feature.delete` on a node that others use: refused, or taking them with
//! it, or leaving them with their missing references.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_session::Session;
use serde_json::{Value, json};

fn feature(s: &mut Session, kind: &str, params: Value) -> u64 {
    let r = insert(s, kind, params);
    assert!(r.errors.is_empty(), "{kind}: {:?}", r.errors);
    r.node.unwrap().0
}

/// A sketch on `support` holding one rectangle.
fn rectangle(s: &mut Session, support: Value, lo: [f64; 2], hi: [f64; 2]) -> u64 {
    let sketch = run(s, "sketch.create", json!({ "support": support }))
        .node
        .unwrap()
        .0;
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    let points = corners
        .iter()
        .map(|at| json!({ "op": "add_point", "at": at }));
    let lines = (0..4).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % 4 }));
    let ops: Vec<Value> = points.chain(lines).collect();
    run(s, "sketch.edit", json!({ "node": sketch, "ops": ops }));
    sketch
}

/// Sketch.1, Pad.1 on it, Sketch.2 on the pad's top face, Pocket.1 on that.
struct Part {
    s: Session,
    base: u64,
    pad: u64,
    on_top: u64,
    pocket: u64,
}

fn part() -> Part {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "Uses" }));
    let base = rectangle(&mut s, json!(2), [0.0, 0.0], [40.0, 30.0]);
    let pad = feature(&mut s, "part.pad", json!({ "profile": base, "length": 20 }));
    let top = json!({ "node": pad, "face": { "feature": pad, "role": "end_cap" } });
    let on_top = rectangle(&mut s, top, [10.0, 5.0], [20.0, 10.0]);
    let pocket = feature(
        &mut s,
        "part.pocket",
        json!({ "profile": on_top, "length": 4 }),
    );
    Part {
        s,
        base,
        pad,
        on_top,
        pocket,
    }
}

fn exists(s: &Session, id: u64) -> bool {
    let doc = s.active().unwrap().document();
    doc.node(mf_session::NodeId(id)).is_some()
}

#[test]
fn deleting_what_is_used_is_refused_and_names_the_dependents() {
    let mut p = part();
    for target in [p.pad, p.base] {
        for args in [
            json!({ "node": target }),
            json!({ "node": target, "dependents": "refuse" }),
        ] {
            let why = fail(&mut p.s, "feature.delete", args);
            assert!(
                why.contains("'Sketch.2'") || why.contains("'Pad.1'"),
                "{why}"
            );
            assert!(why.contains("'Pocket.1'"), "{why}");
        }
    }
    let why = fail(&mut p.s, "feature.delete", json!({ "node": p.pad }));
    assert!(
        why.starts_with("'Pad.1' is used by 'Sketch.2', 'Pocket.1'"),
        "{why}"
    );
    let why = fail(
        &mut p.s,
        "feature.delete_many",
        json!({ "nodes": [p.on_top] }),
    );
    assert!(why.contains("'Pocket.1'"), "{why}");
    let why = fail(
        &mut p.s,
        "feature.delete",
        json!({ "node": p.pad, "dependents": "sometimes" }),
    );
    assert!(why.contains("\"refuse\", \"delete\" or \"keep\""), "{why}");
    for id in [p.base, p.pad, p.on_top, p.pocket] {
        assert!(exists(&p.s, id));
    }
}

#[test]
fn deleting_with_dependents_is_one_undo_step() {
    let mut p = part();
    let r = run(
        &mut p.s,
        "feature.delete",
        json!({ "node": p.pad, "dependents": "delete" }),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        exists(&p.s, p.base),
        "a sketch the pad used is not a dependent"
    );
    for id in [p.pad, p.on_top, p.pocket] {
        assert!(!exists(&p.s, id), "{id}");
    }
    run(&mut p.s, "edit.undo", json!({}));
    for id in [p.pad, p.on_top, p.pocket] {
        assert!(exists(&p.s, id), "{id}");
    }
}

#[test]
fn kept_dependents_report_what_is_missing_and_survive_a_file() {
    let mut p = part();
    for target in [p.base, p.pad] {
        let r = run(
            &mut p.s,
            "feature.delete",
            json!({ "node": target, "dependents": "keep" }),
        );
        assert!(!exists(&p.s, target));
        let broken = if target == p.base { p.pad } else { p.on_top };
        assert!(
            r.errors.iter().any(|e| e.node.0 == broken),
            "{:?}",
            r.errors
        );
        assert!(exists(&p.s, broken) && exists(&p.s, p.pocket));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept.mfd");
        run(&mut p.s, "doc.save_as", json!({ "path": path }));
        let mut again = session();
        again.open(&path).unwrap();
        let r = run(&mut again, "doc.design_mode", json!({}));
        assert!(
            r.errors.iter().any(|e| e.node.0 == broken),
            "{:?}",
            r.errors
        );

        let r = run(&mut p.s, "edit.undo", json!({}));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let r = run(&mut p.s, "edit.redo", json!({}));
        assert!(
            r.errors.iter().any(|e| e.node.0 == broken),
            "{:?}",
            r.errors
        );
        run(&mut p.s, "edit.undo", json!({}));
    }
}

#[test]
fn a_definition_in_use_cannot_leave_its_instances_behind() {
    let mut s = session();
    let parts = product_with_parts(&mut s, 1);
    run(
        &mut s,
        "product.insert_instance",
        json!({ "definition": parts[0] }),
    );
    let why = fail(
        &mut s,
        "feature.delete",
        json!({ "node": parts[0], "dependents": "keep" }),
    );
    assert!(why.contains("cannot exist without 'Def.0'"), "{why}");
    run(
        &mut s,
        "feature.delete",
        json!({ "node": parts[0], "dependents": "delete" }),
    );
}
