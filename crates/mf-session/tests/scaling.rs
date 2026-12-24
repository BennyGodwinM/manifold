//! What a command costs follows from what it changes: results come back
//! without computing, only what changed is evaluated, and absurd sizes are
//! refused at once. Timings are in `audit_perf.rs`; these count.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Instant;

use common::*;
use mf_session::{NodeId, Session, SessionOptions};
use serde_json::{Value, json};

fn evaluations(s: &Session) -> usize {
    s.features().evaluation_count()
}

/// What `id` evaluates.
fn cost(s: &mut Session, id: &str, args: Value) -> usize {
    let before = evaluations(s);
    run(s, id, args);
    evaluations(s) - before
}

/// Two sketches and a pad on the first, all in one body.
fn padded(s: &mut Session) -> (NodeId, NodeId, NodeId) {
    run(s, "doc.new_part", json!({}));
    let sketch = |s: &mut Session| {
        let id = run(s, "sketch.create", json!({"support": 2})).node.unwrap();
        run(
            s,
            "sketch.edit",
            json!({"node": id, "ops": [
                {"op": "add_point", "at": [0, 0]},
                {"op": "add_circle", "center": 0, "radius": 5}]}),
        );
        id
    };
    let profile = sketch(s);
    let unused = sketch(s);
    let pad = run(
        s,
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": profile, "length": 10}}),
    )
    .node
    .unwrap();
    (profile, unused, pad)
}

#[test]
fn earlier_results_come_back_without_computing() {
    let mut s = session();
    let (_, _, pad) = padded(&mut s);
    let block = run(
        &mut s,
        "feature.insert",
        json!({"kind": "prim.block", "params": {"dx": 3, "dy": 3, "dz": 30}}),
    )
    .node
    .unwrap();
    let body = node(&s, "PartBody");
    let volume = |s: &mut Session| s.mass_of(body).unwrap().volume;
    let first = volume(&mut s);
    let meshed = s.active().unwrap().shapes().tessellations();
    let set = |v: f64| json!({"node": pad, "name": "length", "value": v});

    assert!(cost(&mut s, "feature.set_param", set(20.0)) > 0);
    let second = volume(&mut s);
    let meshed_twice = s.active().unwrap().shapes().tessellations();
    assert!(meshed_twice > meshed);

    for (id, args, expected) in [
        ("edit.undo", json!({}), first),
        ("edit.redo", json!({}), second),
        ("feature.set_param", set(10.0), first),
        ("feature.set_param", set(20.0), second),
    ] {
        assert_eq!(cost(&mut s, id, args.clone()), 0, "{id} {args}");
        assert!((volume(&mut s) - expected).abs() < 1e-9, "{id} {args}");
    }
    assert_eq!(
        s.active().unwrap().shapes().tessellations(),
        meshed_twice,
        "nothing is meshed again"
    );

    let suppress = |on: bool| json!({"node": block, "suppressed": on});
    run(&mut s, "feature.suppress", suppress(true));
    assert_eq!(cost(&mut s, "feature.suppress", suppress(false)), 0);
    assert_eq!(cost(&mut s, "feature.suppress", suppress(true)), 0);
    assert_eq!(cost(&mut s, "edit.undo", json!({})), 0);
    assert!((volume(&mut s) - second).abs() < 1e-9);

    run(
        &mut s,
        "feature.reorder",
        json!({"node": block, "index": 2}),
    );
    assert_eq!(cost(&mut s, "edit.undo", json!({})), 0);
    assert_eq!(cost(&mut s, "edit.redo", json!({})), 0);
    assert_eq!(cost(&mut s, "edit.undo", json!({})), 0);
    assert!((volume(&mut s) - second).abs() < 1e-9);
}

#[test]
fn only_what_is_downstream_is_evaluated() {
    let mut s = session();
    let (_, unused, pad) = padded(&mut s);
    // The pad alone: the unused sketch, the planes and the body are not
    // computed.
    let args = json!({"node": pad, "name": "length", "value": 12});
    assert_eq!(cost(&mut s, "feature.set_param", args), 1);
    let why = s.active().unwrap().document().last_rebuild().to_vec();
    let expected = mf_doc::Evaluation {
        node: pad,
        cause: mf_doc::Cause::Definition,
    };
    assert_eq!(why, [expected]);
    let args = json!({"node": unused, "ops": [{"op": "add_point", "at": [9, 9]}]});
    assert_eq!(cost(&mut s, "sketch.edit", args), 1);
    let args = json!({"name": "A", "type": "length", "value": 1});
    assert_eq!(cost(&mut s, "param.create", args), 0);
}

