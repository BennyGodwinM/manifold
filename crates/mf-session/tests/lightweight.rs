//! Opening from the display cache runs no evaluator.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_doc::{Codec, Container, Section};
use mf_session::{Mode, TreeState};
use serde_json::json;

#[test]
fn opening_runs_no_evaluator_and_keeps_the_mesh_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let mut s = session();
    all_primitives(&mut s);
    let torus = node(&s, "Torus.1");
    run(
        &mut s,
        "feature.set_param",
        json!({"node": torus, "name": "minor_radius", "value": 50}),
    );
    let before = s.scene().unwrap();
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );

    let mut s = session();
    run(&mut s, "doc.open", json!({"path": path.to_str().unwrap()}));
    let scene = s.scene().unwrap();
    assert_eq!(picture(&scene), picture(&before));
    let tree = s.tree().unwrap();
    let torus_entry = find(&tree, "Torus.1").unwrap();
    assert_eq!(torus_entry.state, TreeState::Error);
    assert!(torus_entry.message.as_ref().unwrap().contains("Torus.1"));
    assert_eq!(find(&tree, "Block.1").unwrap().state, TreeState::Ok);
    // What builds on the torus failed with it.
    assert_eq!(find(&tree, "Prism.1").unwrap().state, TreeState::Error);
    assert_eq!(s.features().evaluation_count(), 0);
    assert_eq!(s.active().unwrap().shapes().tessellations(), 0);
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);

    // Selection, visibility and saving stay lightweight.
    let block = node(&s, "Block.1");
    run(&mut s, "select.set", json!({"nodes": [block]}));
    run(
        &mut s,
        "node.set_visible",
        json!({"node": block, "visible": false}),
    );
    assert_eq!(
        s.scene()
            .unwrap()
            .instances
            .iter()
            .filter(|i| i.visible)
            .count(),
        3
    );
    run(&mut s, "doc.save", json!({}));
    assert_eq!(s.features().evaluation_count(), 0);

    // Editing builds the geometry: the body is meshed as it was, then as it
    // became.
    run(
        &mut s,
        "feature.set_param",
        json!({"node": torus, "name": "minor_radius", "value": 2}),
    );
    assert_eq!(s.active().unwrap().mode(), Mode::Design);
    assert!(s.features().evaluation_count() > 0);
    assert_eq!(s.active().unwrap().shapes().tessellations(), 2);
    // Six features, one of them hidden.
    assert_eq!(s.scene().unwrap().instances.len(), 5);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.scene().unwrap().instances.len(), 3);
}

fn save_block(path: &std::path::Path) {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
}

fn open_rebuilds(path: &std::path::Path) -> bool {
    let mut s = session();
    let report = run(&mut s, "doc.open", json!({"path": path.to_str().unwrap()}));
    assert_eq!(s.scene().unwrap().instances.len(), 1);
    report.data["rebuilt"].as_bool().unwrap()
}

#[test]
fn a_missing_or_broken_cache_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    save_block(&path);
    assert!(!open_rebuilds(&path));
    let original = Container::open(&path).unwrap();
    let mut without = original.clone();
    without.sections.retain(|s| s.tag() != *b"DISP");
    without.save(&path).unwrap();
    assert!(open_rebuilds(&path));
    without
        .sections
        .push(Section::new(*b"DISP", Codec::Lz4, b"nonsense"));
    without.save(&path).unwrap();
    assert!(open_rebuilds(&path));
}

#[test]
fn a_stale_cache_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    save_block(&path);
    // Change the design without touching the cache.
    let loaded = mf_doc::load_document(&path).unwrap();
    let mut doc = loaded.document;
    let block = doc.nodes().find(|n| n.name == "Block.1").unwrap().id;
    doc.transact("x", |tx| {
        tx.set_param(block, "dx", mf_doc::Value::Length(77.0))
    })
    .unwrap();
    mf_doc::save_document(&path, &doc, &loaded.extra_sections).unwrap();
    let mut s = session();
    let report = run(&mut s, "doc.open", json!({"path": path.to_str().unwrap()}));
    assert_eq!(report.data["rebuilt"], json!(true));
    let scene = s.scene().unwrap();
    assert!((scene.bounds.max.x - 77.0).abs() < 1e-6);
}

#[test]
fn other_detail_settings_mean_a_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    save_block(&path);
    let options = mf_session::SessionOptions {
        lods: mf_tess::LodSet::new(vec![mf_tess::TessOptions::default()]).unwrap(),
        ..Default::default()
    };
    let mut s = mf_session::Session::new(options);
    let report = run(&mut s, "doc.open", json!({"path": path.to_str().unwrap()}));
    assert_eq!(report.data["rebuilt"], json!(true));
    let scene = s.scene().unwrap();
    assert!(scene.shapes.values().all(|m| m.lods.len() == 1));
}

#[test]
fn thumbnail_and_unknown_sections_survive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    assert!(s.save_as(&path, Some(b"jpeg")).is_err());
    s.save_as(&path, Some(&png)).unwrap();
    let mut file = Container::open(&path).unwrap();
    file.sections
        .push(Section::new(*b"XTRA", Codec::Raw, b"keep me"));
    file.save(&path).unwrap();
    let mut s = session();
    run(&mut s, "doc.open", json!({"path": path.to_str().unwrap()}));
    insert(&mut s, "prim.block", json!({}));
    run(&mut s, "doc.save", json!({}));
    let file = Container::open(&path).unwrap();
    assert_eq!(file.section(*b"XTRA").unwrap().data().unwrap(), b"keep me");
    assert_eq!(file.section(*b"THMB").unwrap().data().unwrap(), png);
}
