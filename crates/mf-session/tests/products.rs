//! Instances of embedded definitions and of referenced files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_session::{Mode, TreeState};
use serde_json::json;

fn instance(s: &mut mf_session::Session, args: serde_json::Value) -> mf_session::NodeId {
    let r = run(s, "product.insert_instance", args);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r.node.unwrap()
}

#[test]
fn embedded_instances_share_shapes_and_definitions_are_not_drawn() {
    let mut s = session();
    let parts = product_with_parts(&mut s, 2);
    assert!(s.scene().unwrap().instances.is_empty());
    for i in 0..6 {
        instance(
            &mut s,
            json!({"definition": parts[i % 2], "placement": at(i as f64 * 20.0, 0.0, 0.0)}),
        );
    }
    let scene = s.scene().unwrap();
    assert_eq!(scene.instances.len(), 6);
    assert_eq!(scene.shapes.len(), 2);
    assert_eq!(scene.instances[4].transform[12], 80.0);
    assert_eq!(scene.bounds.max.x, 102.0);
}

#[test]
fn nested_assemblies_compose_placements() {
    let mut s = session();
    let parts = product_with_parts(&mut s, 1);
    let definitions = node(&s, "Definitions");
    let group = run(
        &mut s,
        "feature.insert",
        json!({"kind": "asm.group", "parent": definitions}),
    )
    .node
    .unwrap();
    for x in [0.0, 10.0] {
        instance(
            &mut s,
            json!({"definition": parts[0], "parent": group, "placement": at(x, 0.0, 0.0)}),
        );
    }
    let a = instance(
        &mut s,
        json!({"definition": group, "placement": at(0.0, 100.0, 0.0)}),
    );
    instance(
        &mut s,
        json!({"definition": group, "placement": at(0.0, 200.0, 0.0)}),
    );
    let scene = s.scene().unwrap();
    assert_eq!(scene.instances.len(), 4);
    let ids: std::collections::BTreeSet<_> = scene.instances.iter().map(|i| i.pick_id).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(scene.instances[1].transform[12..14], [10.0, 100.0]);
    // Moving the assembly instance moves what it encloses.
    run(
        &mut s,
        "feature.set_param",
        json!({"node": a, "name": "placement", "value": at(0.0, 300.0, 0.0)}),
    );
    let delta = s.scene_delta(scene.revision).unwrap();
    assert_eq!(delta.changed.len(), 2);
    assert!(delta.changed.iter().all(|i| i.transform[13] == 300.0));
    run(&mut s, "select.set", json!({"nodes": [a]}));
    assert_eq!(
        s.scene()
            .unwrap()
            .instances
            .iter()
            .filter(|i| i.selected)
            .count(),
        2
    );
    let volume = s.mass_of(node(&s, "Asm")).unwrap().volume;
    assert!((volume - 400.0).abs() < 1e-6, "{volume}");
    assert!((s.mass_of(parts[0]).unwrap().volume - 100.0).abs() < 1e-6);
    let assembly = s.mass_of(group).unwrap();
    assert!((assembly.volume - 200.0).abs() < 1e-6);
    assert!(
        (assembly.centroid[0] - 5.5).abs() < 1e-6,
        "{:?}",
        assembly.centroid
    );
}

#[test]
fn cycles_and_bad_sources_are_refused() {
    let mut s = session();
    let parts = product_with_parts(&mut s, 1);
    let definitions = node(&s, "Definitions");
    let group = run(
        &mut s,
        "feature.insert",
        json!({"kind": "asm.group", "parent": definitions}),
    )
    .node
    .unwrap();
    let message = fail(
        &mut s,
        "product.insert_instance",
        json!({"definition": group, "parent": group}),
    );
    assert!(
        message.contains("inside itself") || message.contains("cycle"),
        "{message}"
    );
    fail(
        &mut s,
        "product.insert_instance",
        json!({"definition": definitions}),
    );
    fail(
        &mut s,
        "product.insert_instance",
        json!({"definition": 777}),
    );
    fail(
        &mut s,
        "product.insert_instance",
        json!({"definition": parts[0], "path": "a.mfd"}),
    );
    fail(
        &mut s,
        "product.insert_instance",
        json!({"definition": parts[0], "placement": [1, 2]}),
    );
    let mut scaled = at(0.0, 0.0, 0.0);
    scaled[0] = 2.0;
    fail(
        &mut s,
        "product.insert_instance",
        json!({"definition": parts[0], "placement": scaled}),
    );
    let used = instance(&mut s, json!({"definition": parts[0]}));
    let message = fail(&mut s, "feature.delete", json!({"node": parts[0]}));
    assert!(message.contains("Def.0"), "{message}");
    run(&mut s, "feature.delete", json!({"node": used}));
    run(&mut s, "feature.delete", json!({"node": parts[0]}));
}

