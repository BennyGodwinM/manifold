//! Only what changed is evaluated, meshed and reported.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use serde_json::json;

#[test]
fn one_parameter_change_touches_the_features_from_there_on() {
    let mut s = session();
    all_primitives(&mut s);
    let first = s.scene().unwrap();
    let evaluations = s.features().evaluation_count();
    let meshed = s.active().unwrap().shapes().tessellations();
    let last = node(&s, "Prism.1");
    run(
        &mut s,
        "feature.set_param",
        json!({"node": last, "name": "height", "value": 12}),
    );
    // The last feature only: the body passes its solid on, and the features
    // before it are kept.
    assert_eq!(s.features().evaluation_count() - evaluations, 1);
    assert_eq!(s.active().unwrap().shapes().tessellations() - meshed, 1);
    let delta = s.scene_delta(first.revision).unwrap();
    assert!(!delta.full);
    assert_eq!(delta.changed.len(), 1);
    assert_eq!(delta.changed[0].node, last);
    assert_eq!(delta.added_shapes.len(), 1);
    assert_eq!(delta.removed_shapes.len(), 1);
    assert!(delta.added.is_empty() && delta.removed.is_empty());
    assert!(delta.added_shapes.contains_key(&delta.changed[0].shape));
    assert!(s.scene_delta(delta.revision).unwrap().is_empty());

    // Editing the first feature rebuilds everything built on it, yet only
    // its own faces look different.
    let evaluations = s.features().evaluation_count();
    let block = node(&s, "Block.1");
    run(
        &mut s,
        "feature.set_param",
        json!({"node": block, "name": "dx", "value": 12}),
    );
    assert_eq!(s.features().evaluation_count() - evaluations, 6);
    let next = s.scene_delta(delta.revision).unwrap();
    assert_eq!(next.changed.len(), 1);
    assert_eq!(next.changed[0].node, block);
}

#[test]
fn identical_primitives_share_a_shape() {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    // Features of one body at the same place would fuse into one solid, so the
    // identical spheres are in bodies of their own.
    insert(&mut s, "prim.sphere", json!({}));
    let root = s.active().unwrap().document().root();
    for radius in [5, 9] {
        let body = run(
            &mut s,
            "feature.insert",
            json!({"kind": "part.body", "parent": root}),
        )
        .node
        .unwrap();
        run(
            &mut s,
            "feature.insert",
            json!({"kind": "prim.sphere", "parent": body, "params": {"radius": radius}}),
        );
    }
    let scene = s.scene().unwrap();
    assert_eq!(scene.instances.len(), 3);
    assert_eq!(scene.shapes.len(), 2);
    assert_eq!(scene.instances[0].shape, scene.instances[1].shape);
    assert_ne!(scene.instances[0].pick_id, scene.instances[1].pick_id);
    // The body is meshed once after each of the three inserts.
    assert_eq!(s.active().unwrap().shapes().tessellations(), 3);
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
    let added = insert(&mut s, "prim.sphere", apart(1)).node.unwrap();
    s.scene().unwrap();
    let delta = s.scene_delta(start.revision).unwrap();
    assert_eq!((delta.added.len(), delta.changed.len()), (1, 0));
    run(
        &mut s,
        "node.set_visible",
        json!({"node": added, "visible": false}),
    );
    // A hidden feature of a body has no item at all.
    assert!(s.scene_delta(start.revision).unwrap().is_empty());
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
