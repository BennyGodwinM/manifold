//! Part design: the features of a body are an ordered list, each giving the
//! body as it is after it, and the body shows the in-work one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::f64::consts::PI;

use common::*;
use mf_doc::{Document, NodeId, NodeSpec, Value};
use mf_feat::FeatureOutput;
use mf_session::{Session, TreeNode, TreeState};
use mf_tess::Mesh;
use serde_json::json;

const BLOCK: f64 = 1000.0;
const CYLINDER: f64 = PI * 250.0;
const SPHERE: f64 = PI * 500.0 / 3.0;

/// A new part with a block, a cylinder and a sphere that do not touch.
fn stack(s: &mut Session) -> [NodeId; 3] {
    run(s, "doc.new_part", json!({ "name": "Stack" }));
    [
        ("prim.block", 0.0),
        ("prim.cylinder", 40.0),
        ("prim.sphere", 80.0),
    ]
    .map(|(kind, x)| {
        let r = insert(s, kind, json!({ "placement": at(x, 0.0, 0.0) }));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        r.node.unwrap()
    })
}

fn volume(s: &mut Session, name: &str) -> f64 {
    let id = node(s, name);
    run(s, "measure.mass_properties", json!({ "node": id })).data["volume"]
        .as_f64()
        .unwrap()
}

#[track_caller]
fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs(), "{a} != {b}");
}

/// The nodes of the scene, in scene order.
fn drawn(s: &mut Session) -> Vec<NodeId> {
    s.scene()
        .unwrap()
        .instances
        .iter()
        .map(|i| i.node)
        .collect()
}

/// The names of the features of the body, in tree order.
fn order(tree: &TreeNode) -> Vec<&str> {
    let body = find(tree, "PartBody").unwrap();
    body.children.iter().map(|c| c.label.as_str()).collect()
}

fn inactive(tree: &TreeNode) -> Vec<&str> {
    let body = find(tree, "PartBody").unwrap();
    body.children
        .iter()
        .filter(|c| !c.active)
        .map(|c| c.label.as_str())
        .collect()
}

#[test]
fn the_body_is_the_sum_of_its_features() {
    let mut s = session();
    let [block, cylinder, _] = stack(&mut s);
    close(volume(&mut s, "PartBody"), BLOCK + CYLINDER + SPHERE);
    close(volume(&mut s, "Stack"), BLOCK + CYLINDER + SPHERE);
    // A feature is measured as the solid up to it, and says so.
    close(volume(&mut s, "Block.1"), BLOCK);
    close(volume(&mut s, "Cylinder.1"), BLOCK + CYLINDER);
    let r = run(&mut s, "measure.mass_properties", json!({"node": cylinder}));
    assert_eq!(r.data["cumulative"], json!(true));
    let doc = s.active().unwrap().document();
    let body = node(&s, "PartBody");
    assert_eq!(doc.inputs_of(cylinder), [block]);
    assert!(doc.node(body).unwrap().params.value("members").is_none());

    run(&mut s, "feature.suppress", json!({ "node": cylinder }));
    close(volume(&mut s, "PartBody"), BLOCK + SPHERE);
    assert_eq!(drawn(&mut s).len(), 2);
    run(&mut s, "edit.undo", json!({}));
    close(volume(&mut s, "PartBody"), BLOCK + CYLINDER + SPHERE);

    run(&mut s, "feature.delete", json!({ "node": cylinder }));
    close(volume(&mut s, "PartBody"), BLOCK + SPHERE);
    run(&mut s, "edit.undo", json!({}));
    close(volume(&mut s, "PartBody"), BLOCK + CYLINDER + SPHERE);
    run(&mut s, "edit.redo", json!({}));
    close(volume(&mut s, "PartBody"), BLOCK + SPHERE);
}

#[test]
fn reordering_changes_the_tree_not_the_volume() {
    let mut s = session();
    let [_, _, sphere] = stack(&mut s);
    let before = s.active().unwrap().document().clone();
    run(
        &mut s,
        "feature.reorder",
        json!({"node": sphere, "index": 0}),
    );
    let tree = s.tree().unwrap();
    assert_eq!(order(&tree), ["Sphere.1", "Block.1", "Cylinder.1"]);
    close(volume(&mut s, "PartBody"), BLOCK + CYLINDER + SPHERE);
    close(volume(&mut s, "Block.1"), BLOCK + SPHERE);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(*s.active().unwrap().document(), before);
}

