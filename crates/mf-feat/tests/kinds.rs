//! Schemas, evaluators and templates.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use mf_doc::{DocKind, Document, NodeId, NodeSpec, NodeState, Tolerance, Value};
use mf_feat::{
    CombineMode, FeatError, FeatureOutput, FeatureRegistry, Produces, ShapeKey, ValueType, combine,
    kinds, new_part_template, new_product_template, node_fingerprint, profile_points,
};
use mf_math::Tol;
use mf_ops::mass_properties;
use serde_json::json;

/// A document holding one node of `kind` with schema defaults and overrides.
fn build(kind: &str, set: &[(&str, serde_json::Value)]) -> (FeatureRegistry, Document, NodeId) {
    let registry = FeatureRegistry::new();
    let schema = registry.schema(kind).unwrap();
    let mut spec = NodeSpec::new(kind, "F.1");
    for p in &schema.params {
        let value = set
            .iter()
            .find(|(n, _)| *n == p.name)
            .map_or_else(|| p.default.clone(), |(_, j)| p.parse_json(j).unwrap());
        spec = spec.with_param(p.name.clone(), value);
    }
    let mut doc = Document::new(DocKind::Part, "t");
    let root = doc.root();
    let id = doc.transact("add", |tx| tx.add(root, spec)).unwrap();
    doc.rebuild(&registry.evaluators());
    (registry, doc, id)
}

fn volume(kind: &str, set: &[(&str, serde_json::Value)]) -> f64 {
    let (_, doc, id) = build(kind, set);
    let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(id) else {
        panic!("no solid: {:?}", doc.node(id).unwrap().state);
    };
    assert!(body.check(&Tol::default()).is_empty());
    mass_properties(body, 1e-10).unwrap().volume
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-7 * b.abs(), "{a} != {b}");
}

fn failure(kind: &str, set: &[(&str, serde_json::Value)]) -> String {
    let (_, doc, id) = build(kind, set);
    match &doc.node(id).unwrap().state {
        NodeState::Error(e) => e.clone(),
        s => panic!("expected an error, got {s:?}"),
    }
}

#[test]
fn block_volume() {
    close(
        volume(
            kinds::BLOCK,
            &[("dx", json!(2)), ("dy", json!(3)), ("dz", json!(4))],
        ),
        24.0,
    );
}

#[test]
fn cylinder_volume() {
    close(
        volume(
            kinds::CYLINDER,
            &[("radius", json!(3)), ("height", json!(7))],
        ),
        PI * 63.0,
    );
}

#[test]
fn cone_volume() {
    close(
        volume(kinds::CONE, &[]),
        PI * 10.0 / 3.0 * (25.0 + 10.0 + 4.0),
    );
}

#[test]
fn sphere_volume() {
    close(volume(kinds::SPHERE, &[]), 4.0 / 3.0 * PI * 125.0);
}

#[test]
fn torus_volume() {
    close(volume(kinds::TORUS, &[]), 2.0 * PI * PI * 10.0 * 4.0);
}

#[test]
fn prism_volume() {
    let square = json!([[0, 0], [2, 0], [2, 2], [0, 2]]);
    close(
        volume(kinds::PRISM, &[("profile", square), ("height", json!(5))]),
        20.0,
    );
}

#[test]
fn placement_moves_a_solid() {
    let mut m = mf_doc::IDENTITY;
    m[12] = 100.0;
    let (_, doc, id) = build(kinds::BLOCK, &[("placement", json!(m))]);
    let out = doc.output_as::<FeatureOutput>(id).unwrap();
    let props = mass_properties(&out.solids()[0], 1e-10).unwrap();
    close(props.centroid.x, 105.0);
}

#[test]
fn placement_must_be_rigid() {
    let mut m = mf_doc::IDENTITY;
    m[0] = 2.0;
    let message = failure(kinds::BLOCK, &[("placement", json!(m))]);
    assert!(
        message.starts_with("F.1:") && message.contains("rigid"),
        "{message}"
    );
}

#[test]
fn torus_minor_not_below_major_names_the_node() {
    let message = failure(kinds::TORUS, &[("minor_radius", json!(20))]);
    assert!(
        message.starts_with("F.1:") && message.contains("minor"),
        "{message}"
    );
}

