//! Scripted end-to-end flows through the command table.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;

use common::*;
use mf_math::Tol;
use mf_session::{Mode, SessionError, TreeState, command_registry, command_table};
use serde_json::json;

#[test]
fn full_flow_part_insert_edit_undo_save_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("part.mfd");
    let mut s = session();
    all_primitives(&mut s);
    let n = node(&s, "Block.1");
    run(
        &mut s,
        "feature.set_param",
        json!({"node": n, "name": "dx", "value": 25}),
    );
    let n = node(&s, "Sphere.1");
    run(&mut s, "feature.rename", json!({"node": n, "name": "Ball"}));
    let n = node(&s, "Torus.1");
    run(
        &mut s,
        "node.set_visible",
        json!({"node": n, "visible": false}),
    );
    let done = s.active().unwrap().document().clone();
    let scene = s.scene().unwrap();
    // A hidden feature of a body contributes nothing to the scene.
    assert_eq!(scene.instances.len(), 5);
    assert!(scene.instances.iter().all(|i| i.visible && i.node != n));

    let template = {
        let mut t = session();
        run(&mut t, "doc.new_part", json!({"name": "All"}));
        t.active().unwrap().document().clone()
    };
    let mut undone = 0;
    while !run(&mut s, "edit.undo", json!({})).data["step"].is_null() {
        undone += 1;
    }
    assert_eq!(undone, 9);
    assert_eq!(*s.active().unwrap().document(), template);
    assert!(s.scene().unwrap().instances.is_empty());
    while !run(&mut s, "edit.redo", json!({})).data["step"].is_null() {}
    assert_eq!(*s.active().unwrap().document(), done);
    assert_eq!(picture(&s.scene().unwrap()), picture(&scene));

    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    assert!(!s.active().unwrap().is_dirty());
    run(&mut s, "doc.close", json!({}));
    assert!(s.active().is_none());
    let report = run(&mut s, "doc.open", json!({"path": path.to_str().unwrap()}));
    assert_eq!(report.data["rebuilt"], json!(false));
    assert_eq!(*s.active().unwrap().document(), done);
    assert_eq!(picture(&s.scene().unwrap()), picture(&scene));
}

#[test]
fn every_body_is_valid() {
    let mut s = session();
    all_primitives(&mut s);
    let doc = s.active().unwrap().document();
    let mut count = 0;
    for n in doc.nodes() {
        if let Some(out) = doc.output_as::<mf_feat::FeatureOutput>(n.id) {
            for body in out.solids() {
                assert!(body.check(&Tol::default()).is_empty());
                count += 1;
            }
        }
    }
    assert_eq!(count, 7); // six features and their body
}

fn volume(s: &mut mf_session::Session, name: &str) -> f64 {
    let id = node(s, name);
    run(s, "measure.mass_properties", json!({"node": id})).data["volume"]
        .as_f64()
        .unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs(), "{a} != {b}");
}

#[test]
fn mass_properties_match_closed_forms() {
    let mut s = session();
    all_primitives(&mut s);
    let expected = [
        ("Block.1", 1000.0),
        ("Cylinder.1", PI * 250.0),
        ("Cone.1", PI * 10.0 / 3.0 * 39.0),
        ("Sphere.1", 4.0 / 3.0 * PI * 125.0),
        ("Torus.1", 2.0 * PI * PI * 40.0),
        ("Prism.1", 400.0),
    ];
    // A feature stands for the solid of the body up to it.
    let mut total = 0.0;
    for (name, v) in expected {
        total += v;
        close(volume(&mut s, name), total);
    }
    close(volume(&mut s, "PartBody"), total);
    close(volume(&mut s, "All"), total);
    let block = node(&s, "Block.1");
    let m = s.mass_of(block).unwrap();
    assert_eq!(m.centroid.map(|c| (c * 1e6).round()), [5e6, 5e6, 5e6]);
    close(m.area, 600.0);
    close(m.inertia[0][0], 1000.0 * 200.0 / 12.0);
}