#[test]
fn a_feature_cannot_move_before_what_it_uses() {
    // A block that refers to the cylinder before it, as a sketch-based
    // feature will refer to its support.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("uses.mfd");
    let mut s = session();
    let [_, cylinder, sphere] = stack(&mut s);
    let mut doc: Document = s.active().unwrap().document().clone();
    doc.transact("refer", |tx| {
        tx.set_param(sphere, "support", Value::Ref(cylinder))
    })
    .unwrap();
    mf_doc::save_document(&path, &doc, &[]).unwrap();
    let mut s = session();
    s.open(&path).unwrap();
    let message = fail(
        &mut s,
        "feature.reorder",
        json!({"node": sphere, "index": 0}),
    );
    assert_eq!(
        message,
        "'Sphere.1' uses 'Cylinder.1' and cannot come before it"
    );
    let message = fail(
        &mut s,
        "feature.reorder",
        json!({"node": cylinder, "index": 2}),
    );
    assert_eq!(
        message,
        "'Sphere.1' uses 'Cylinder.1' and cannot come before it"
    );
    run(
        &mut s,
        "feature.reorder",
        json!({"node": cylinder, "index": 0}),
    );
    let root = s.active().unwrap().document().root();
    assert!(
        fail(&mut s, "feature.reorder", json!({"node": root, "index": 0}))
            .contains("is not a feature of a body")
    );
}

#[test]
fn the_in_work_object_ends_the_result() {
    let mut s = session();
    let [block, cylinder, sphere] = stack(&mut s);
    let whole = s.active().unwrap().document().clone();
    let body = node(&s, "PartBody");

    run(&mut s, "part.define_in_work", json!({ "node": block }));
    close(volume(&mut s, "PartBody"), BLOCK);
    assert_eq!(drawn(&mut s), [block]);
    let tree = s.tree().unwrap();
    assert_eq!(inactive(&tree), ["Cylinder.1", "Sphere.1"]);
    assert!(find(&tree, "Block.1").unwrap().in_work);
    assert!(find(&tree, "Block.1").unwrap().active);

    // A new feature goes behind the in-work one and becomes in work.
    let prism = insert(
        &mut s,
        "prim.prism",
        json!({"placement": at(0.0, 40.0, 0.0)}),
    )
    .node
    .unwrap();
    let tree = s.tree().unwrap();
    assert_eq!(
        order(&tree),
        ["Block.1", "Prism.1", "Cylinder.1", "Sphere.1"]
    );
    assert!(find(&tree, "Prism.1").unwrap().in_work);
    close(volume(&mut s, "PartBody"), BLOCK + 400.0);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.active().unwrap().document().node(prism).is_none());
    close(volume(&mut s, "PartBody"), BLOCK);

    // Deleting the in-work object hands over to the feature before it.
    run(&mut s, "part.define_in_work", json!({ "node": cylinder }));
    run(&mut s, "feature.delete", json!({ "node": cylinder }));
    let tree = s.tree().unwrap();
    assert!(find(&tree, "Block.1").unwrap().in_work);
    assert_eq!(inactive(&tree), ["Sphere.1"]);
    run(&mut s, "edit.undo", json!({}));
    close(volume(&mut s, "PartBody"), BLOCK + CYLINDER);

    // A suppressed in-work object leaves the feature before it as result.
    run(&mut s, "feature.suppress", json!({ "node": cylinder }));
    close(volume(&mut s, "PartBody"), BLOCK);
    run(&mut s, "edit.undo", json!({}));

    // The body, or the last feature, gives the whole part again.
    run(&mut s, "part.define_in_work", json!({ "node": body }));
    assert_eq!(*s.active().unwrap().document(), whole);
    run(&mut s, "part.define_in_work", json!({ "node": block }));
    run(&mut s, "part.define_in_work", json!({ "node": sphere }));
    assert_eq!(*s.active().unwrap().document(), whole);
    let root = s.active().unwrap().document().root();
    assert!(
        fail(&mut s, "part.define_in_work", json!({ "node": root }))
            .contains("is not a feature of a body")
    );
}