#[test]
fn zero_size_fails() {
    assert!(failure(kinds::SPHERE, &[("radius", json!(0))]).contains("radius"));
}

#[test]
fn crossing_profile_fails() {
    let bow = json!([[0, 0], [2, 2], [2, 0], [0, 2]]);
    assert!(failure(kinds::PRISM, &[("profile", bow)]).contains("polygon"));
}

#[test]
fn parallel_plane_directions_fail() {
    let message = failure(kinds::PLANE, &[("x_direction", json!([0, 0, 1]))]);
    assert!(message.starts_with("F.1:"));
}

#[test]
fn frames_are_produced() {
    for kind in [kinds::PLANE, kinds::AXIS_SYSTEM] {
        let (_, doc, id) = build(kind, &[("origin", json!([1, 2, 3]))]);
        let Some(FeatureOutput::Frame(f)) = doc.output_as::<FeatureOutput>(id) else {
            panic!("no frame");
        };
        assert_eq!(f.origin.to_array(), [1.0, 2.0, 3.0]);
    }
}

#[test]
fn parsing_rejects_wrong_types_and_limits() {
    let r = FeatureRegistry::new();
    let block = r.schema(kinds::BLOCK).unwrap();
    for bad in [json!("5"), json!(null), json!(-1), json!(1e30), json!([1])] {
        assert!(
            block.param("dx").unwrap().parse_json(&bad).is_err(),
            "{bad}"
        );
    }
    let place = block.param("placement").unwrap();
    assert!(place.parse_json(&json!([1, 2, 3])).is_err());
    let profile = r.schema(kinds::PRISM).unwrap().param("profile").unwrap();
    for bad in [
        json!([[0, 0]]),
        json!([[0], [1], [2]]),
        json!("x"),
        json!(3),
    ] {
        assert!(profile.parse_json(&bad).is_err(), "{bad}");
    }
}

#[test]
fn json_round_trip_of_parameters() {
    let r = FeatureRegistry::new();
    for schema in r.schemas() {
        for p in &schema.params {
            let again = p.parse_json(&p.to_json(&p.default)).unwrap();
            assert_eq!(again, p.default, "{}.{}", schema.kind, p.name);
        }
    }
    assert!(profile_points(&Value::Text("[".into())).is_err());
}

#[test]
fn schemas_cover_the_stage_and_have_labels() {
    let r = FeatureRegistry::new();
    for kind in [
        kinds::PLANE,
        kinds::AXIS_SYSTEM,
        kinds::PART_BODY,
        kinds::BLOCK,
        kinds::CYLINDER,
        kinds::CONE,
        kinds::SPHERE,
        kinds::TORUS,
        kinds::PRISM,
    ] {
        let s = r.schema(kind).unwrap();
        assert_ne!(mf_diag::i18n::tr(&s.label_key), s.label_key);
        for p in &s.params {
            assert_ne!(mf_diag::i18n::tr(&p.label_key), p.label_key);
        }
    }
    assert_eq!(r.schema(kinds::TORUS).unwrap().produces, Produces::Solid);
    assert_eq!(
        r.schema(kinds::PRISM).unwrap().param("profile").unwrap().ty,
        ValueType::Profile
    );
}

#[test]
fn plug_ins_add_kinds_once() {
    let mut r = FeatureRegistry::new();
    let mut schema = r.schema(kinds::GROUP).unwrap().clone();
    schema.kind = "plugin.thing".into();
    r.register(schema.clone(), None, &[]).unwrap();
    assert!(matches!(
        r.register(schema, None, &[]),
        Err(FeatError::DuplicateKind(_))
    ));
}

/// A new part with a block and a sphere in its body, built.
fn two_features() -> (FeatureRegistry, Document, NodeId, [NodeId; 2]) {
    let registry = FeatureRegistry::new();
    let mut doc = new_part_template("p").unwrap();
    let body = doc.nodes().find(|n| n.kind == kinds::PART_BODY).unwrap().id;
    let ids = doc
        .transact("add", |tx| {
            let a = tx.add(body, block_spec("Block.1"))?;
            let b = tx.add(body, block_spec("Block.2"))?;
            // Twice as long, so it sticks out of the first block.
            tx.set_param(b, "dx", Value::Length(20.0))?;
            Ok([a, b])
        })
        .unwrap();
    doc.rebuild(&registry.evaluators());
    (registry, doc, body, ids)
}