#[test]
fn delete_suppress_and_their_undo() {
    let mut s = session();
    all_primitives(&mut s);
    let block = node(&s, "Block.1");
    run(&mut s, "feature.suppress", json!({"node": block}));
    assert_eq!(s.scene().unwrap().instances.len(), 5);
    let tree = s.tree().unwrap();
    assert_eq!(find(&tree, "Block.1").unwrap().state, TreeState::Suppressed);
    assert_eq!(find(&tree, "PartBody").unwrap().state, TreeState::Ok);
    run(
        &mut s,
        "feature.suppress",
        json!({"node": block, "suppressed": false}),
    );
    assert_eq!(s.scene().unwrap().instances.len(), 6);
    run(&mut s, "feature.delete", json!({"node": block}));
    assert_eq!(s.scene().unwrap().instances.len(), 5);
    assert!(s.active().unwrap().document().node(block).is_none());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.scene().unwrap().instances.len(), 6);
    let n = node(&s, "PartBody");
    run(&mut s, "feature.delete", json!({"node": n}));
    assert!(s.scene().unwrap().instances.is_empty());
    assert!(fail(&mut s, "feature.insert", json!({"kind": "prim.block"})).contains("no body"));
}

#[test]
fn selection_and_picking() {
    let mut s = session();
    all_primitives(&mut s);
    let scene = s.scene().unwrap();
    for i in &scene.instances {
        assert_ne!(i.pick_id, 0);
        assert_eq!(s.node_for_pick(i.pick_id), Some(i.node));
    }
    let block = node(&s, "Block.1");
    let selected = |s: &mut mf_session::Session| {
        s.scene()
            .unwrap()
            .instances
            .iter()
            .filter(|i| i.selected)
            .count()
    };
    run(&mut s, "select.set", json!({"nodes": [block]}));
    assert_eq!(selected(&mut s), 1);
    let n = node(&s, "Cone.1");
    run(&mut s, "select.add", json!({"nodes": [n, block]}));
    assert_eq!(selected(&mut s), 2);
    assert_eq!(s.active().unwrap().selection().len(), 2);
    let n = node(&s, "PartBody");
    run(&mut s, "select.set", json!({"nodes": [n]}));
    assert_eq!(selected(&mut s), 6);
    run(&mut s, "select.clear", json!({}));
    assert_eq!(selected(&mut s), 0);
    fail(&mut s, "select.set", json!({"nodes": [9999]}));
}

#[test]
fn tree_shows_names_icons_and_state() {
    let mut s = session();
    all_primitives(&mut s);
    let tree = s.tree().unwrap();
    assert_eq!(tree.label, "All");
    let body = find(&tree, "PartBody").unwrap();
    assert_eq!(body.children.len(), 6);
    assert_eq!(body.icon, "body");
    assert_eq!(body.children[0].icon, "block");
    assert!(
        body.children
            .iter()
            .all(|c| c.state == TreeState::Ok && c.visible)
    );
}

#[test]
fn renaming_the_root_renames_the_document() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    run(
        &mut s,
        "feature.rename",
        json!({"node": 1, "name": "Housing"}),
    );
    assert_eq!(s.active().unwrap().document().name(), "Housing");
}

#[test]
fn bad_commands_leave_the_document_alone() {
    let mut s = session();
    all_primitives(&mut s);
    let before = s.active().unwrap().document().clone();
    let revision = before.revision();
    let block = node(&s, "Block.1");
    let cases = [
        ("feature.insert", json!({})),
        ("feature.insert", json!({"kind": "prim.nothing"})),
        (
            "feature.insert",
            json!({"kind": "prim.block", "params": {"oops": 1}}),
        ),
        (
            "feature.insert",
            json!({"kind": "prim.block", "params": {"dx": "wide"}}),
        ),
        (
            "feature.insert",
            json!({"kind": "prim.block", "parent": block}),
        ),
        ("feature.insert", json!({"kind": "instance"})),
        ("feature.insert", json!({"kind": "prim.block", "colour": 1})),
        (
            "feature.set_param",
            json!({"node": 4040, "name": "dx", "value": 1}),
        ),
        (
            "feature.set_param",
            json!({"node": block, "name": "dx", "value": -1}),
        ),
        (
            "feature.set_param",
            json!({"node": block, "name": "members", "value": []}),
        ),
        ("feature.set_param", json!({"node": block, "name": "dx"})),
        ("feature.rename", json!({"node": block, "name": "  "})),
        ("feature.rename", json!({"node": "two", "name": "a"})),
        ("feature.delete", json!({"node": 1})),
        ("feature.suppress", json!({"node": 1})),
        ("node.set_visible", json!({"node": block})),
        (
            "measure.mass_properties",
            json!({"node": node(&s, "xy plane")}),
        ),
        ("product.insert_instance", json!({"definition": block})),
        ("doc.save", json!({})),
        ("doc.activate", json!({"doc": 99})),
        ("doc.open", json!({"path": "does/not/exist.mfd"})),
        ("debug.stress_product", json!({"shapes": 0})),
        ("no.such.command", json!({})),
    ];
    for (id, args) in cases {
        fail(&mut s, id, args);
    }
    assert_eq!(*s.active().unwrap().document(), before);
    assert_eq!(s.active().unwrap().document().revision(), revision);
    assert!(s.execute_json("edit.undo", &json!([1])).is_err());
}