#[test]
fn a_failing_feature_stops_what_builds_on_it() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    let torus = insert(
        &mut s,
        "prim.torus",
        json!({"placement": at(40.0, 0.0, 0.0)}),
    )
    .node
    .unwrap();
    insert(
        &mut s,
        "prim.sphere",
        json!({"placement": at(80.0, 0.0, 0.0)}),
    );
    let good = volume(&mut s, "PartBody");
    let report = run(
        &mut s,
        "feature.set_param",
        json!({"node": torus, "name": "minor_radius", "value": 15}),
    );
    let failed: Vec<_> = report.errors.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(failed, ["PartBody", "Torus.1", "Sphere.1"]);
    for e in &report.errors {
        assert!(e.message.contains("Torus.1"), "{}: {}", e.name, e.message);
    }
    let tree = s.tree().unwrap();
    for name in ["PartBody", "Torus.1", "Sphere.1"] {
        assert_eq!(find(&tree, name).unwrap().state, TreeState::Error);
    }
    assert_eq!(find(&tree, "Block.1").unwrap().state, TreeState::Ok);
    // What was built before the failure stays on screen.
    let block = node(&s, "Block.1");
    assert_eq!(drawn(&mut s), [block]);
    let report = run(
        &mut s,
        "feature.set_param",
        json!({"node": torus, "name": "minor_radius", "value": 2}),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    close(volume(&mut s, "PartBody"), good);
    assert_eq!(drawn(&mut s).len(), 3);
}

#[test]
fn only_what_follows_an_edit_is_evaluated() {
    let mut s = session();
    let [block, cylinder, sphere] = stack(&mut s);
    let edit = |s: &mut Session, node: NodeId, name: &str, value: f64| {
        let before = s.features().evaluation_count();
        run(
            s,
            "feature.set_param",
            json!({"node": node, "name": name, "value": value}),
        );
        s.features().evaluation_count() - before
    };
    assert_eq!(edit(&mut s, sphere, "radius", 6.0), 1);
    assert_eq!(edit(&mut s, cylinder, "radius", 6.0), 2);
    assert_eq!(edit(&mut s, block, "dx", 6.0), 3);
    // Moving the in-work object computes nothing: the body passes on that
    // feature's solid.
    let before = s.features().evaluation_count();
    run(&mut s, "part.define_in_work", json!({ "node": block }));
    assert_eq!(s.features().evaluation_count() - before, 0);
    // Reordering the last two leaves the first alone.
    run(&mut s, "edit.undo", json!({}));
    let before = s.features().evaluation_count();
    run(
        &mut s,
        "feature.reorder",
        json!({"node": sphere, "index": 1}),
    );
    assert_eq!(s.features().evaluation_count() - before, 2);
}

/// The triangles of a mesh as sorted bit patterns.
fn triangles(mesh: &Mesh, range: std::ops::Range<usize>) -> Vec<[[u32; 3]; 3]> {
    mesh.indices[range]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [0, 1, 2].map(|k| mesh.positions[t[k] as usize].map(f32::to_bits)))
        .collect()
}