/// A unit cube with every parameter.
fn block_spec(name: &str) -> NodeSpec {
    let registry = FeatureRegistry::new();
    // As a command makes it: it fuses.
    let mut spec =
        NodeSpec::new(kinds::BLOCK, name).with_param(mf_feat::ASSEMBLE, Value::Bool(false));
    for p in &registry.schema(kinds::BLOCK).unwrap().params {
        spec = spec.with_param(p.name.clone(), p.default.clone());
    }
    spec
}

fn solid(doc: &Document, id: NodeId) -> std::sync::Arc<mf_topo::Body> {
    doc.output_as::<FeatureOutput>(id).unwrap().solids()[0].clone()
}

fn features_in(body: &mf_topo::Body) -> std::collections::BTreeSet<u64> {
    body.face_ids()
        .map(|f| body.face(f).unwrap().name.unwrap().origin.feature)
        .collect()
}

#[test]
fn features_build_on_each_other_and_name_their_faces() {
    let (registry, doc, body, [a, b]) = two_features();
    // three planes and two features; the body passes on the last solid
    assert_eq!(registry.evaluation_count(), 5);
    assert_eq!(doc.inputs_of(b), [a]);
    assert_eq!(doc.inputs_of(body), [b]);
    assert_eq!(features_in(&solid(&doc, a)), [a.0].into());
    assert_eq!(features_in(&solid(&doc, b)), [a.0, b.0].into());
    let fused = solid(&doc, b);
    assert!(fused.check(&Tol::default()).is_empty());
    assert_eq!(fused.shell_ids().len(), 1);
    let volume = mf_ops::mass_properties(&fused, 1e-10).unwrap().volume;
    assert!((volume - 2_000.0).abs() < 1e-9, "{volume}");
    assert!(std::sync::Arc::ptr_eq(&solid(&doc, body), &solid(&doc, b)));
}

#[test]
fn removing_and_intersecting_use_booleans() {
    let (_, doc, _, [a, _]) = two_features();
    let tol = Tol::default();
    let options = mf_ops::BooleanOptions::default();
    let first = solid(&doc, a);
    let alone = combine(None, first.clone(), CombineMode::Add, &tol, &options).unwrap();
    assert!(std::sync::Arc::ptr_eq(&alone, &first));
    for mode in [CombineMode::Remove, CombineMode::Intersect] {
        let message = combine(None, first.clone(), mode, &tol, &options).unwrap_err();
        assert!(message.contains("there is no solid"), "{message}");
    }
    // The same cube again: nothing is left when it is removed, all of it when
    // intersected, and adding it changes nothing.
    let gone = combine(
        Some(&first),
        first.clone(),
        CombineMode::Remove,
        &tol,
        &options,
    );
    assert!(gone.unwrap_err().contains("whole solid"));
    for mode in [CombineMode::Add, CombineMode::Intersect] {
        let same = combine(Some(&first), first.clone(), mode, &tol, &options).unwrap();
        assert!(same.check(&tol).is_empty());
        assert_eq!(same.face_ids().len(), 6);
        let volume = mf_ops::mass_properties(&same, 1e-10).unwrap().volume;
        assert!((volume - 1_000.0).abs() < 1e-9, "{volume}");
    }
}

#[test]
fn templates() {
    let part = new_part_template("Bracket").unwrap();
    let names: Vec<_> = part.nodes().map(|n| n.name.as_str()).collect();
    assert_eq!(
        names,
        ["Bracket", "xy plane", "yz plane", "zx plane", "PartBody"]
    );
    assert!(part.undo_stack_names().is_empty());
    let product = new_product_template("Car").unwrap();
    assert_eq!(product.kind(), DocKind::Product);
    assert_eq!(product.len(), 2);
}

