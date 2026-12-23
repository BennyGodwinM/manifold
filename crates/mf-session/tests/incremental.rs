//! Only what changed is evaluated, meshed and reported.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use serde_json::json;

#[test]
fn one_parameter_change_touches_one_feature_and_its_body() {
    let mut s = session();
    all_primitives(&mut s);
    let first = s.scene().unwrap();
    let evaluations = s.features().evaluation_count();
    let meshed = s.active().unwrap().shapes().tessellations();
    let block = node(&s, "Block.1");
    run(
        &mut s,
        "feature.set_param",
        json!({"node": block, "name": "dx", "value": 12}),
    );
    assert_eq!(s.features().evaluation_count() - evaluations, 2);
    assert_eq!(s.active().unwrap().shapes().tessellations() - meshed, 1);
    let delta = s.scene_delta(first.revision).unwrap();
    assert!(!delta.full);
    assert_eq!(delta.changed.len(), 1);
    assert_eq!(delta.changed[0].node, block);
    assert_eq!(delta.added_shapes.len(), 1);
    assert_eq!(delta.removed_shapes.len(), 1);
    assert!(delta.added.is_empty() && delta.removed.is_empty());
    assert!(delta.added_shapes.contains_key(&delta.changed[0].shape));
    assert!(s.scene_delta(delta.revision).unwrap().is_empty());
}

#[test]
fn identical_primitives_share_a_shape() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.sphere", json!({}));
    insert(&mut s, "prim.sphere", json!({}));
    insert(&mut s, "prim.sphere", json!({"radius": 9}));
    let scene = s.scene().unwrap();
    assert_eq!(scene.instances.len(), 3);
    assert_eq!(scene.shapes.len(), 2);
    assert_eq!(scene.instances[0].shape, scene.instances[1].shape);
    assert_ne!(scene.instances[0].pick_id, scene.instances[1].pick_id);
    assert_eq!(s.active().unwrap().shapes().tessellations(), 2);
}

#[test]
fn renaming_evaluates_nothing() {
    let mut s = session();
    all_primitives(&mut s);
    let first = s.scene().unwrap();
    let before = s.features().evaluation_count();
    let n = node(&s, "Cone.1");
    run(&mut s, "feature.rename", json!({"node": n, "name": "c"}));
    assert_eq!(s.features().evaluation_count(), before);
    assert!(s.scene_delta(first.revision).unwrap().is_empty());
}

#[test]
fn deltas_accumulate_across_commands() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    let start = s.scene().unwrap();
    let added = insert(&mut s, "prim.sphere", json!({})).node.unwrap();
    s.scene().unwrap();
    run(
        &mut s,
        "node.set_visible",
        json!({"node": added, "visible": false}),
    );
    let delta = s.scene_delta(start.revision).unwrap();
    assert_eq!((delta.added.len(), delta.changed.len()), (1, 0));
    assert!(!delta.added[0].visible);
    run(&mut s, "feature.delete", json!({"node": added}));
    let delta = s.scene_delta(start.revision).unwrap();
    assert!(
        delta.is_empty(),
        "added then removed is no change: {delta:?}"
    );
    let n = node(&s, "Block.1");
    run(&mut s, "feature.delete", json!({"node": n}));
    let delta = s.scene_delta(start.revision).unwrap();
    assert_eq!(delta.removed, [start.instances[0].pick_id]);
    assert_eq!(delta.removed_shapes.len(), 1);
}

#[test]
fn old_or_unknown_revisions_give_a_full_delta() {
    let mut s = mf_session::Session::new(mf_session::SessionOptions {
        delta_history: 2,
        ..Default::default()
    });
    run(&mut s, "doc.new_part", json!({}));
    let block = insert(&mut s, "prim.block", json!({})).node.unwrap();
    let start = s.scene().unwrap().revision;
    for i in 0..4 {
        run(
            &mut s,
            "feature.set_param",
            json!({"node": block, "name": "dx", "value": 20 + i}),
        );
        s.scene().unwrap();
    }
    for since in [0, start, 999] {
        let delta = s.scene_delta(since).unwrap();
        assert!(delta.full, "{since}");
        assert_eq!(delta.added.len(), 1);
        assert_eq!(delta.added_shapes.len(), 1);
    }
}

#[test]
fn patched_instance_edits_match_a_full_recompute() {
    let mut s = session();
    let parts = product_with_parts(&mut s, 2);
    let mut ids = Vec::new();
    for i in 0..5 {
        let r = run(
            &mut s,
            "product.insert_instance",
            json!({"definition": parts[i % 2], "placement": at(i as f64 * 10.0, 0.0, 0.0)}),
        );
        ids.push(r.node.unwrap());
    }
    let start = s.scene().unwrap();
    let evaluations = s.features().evaluation_count();
    run(
        &mut s,
        "feature.set_param",
        json!({"node": ids[3], "name": "placement", "value": at(0.0, 50.0, 0.0)}),
    );
    let delta = s.scene_delta(start.revision).unwrap();
    assert_eq!(delta.changed.len(), 1);
    assert_eq!(delta.changed[0].node, ids[3]);
    assert_eq!(delta.changed[0].transform[13], 50.0);
    assert!(delta.added_shapes.is_empty() && delta.added.is_empty());
    assert_eq!(s.features().evaluation_count(), evaluations);
    run(
        &mut s,
        "node.set_visible",
        json!({"node": ids[1], "visible": false}),
    );
    let patched = s.scene().unwrap();
    run(&mut s, "product.refresh", json!({}));
    assert_eq!(picture(&s.scene().unwrap()), picture(&patched));
}