fn part_file(path: &std::path::Path, dx: f64) {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({"dx": dx}));
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
}

#[test]
fn referenced_files_load_lightweight_and_missing_ones_are_reported_per_instance() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("parts")).unwrap();
    part_file(&dir.path().join("parts/a.mfd"), 3.0);
    let product = dir.path().join("asm.mfd");

    let mut s = session();
    run(&mut s, "doc.new_product", json!({}));
    fail(
        &mut s,
        "product.insert_instance",
        json!({"path": "parts/a.mfd"}),
    );
    run(
        &mut s,
        "doc.save_as",
        json!({"path": product.to_str().unwrap()}),
    );
    fail(
        &mut s,
        "product.insert_instance",
        json!({"path": "../a.mfd"}),
    );
    fail(
        &mut s,
        "product.insert_instance",
        json!({"path": "C:/a.mfd"}),
    );
    instance(
        &mut s,
        json!({"path": "parts/a.mfd", "placement": at(10.0, 0.0, 0.0)}),
    );
    let missing = run(
        &mut s,
        "product.insert_instance",
        json!({"path": "parts/gone.mfd"}),
    );
    assert_eq!(missing.errors.len(), 1);
    assert_eq!(Some(missing.errors[0].node), missing.node);
    assert!(missing.errors[0].message.contains("gone.mfd"));
    let before = s.scene().unwrap();
    assert_eq!(before.instances.len(), 1);
    run(&mut s, "doc.save", json!({}));

    let mut s = session();
    let report = run(
        &mut s,
        "doc.open",
        json!({"path": product.to_str().unwrap()}),
    );
    assert_eq!(report.errors.len(), 1);
    assert_eq!(s.features().evaluation_count(), 0);
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    assert_eq!(picture(&s.scene().unwrap()), picture(&before));
    let tree = s.tree().unwrap();
    assert_eq!(find(&tree, "gone.1").unwrap().state, TreeState::Error);
    assert_eq!(find(&tree, "a.1").unwrap().state, TreeState::Ok);
    let root = mf_session::NodeId(1);
    assert!((s.mass_of(root).unwrap().volume - 300.0).abs() < 1e-6);
    // The file appears.
    part_file(&dir.path().join("parts/gone.mfd"), 5.0);
    let report = run(&mut s, "product.refresh", json!({}));
    assert!(report.errors.is_empty());
    assert_eq!(s.scene().unwrap().instances.len(), 2);
}

#[test]
fn saving_an_open_part_updates_the_open_product() {
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("a.mfd");
    part_file(&part, 3.0);
    let mut s = session();
    let product = run(&mut s, "doc.new_product", json!({})).document.unwrap();
    run(
        &mut s,
        "doc.save_as",
        json!({"path": dir.path().join("asm.mfd").to_str().unwrap()}),
    );
    instance(&mut s, json!({"path": "a.mfd"}));
    let start = s.scene().unwrap();
    run(&mut s, "doc.open", json!({"path": part.to_str().unwrap()}));
    let block = node(&s, "Block.1");
    run(
        &mut s,
        "feature.set_param",
        json!({"node": block, "name": "dx", "value": 8}),
    );
    run(&mut s, "doc.save", json!({}));
    run(&mut s, "doc.activate", json!({"doc": product}));
    let delta = s.scene_delta(start.revision).unwrap();
    assert_eq!(delta.changed.len(), 1);
    assert_eq!(s.scene().unwrap().bounds.max.x, 8.0);
}

#[test]
fn products_referencing_each_other_end_with_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.mfd"), dir.path().join("b.mfd"));
    for (file, other) in [(&a, "b.mfd"), (&b, "a.mfd")] {
        let mut s = session();
        run(&mut s, "doc.new_product", json!({}));
        run(
            &mut s,
            "doc.save_as",
            json!({"path": file.to_str().unwrap()}),
        );
        run(&mut s, "product.insert_instance", json!({"path": other}));
        run(&mut s, "doc.save", json!({}));
    }
    let mut s = session();
    let report = run(&mut s, "doc.open", json!({"path": a.to_str().unwrap()}));
    assert!(
        report.errors[0].message.contains("itself"),
        "{:?}",
        report.errors
    );
}

#[test]
fn stress_product_command() {
    let mut s = session();
    run(
        &mut s,
        "debug.stress_product",
        json!({"shapes": 7, "instances": 40}),
    );
    let scene = s.scene().unwrap();
    assert_eq!((scene.instances.len(), scene.shapes.len()), (40, 7));
    assert!(s.report_errors_is_empty());
}

trait Errors {
    fn report_errors_is_empty(&mut self) -> bool;
}

impl Errors for mf_session::Session {
    fn report_errors_is_empty(&mut self) -> bool {
        run(self, "doc.design_mode", json!({})).errors.is_empty()
    }
}