#[test]
fn fingerprints_follow_parameters_and_tolerance() {
    let (_, mut doc, id) = build(kinds::SPHERE, &[]);
    let t = Tolerance::default();
    let before = node_fingerprint(doc.node(id).unwrap(), t).unwrap();
    doc.transact("x", |tx| tx.rename(id, "Other")).unwrap();
    assert_eq!(node_fingerprint(doc.node(id).unwrap(), t).unwrap(), before);
    doc.transact("x", |tx| tx.set_param(id, "radius", Value::Length(6.0)))
        .unwrap();
    assert_ne!(node_fingerprint(doc.node(id).unwrap(), t).unwrap(), before);
    let coarse = Tolerance { linear: 1e-3, ..t };
    assert_ne!(
        node_fingerprint(doc.node(id).unwrap(), coarse).unwrap(),
        node_fingerprint(doc.node(id).unwrap(), t).unwrap()
    );
}

#[test]
fn the_document_tolerance_reaches_the_kernel_call() {
    let (registry, mut doc, id) = build(kinds::BLOCK, &[("dx", json!(0.5))]);
    assert_eq!(doc.node(id).unwrap().state, NodeState::UpToDate);
    // An edge of 0.5 mm is degenerate when the tolerance is 1 mm.
    let coarse = Tolerance {
        linear: 1.0,
        ..Tolerance::default()
    };
    doc.transact("tol", |tx| tx.set_tolerance(coarse)).unwrap();
    doc.rebuild(&registry.evaluators());
    let NodeState::Error(message) = &doc.node(id).unwrap().state else {
        panic!("the kernel accepted it");
    };
    assert!(message.starts_with("F.1:"), "{message}");
    doc.undo();
    doc.rebuild(&registry.evaluators());
    assert_eq!(doc.node(id).unwrap().state, NodeState::UpToDate);
}

#[test]
fn legacy_profile_text_gives_the_same_body_and_is_upgraded() {
    let square = json!([[0, 0], [2, 0], [2, 2], [0, 2]]);
    let (registry, mut doc, id) = build(kinds::PRISM, &[("profile", square)]);
    let new = doc
        .node(id)
        .unwrap()
        .params
        .value("profile")
        .unwrap()
        .clone();
    assert!(matches!(new, Value::Points2(_)));
    let body = |doc: &Document| {
        ShapeKey::of(&doc.output_as::<FeatureOutput>(id).unwrap().solids()[0]).unwrap()
    };
    let expected = body(&doc);
    let text = Value::Text("[[0.0,0.0],[2.0,0.0],[2.0,2.0],[0.0,2.0]]".into());
    doc.transact("old", |tx| tx.set_param(id, "profile", text))
        .unwrap();
    doc.rebuild(&registry.evaluators());
    assert_eq!(body(&doc), expected);
    assert_eq!(registry.upgrade_legacy(&mut doc).unwrap(), [id]);
    assert_eq!(doc.node(id).unwrap().params.value("profile"), Some(&new));
    assert!(registry.upgrade_legacy(&mut doc).unwrap().is_empty());
    // Text that cannot be read is left for the evaluator to report.
    let junk = Value::Text("[".into());
    doc.transact("junk", |tx| tx.set_param(id, "profile", junk.clone()))
        .unwrap();
    assert!(registry.upgrade_legacy(&mut doc).unwrap().is_empty());
    assert_eq!(doc.node(id).unwrap().params.value("profile"), Some(&junk));
}

/// Features as files from before boolean operations hold them: no `assemble`
/// parameter. Also what `upgrade_legacy` leaves.
#[test]
fn features_without_the_flag_are_assembled() {
    let registry = FeatureRegistry::new();
    let mut doc = new_part_template("p").unwrap();
    let body = doc.nodes().find(|n| n.kind == kinds::PART_BODY).unwrap().id;
    let second = doc
        .transact("add", |tx| {
            tx.add(body, block_spec("Block.1"))?;
            let b = tx.add(body, block_spec("Block.2"))?;
            tx.remove_param(b, mf_feat::ASSEMBLE)?;
            Ok(b)
        })
        .unwrap();
    doc.rebuild(&registry.evaluators());
    let both = solid(&doc, second);
    // Two coincident cubes, each with its own shell; the volumes add.
    assert_eq!(both.shell_ids().len(), 2);
    assert_eq!(both.face_ids().len(), 12);
    let volume = mf_ops::mass_properties(&both, 1e-10).unwrap().volume;
    assert!((volume - 2_000.0).abs() < 1e-9, "{volume}");
}