#[test]
fn closing_with_changes_needs_discard() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    assert!(!s.active().unwrap().is_dirty());
    insert(&mut s, "prim.block", json!({}));
    assert!(matches!(
        s.close(None, false),
        Err(SessionError::Unsaved(_))
    ));
    run(&mut s, "doc.close", json!({"discard": true}));
    assert!(s.active().is_none());
    assert!(fail(&mut s, "edit.undo", json!({})).contains("no document"));
}

#[test]
fn several_documents_and_activation() {
    let mut s = session();
    let a = run(&mut s, "doc.new_part", json!({"name": "A"}))
        .document
        .unwrap();
    let b = run(&mut s, "doc.new_part", json!({"name": "B"}))
        .document
        .unwrap();
    assert_eq!(s.documents().count(), 2);
    assert_eq!(s.active().unwrap().id(), b);
    run(&mut s, "doc.activate", json!({"doc": a}));
    assert_eq!(s.active().unwrap().document().name(), "A");
    run(&mut s, "doc.close", json!({"doc": a}));
    assert_eq!(s.active().unwrap().id(), b);
}

#[test]
fn command_table_is_unique_and_registers() {
    let table = command_table();
    let registry = command_registry().unwrap();
    assert_eq!(registry.list().count(), table.len());
    for id in [
        "doc.new_part",
        "doc.new_product",
        "doc.open",
        "doc.save",
        "doc.save_as",
        "doc.close",
        "doc.activate",
        "edit.undo",
        "edit.redo",
        "feature.insert",
        "feature.set_param",
        "feature.rename",
        "feature.delete",
        "feature.suppress",
        "node.set_visible",
        "select.set",
        "select.add",
        "select.clear",
        "product.insert_instance",
        "measure.mass_properties",
        "debug.stress_product",
    ] {
        assert!(registry.meta(id).is_some(), "{id}");
    }
    let mut s = session();
    registry
        .execute("doc.new_part", &mut s, &Default::default())
        .unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Design);
}

#[test]
fn settings_reach_the_session() {
    let mut settings = mf_cmd::Settings::new();
    mf_session::SessionOptions::define_settings(&mut settings).unwrap();
    settings
        .set("tess.lod0.chord", mf_cmd::SettingValue::Float(0.05))
        .unwrap();
    settings
        .set("edit.undo_depth", mf_cmd::SettingValue::Int(1))
        .unwrap();
    let options = mf_session::SessionOptions::from_settings(&settings);
    assert_eq!(options.lods.levels()[0].chord_tol, 0.05);
    let mut s = mf_session::Session::new(options);
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    insert(&mut s, "prim.block", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert!(run(&mut s, "edit.undo", json!({})).data["step"].is_null());
}

#[test]
fn opening_an_open_file_activates_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Case.mfd");
    let mut s = session();
    let first = run(&mut s, "doc.new_part", json!({})).document;
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    run(&mut s, "doc.new_part", json!({}));
    let other = dir.path().join(".").join("Case.mfd");
    let report = run(&mut s, "doc.open", json!({"path": other.to_str().unwrap()}));
    assert_eq!(report.document, first);
    assert_eq!(s.documents().count(), 2);
}

#[test]
fn a_prism_profile_is_edited_as_a_list_of_points() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    let prism = insert(&mut s, "prim.prism", json!({})).node.unwrap();
    let square = json!([[0, 0], [4, 0], [4, 4], [0, 4]]);
    let report = run(
        &mut s,
        "feature.set_param",
        json!({"node": prism, "name": "profile", "value": square}),
    );
    assert!(report.errors.is_empty());
    assert!((s.mass_of(prism).unwrap().volume - 160.0).abs() < 1e-6);
}