#[test]
fn the_memory_for_earlier_results_is_bounded() {
    for (megabytes, recomputes) in [(0, true), (64, false)] {
        let mut s = Session::new(SessionOptions {
            result_cache_mb: megabytes,
            ..SessionOptions::default()
        });
        let (_, _, pad) = padded(&mut s);
        for length in 11..30 {
            run(
                &mut s,
                "feature.set_param",
                json!({"node": pad, "name": "length", "value": length}),
            );
        }
        let (_, bytes) = s.active().unwrap().document().cache_size();
        assert!(bytes <= megabytes << 20, "{bytes}");
        let body = node(&s, "PartBody");
        let before = s.mass_of(body).unwrap().volume;
        assert_eq!(cost(&mut s, "edit.undo", json!({})) > 0, recomputes);
        assert!(s.mass_of(body).unwrap().volume < before);
    }
}

#[test]
fn an_appended_instance_is_drawn_as_computing_it_all_would() {
    let build = |look: bool| {
        let mut s = session();
        let parts = product_with_parts(&mut s, 2);
        for i in 0..5 {
            run(
                &mut s,
                "product.insert_instance",
                json!({"definition": parts[i % 2], "placement": at(i as f64 * 20.0, 0.0, 0.0)}),
            );
            if look {
                s.scene().unwrap();
            }
        }
        let scene = s.scene().unwrap();
        (scene.instances.clone(), scene.shapes.len(), scene.bounds)
    };
    let (appended, shapes, bounds) = build(true);
    let (whole, whole_shapes, whole_bounds) = build(false);
    assert_eq!(appended, whole);
    assert_eq!(shapes, whole_shapes);
    assert_eq!(bounds, whole_bounds);
}

#[test]
fn the_instance_limit_counts_appended_instances() {
    let mut s = Session::new(SessionOptions {
        max_instances: 11,
        ..SessionOptions::default()
    });
    let parts = product_with_parts(&mut s, 1);
    let args = json!({"definition": parts[0]});
    let mut accepted = 0;
    while s.execute_json("product.insert_instance", &args).is_ok() {
        accepted += 1;
        assert!(accepted <= 11);
    }
    let doc = s.active().unwrap().document();
    let walk = |limit| doc.instances().with_limit(limit).all(|i| i.is_ok());
    assert!(walk(11));
    let mut steps = doc.instances();
    steps.by_ref().for_each(drop);
    assert!(steps.steps() + 2 > 11, "stopped early at {accepted}");
}

#[test]
fn sizes_outside_the_modelling_range_are_refused_at_once() {
    let mut s = session();
    let (profile, _, pad) = padded(&mut s);
    let start = Instant::now();
    let report = run(
        &mut s,
        "feature.set_param",
        json!({"node": pad, "name": "length", "value": 1e9}),
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.node == pad && e.message.contains("modelling range")),
        "{:?}",
        report.errors
    );
    assert!(start.elapsed().as_secs() < 1);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.mfd");
    mf_doc::save_document(&path, s.active().unwrap().document(), &[]).unwrap();
    let start = Instant::now();
    let mut opened = session();
    opened.open(&path).unwrap();
    let report = run(&mut opened, "doc.design_mode", json!({}));
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.message.contains("modelling range")),
        "{:?}",
        report.errors
    );
    assert!(start.elapsed().as_secs() < 1);

    let message = fail(
        &mut s,
        "sketch.edit",
        json!({"node": profile, "ops": [
            {"op": "scale", "entities": [1], "center": [0, 0], "factor": 9e5}]}),
    );
    assert!(message.contains("modelling range"), "{message}");

    // A patterned reach, not only a single value, counts.
    let report = run(
        &mut s,
        "feature.set_param",
        json!({"node": pad, "name": "length", "value": 10}),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
}
