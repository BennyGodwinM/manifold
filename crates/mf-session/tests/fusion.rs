//! Features created by commands fuse with the solid before them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::sync::Arc;

use common::*;
use mf_doc::Value;
use mf_feat::{ASSEMBLE, FeatureOutput};
use mf_session::{NodeId, Report, Session, SessionOptions};
use mf_topo::Body;
use serde_json::{Value as Json, json};

#[track_caller]
fn good(r: Report) -> NodeId {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r.node.unwrap()
}

fn part() -> Session {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    s
}

fn solid(s: &Session, id: NodeId) -> Arc<Body> {
    let doc = s.active().unwrap().document();
    doc.output_as::<FeatureOutput>(id).unwrap().solids()[0].clone()
}

/// Faces of a body by the feature that made them.
fn faces_by_feature(body: &Body) -> BTreeMap<u64, usize> {
    let mut out = BTreeMap::new();
    for f in body.face_ids() {
        let name = body.face(f).unwrap().name.unwrap();
        *out.entry(name.origin.feature).or_insert(0) += 1;
    }
    out
}

#[track_caller]
fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b, "{a} != {b}");
}

/// A 10 mm block and a cylinder of radius 3 and height 20 whose axis lies in
/// the block's face x = 10, so that half of its lower 10 mm is inside.
fn block_and_cylinder(s: &mut Session) -> (NodeId, NodeId) {
    let block = good(insert(s, "prim.block", json!({})));
    let cylinder = good(insert(
        s,
        "prim.cylinder",
        json!({ "radius": 3, "height": 20, "placement": at(10.0, 5.0, 0.0) }),
    ));
    (block, cylinder)
}

#[test]
fn commands_store_the_flag_off() {
    let mut s = part();
    let block = good(insert(&mut s, "prim.block", json!({})));
    let doc = s.active().unwrap().document();
    for id in [block, node(&s, "PartBody")] {
        let params = &doc.node(id).unwrap().params;
        assert_eq!(params.value(ASSEMBLE), Some(&Value::Bool(false)));
    }
    // It is not a parameter a command can reach.
    fail(
        &mut s,
        "feature.set_param",
        json!({ "node": block.0, "name": ASSEMBLE, "value": true }),
    );
}

#[test]
fn overlapping_block_and_cylinder_fuse() {
    let mut s = part();
    let (_, cylinder) = block_and_cylinder(&mut s);
    let body = node(&s, "PartBody");
    assert_eq!(solid(&s, body).shell_ids().len(), 1);
    // Block + cylinder - the half of the cylinder's lower half inside.
    let m = s.mass_of(body).unwrap();
    close(m.volume, 1_000.0 + 180.0 * PI - 45.0 * PI);
    close(s.mass_of(cylinder).unwrap().volume, m.volume);
}

#[test]
fn a_boss_on_a_plate_is_one_lump() {
    let mut s = part();
    let sketch = good(run(&mut s, "sketch.create", json!({ "support": 2 })));
    let corners = [[0, 0], [80, 0], [80, 50], [0, 50]];
    let mut ops: Vec<Json> = corners
        .iter()
        .map(|p| json!({ "op": "add_point", "at": p }))
        .collect();
    ops.extend((0..4).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % 4 })));
    run(
        &mut s,
        "sketch.edit",
        json!({ "node": sketch.0, "ops": ops }),
    );
    let plate = good(insert(
        &mut s,
        "part.pad",
        json!({ "profile": sketch.0, "length": 20 }),
    ));
    let support = json!({ "node": plate.0, "face": { "role": "end_cap" } });
    let top = good(run(&mut s, "sketch.create", json!({ "support": support })));
    let ops = json!([
        { "op": "add_point", "at": [40, 25] },
        { "op": "add_circle", "center": 0, "radius": 10 },
    ]);
    run(&mut s, "sketch.edit", json!({ "node": top.0, "ops": ops }));
    let boss = good(insert(
        &mut s,
        "part.pad",
        json!({ "profile": top.0, "length": 15 }),
    ));
    let body = node(&s, "PartBody");
    let fused = solid(&s, body);
    assert_eq!(fused.shell_ids().len(), 1);
    assert!(fused.check(&Default::default()).is_empty());
    let m = s.mass_of(body).unwrap();
    close(m.volume, 80_000.0 + 1_500.0 * PI);
    // The disc under the boss is gone: its area is not counted from either
    // side, and the boss's cap makes up for the hole in the plate's top.
    close(m.area, 13_200.0 + 2.0 * PI * 10.0 * 15.0);
    let faces = faces_by_feature(&fused);
    assert_eq!(faces.keys().copied().collect::<Vec<_>>(), [plate.0, boss.0]);
    assert_eq!(faces[&plate.0], 6);
}

#[test]
fn picking_a_fused_solid_gives_the_generating_feature() {
    let mut s = part();
    let (block, cylinder) = block_and_cylinder(&mut s);
    let body = node(&s, "PartBody");
    let faces = faces_by_feature(&solid(&s, body));
    assert_eq!(faces.len(), 2);
    let scene = s.scene().unwrap();
    let shown: BTreeSet<NodeId> = scene.instances.iter().map(|i| i.node).collect();
    assert_eq!(shown, [block, cylinder].into());
    for i in &scene.instances {
        assert_eq!(s.node_for_pick(i.pick_id), Some(i.node));
        // Each share holds exactly the faces its feature made.
        let mesh = &scene.shapes[&i.shape].lods[0];
        assert_eq!(mesh.face_ranges.len(), faces[&i.node.0], "{}", i.node);
    }
    run(&mut s, "select.set", json!({ "nodes": [cylinder.0] }));
    let selected: Vec<NodeId> = s
        .scene()
        .unwrap()
        .instances
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.node)
        .collect();
    assert_eq!(selected, [cylinder]);
}

#[test]
fn boolean_options_come_from_the_session() {
    let mut options = SessionOptions::default();
    // The limit counts the faces an operation works on: all of the tool and
    // the faces of the solid it reaches. A block alone has six.
    options.boolean.max_faces = 5;
    let mut s = Session::new(options);
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    good(insert(&mut s, "prim.block", json!({})));
    let r = insert(&mut s, "prim.block", apart(1));
    let failed = r.errors.iter().find(|e| Some(e.node) == r.node);
    assert!(failed.is_some(), "{:?}", r.errors);
    // The body keeps the last good solid.
    let body = node(&s, "PartBody");
    close(s.mass_of(body).unwrap().volume, 1_000.0);
}