#[test]
fn each_scene_item_shows_the_faces_of_its_feature() {
    let mut s = session();
    let features = stack(&mut s);
    let scene = s.scene().unwrap();
    assert_eq!(drawn(&mut s), features);
    let open = s.active().unwrap();
    let body_id = node(&s, "PartBody");
    let body = open.document().output_as::<FeatureOutput>(body_id).unwrap();
    let body = &body.solids()[0];
    let whole = mf_tess::tessellate_lods(body, open.shapes().lods()).unwrap();
    for item in &scene.instances {
        let lods = &scene.shapes[&item.shape].lods;
        assert_eq!(lods.len(), whole.len());
        for (part, mesh) in lods.iter().zip(&whole) {
            let mut expected = Vec::new();
            let mut faces = BTreeSet::new();
            for (face, range) in &mesh.face_ranges {
                if body.face(*face).unwrap().name.unwrap().origin.feature == item.node.0 {
                    faces.insert(*face);
                    expected.extend(triangles(mesh, range.start as usize..range.end as usize));
                }
            }
            assert!(!faces.is_empty());
            assert_eq!(part.face_ranges.len(), faces.len());
            assert_eq!(triangles(part, 0..part.indices.len()), expected);
        }
    }
    // Picking gives the feature; selecting it highlights its item only.
    for item in &scene.instances {
        assert_eq!(s.node_for_pick(item.pick_id), Some(item.node));
    }
    run(&mut s, "select.set", json!({ "nodes": [features[1]] }));
    let selected: Vec<_> = s
        .scene()
        .unwrap()
        .instances
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.node)
        .collect();
    assert_eq!(selected, [features[1]]);
    // Hiding a feature removes its item and nothing else.
    run(
        &mut s,
        "node.set_visible",
        json!({"node": features[1], "visible": false}),
    );
    let now = s.scene().unwrap();
    assert_eq!(drawn(&mut s), [features[0], features[2]]);
    assert_eq!(now.instances[0].shape, scene.instances[0].shape);
    assert_eq!(now.instances[1].shape, scene.instances[2].shape);
    close(volume(&mut s, "PartBody"), BLOCK + CYLINDER + SPHERE);
}

#[test]
fn a_body_in_a_body_adds_to_it() {
    let mut s = session();
    stack(&mut s);
    let body = node(&s, "PartBody");
    let inner = run(
        &mut s,
        "feature.insert",
        json!({"kind": "part.body", "parent": body}),
    );
    assert!(inner.errors.is_empty(), "{:?}", inner.errors);
    let inner = inner.node.unwrap();
    let r = run(
        &mut s,
        "feature.insert",
        json!({"kind": "prim.block", "parent": inner, "params": {"placement": at(0.0, 40.0, 0.0)}}),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    close(volume(&mut s, "PartBody"), 2.0 * BLOCK + CYLINDER + SPHERE);
    assert_eq!(drawn(&mut s).len(), 4);
}

/// A part whose body names a node outside it, or none at all, as in work.
#[test]
fn a_damaged_in_work_reference_is_an_error_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    stack(&mut s);
    let body = node(&s, "PartBody");
    let mut bad = s.active().unwrap().document().clone();
    let plane = node(&s, "xy plane");
    bad.transact("x", |tx| tx.set_param(body, "in_work", Value::Ref(plane)))
        .unwrap();
    let wrong_type = {
        let mut d = bad.clone();
        d.transact("x", |tx| {
            tx.set_param(body, "in_work", Value::Text("nonsense".into()))
        })
        .unwrap();
        d
    };
    // A reference to a node that is not in the file at all.
    let missing = {
        let mut d = bad.clone();
        let root = d.root();
        let extra = d
            .transact("x", |tx| tx.add(root, NodeSpec::new("asm.group", "gone")))
            .unwrap();
        d.transact("x", |tx| {
            tx.set_param(body, "in_work", Value::Ref(extra))?;
            tx.remove(extra)
        })
        .unwrap();
        assert!(d.node(extra).is_none());
        d
    };
    for (i, doc) in [bad, wrong_type, missing].iter().enumerate() {
        let path = dir.path().join(format!("{i}.mfd"));
        mf_doc::save_document(&path, doc, &[]).unwrap();
        let mut s = session();
        s.open(&path).unwrap();
        run(&mut s, "doc.design_mode", json!({}));
        let tree = s.tree().unwrap();
        let entry = find(&tree, "PartBody").unwrap();
        assert_eq!(entry.state, TreeState::Error, "case {i}");
        assert!(
            entry.message.as_ref().unwrap().contains("in-work object"),
            "{:?}",
            entry.message
        );
        // Putting the body in work repairs it.
        run(&mut s, "part.define_in_work", json!({ "node": body }));
        close(volume(&mut s, "PartBody"), BLOCK + CYLINDER + SPHERE);
    }
}
