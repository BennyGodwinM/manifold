//! Patterns ask the boolean operations to join what their copies only divide.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_doc::{NodeSpec, Value};
use mf_feat::{FeatureOutput, FeatureRegistry, kinds, new_part_template, pattern};
use mf_math::Tol;
use mf_ops::mass_properties;
use serde_json::json;

#[test]
fn touching_blocks_of_a_pattern_are_one_box() {
    let registry = FeatureRegistry::new();
    let spec = |kind: &str, name: &str, set: &[(&str, Value)]| {
        let mut spec = NodeSpec::new(kind, name);
        for p in &registry.schema(kind).unwrap().params {
            let given = set.iter().find(|(n, _)| *n == p.name);
            let value = given.map_or_else(|| p.default.clone(), |g| g.1.clone());
            spec = spec.with_param(p.name.clone(), value);
        }
        spec
    };
    let length = |kind: &str, name: &str, v: f64| {
        let schema = registry.schema(kind).unwrap();
        let p = schema.params.iter().find(|p| p.name == name).unwrap();
        p.parse_json(&json!(v)).unwrap()
    };
    let block = spec(
        kinds::BLOCK,
        "Block.1",
        &["dx", "dy", "dz"].map(|n| (n, length(kinds::BLOCK, n, 10.0))),
    );
    let three = spec(
        pattern::RECT_PATTERN,
        "Pattern.1",
        &[
            ("direction_1", Value::Vector([1.0, 0.0, 0.0])),
            ("instances_1", Value::Int(3)),
            (
                "spacing_1",
                length(pattern::RECT_PATTERN, "spacing_1", 10.0),
            ),
        ],
    );
    let mut doc = new_part_template("t").unwrap();
    registry.prepare(&mut doc).unwrap();
    let root = doc.nodes().find(|n| n.kind == kinds::PART_BODY).unwrap().id;
    doc.transact("block", |tx| tx.add(root, block)).unwrap();
    let id = doc.transact("pattern", |tx| tx.add(root, three)).unwrap();
    doc.rebuild(&registry.evaluators());
    let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(id) else {
        panic!("no solid: {:?}", doc.node(id).unwrap().state);
    };
    assert!(body.check(&Tol::default()).is_empty());
    assert_eq!(body.face_ids().len(), 6);
    assert_eq!(body.edge_ids().len(), 12);
    let volume = mass_properties(body, 1e-11).unwrap().volume;
    assert!((volume - 3000.0).abs() <= 3e-6, "{volume}");
}
