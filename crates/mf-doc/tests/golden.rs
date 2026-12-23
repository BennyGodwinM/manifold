//! Files written by released schema versions must keep loading. See
//! `golden/README.md`: the files are never regenerated.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use mf_doc::product::{DEFINITIONS_KIND, translation};
use mf_doc::*;
use std::path::PathBuf;

const THUMBNAIL: &[u8] = b"golden thumbnail";

fn expected_part() -> Document {
    let mut d = Document::new(DocKind::Part, "golden part");
    d.mark_order_dependent("pad").unwrap();
    let root = d.root();
    d.transact("build", |tx| {
        tx.set_units(Units {
            length: LengthUnit::In,
            angle: AngleUnit::Rad,
            length_decimals: 4,
            angle_decimals: 5,
        })?;
        tx.set_tolerance(Tolerance {
            linear: 2e-4,
            angular: 3e-9,
        })?;
        let body = tx.add(root, NodeSpec::new("body", "PartBody"))?;
        let first = tx.add(
            body,
            NodeSpec::new("pad", "Pad.1")
                .with_param(
                    "length",
                    Param::new(Value::Length(12.5))
                        .with_expr("2 * 6.25")
                        .with_limits(Some(0.0), Some(100.0)),
                )
                .with_param("angle", Value::Angle(0.1 + 0.2))
                .with_param("real", Value::Real(1.0 / 3.0))
                .with_param("int", Value::Int(-42))
                .with_param("bool", Value::Bool(true))
                .with_param("text", Value::Text("Ø10 µm \"q\"".into()))
                .with_param("point", Value::Point([1.0, -2.5, 3e-7]))
                .with_param("vector", Value::Vector([0.0, 0.0, 1.0]))
                .with_param("transform", Value::Transform(translation(1.0, 2.0, 3.0))),
        )?;
        let second = tx.add(
            body,
            NodeSpec::new("pad", "Pad.2").with_param("ref", Value::Ref(first)),
        )?;
        let third = tx.add(
            body,
            NodeSpec::new("group", "set").with_param("list", Value::RefList(vec![second, first])),
        )?;
        tx.set_visible(third, false)?;
        tx.set_suppressed(second, true)
    })
    .unwrap();
    d
}

fn expected_product() -> Document {
    let mut d = Document::new(DocKind::Product, "golden product");
    let root = d.root();
    d.transact("build", |tx| {
        let defs = tx.add(root, NodeSpec::new(DEFINITIONS_KIND, "Definitions"))?;
        let wheel = tx.add(defs, NodeSpec::new("assembly", "Wheel"))?;
        for i in 0..3 {
            tx.add_instance(
                wheel,
                format!("Bolt.{i}"),
                "parts/bolt.mfd",
                SourceNode::External(2),
                translation(f64::from(i), 0.0, 0.0),
            )?;
        }
        let axle = tx.add(defs, NodeSpec::new("assembly", "Axle"))?;
        for y in [-5.0, 5.0] {
            let at = translation(0.0, y, 0.0);
            tx.add_instance(axle, "Wheel", "", SourceNode::Embedded(wheel), at)?;
        }
        for z in [0.0, 100.0] {
            let at = translation(0.0, 0.0, z);
            tx.add_instance(root, "Axle", "", SourceNode::Embedded(axle), at)?;
        }
        Ok(())
    })
    .unwrap();
    d
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn check(name: &str, expected: &Document) -> LoadedDocument {
    let loaded = load_document(&golden(name)).unwrap();
    assert_eq!(&loaded.document, expected);
    for node in expected.nodes() {
        assert_eq!(
            loaded.document.inputs_of(node.id),
            expected.inputs_of(node.id)
        );
    }
    assert_eq!(loaded.extra_sections.len(), 1);
    assert_eq!(loaded.extra_sections[0].data().unwrap(), THUMBNAIL);
    loaded
}

#[test]
fn v1_part() {
    check("v1_part.mfd", &expected_part());
}

#[test]
fn v1_product() {
    let loaded = check("v1_product.mfd", &expected_product());
    // 2 axles, each with 2 wheels of 3 bolts.
    assert_eq!(loaded.document.instance_count().unwrap(), 2 + 4 + 12);
}

fn expected_points() -> Document {
    let mut d = Document::new(DocKind::Part, "golden points");
    let root = d.root();
    d.transact("build", |tx| {
        tx.add(
            root,
            NodeSpec::new("prim.prism", "Prism.1")
                .with_param(
                    "profile",
                    Value::Points2(vec![[0.0, 0.0], [0.1 + 0.2, 0.0], [1.0 / 3.0, 8.0]]),
                )
                .with_param("path", Value::Points3(vec![[1.0, -2.5, 3e-7], [0.0; 3]])),
        )?;
        Ok(())
    })
    .unwrap();
    d
}

#[test]
fn v2_part_points() {
    check("v2_part_points.mfd", &expected_points());
}

/// Schema 3: a body as an ordered feature list with an in-work object.
fn expected_v3_part() -> Document {
    let mut d = Document::new(DocKind::Part, "golden sequence");
    d.mark_sequence("part.body", ["pad", "part.body"]).unwrap();
    let root = d.root();
    d.transact("build", |tx| {
        let body = tx.add(root, NodeSpec::new("part.body", "PartBody"))?;
        let first = tx.add(body, NodeSpec::new("pad", "Pad.1"))?;
        let second = tx.add(body, NodeSpec::new("pad", "Pad.2"))?;
        let third = tx.add(
            body,
            NodeSpec::new("pad", "Pad.3").with_param("support", Value::Ref(first)),
        )?;
        tx.add(body, NodeSpec::new("pad", "Pad.4"))?;
        tx.set_suppressed(second, true)?;
        tx.set_param(body, IN_WORK, Value::Ref(third))
    })
    .unwrap();
    d
}

fn expected_v3_product() -> Document {
    let mut d = Document::new(DocKind::Product, "golden sequence product");
    d.mark_sequence("part.body", ["pad", "part.body"]).unwrap();
    let root = d.root();
    d.transact("build", |tx| {
        let defs = tx.add(root, NodeSpec::new(DEFINITIONS_KIND, "Definitions"))?;
        let body = tx.add(defs, NodeSpec::new("part.body", "Pin"))?;
        tx.add(body, NodeSpec::new("pad", "Pad.1"))?;
        tx.add(body, NodeSpec::new("pad", "Pad.2"))?;
        for x in [0.0, 10.0] {
            let at = translation(x, 0.0, 0.0);
            tx.add_instance(root, "Pin", "", SourceNode::Embedded(body), at)?;
        }
        Ok(())
    })
    .unwrap();
    d
}

fn id_of(d: &Document, name: &str) -> NodeId {
    d.nodes().find(|n| n.name == name).unwrap().id
}

#[test]
fn v3_part_sequence() {
    let loaded = check("v3_part_sequence.mfd", &expected_v3_part()).document;
    let id = |name| id_of(&loaded, name);
    assert_eq!(loaded.result_feature(id("PartBody")), Some(id("Pad.3")));
    // The suppressed feature is stepped over.
    assert_eq!(loaded.inputs_of(id("Pad.3")), [id("Pad.1")]);
    assert_eq!(loaded.inputs_of(id("PartBody")), [id("Pad.3")]);
    assert!(loaded.migration_log().is_empty());
}

#[test]
fn v3_product_sequence() {
    let loaded = check("v3_product_sequence.mfd", &expected_v3_product()).document;
    assert_eq!(loaded.instance_count().unwrap(), 2);
    let pin = id_of(&loaded, "Pin");
    assert_eq!(loaded.result_feature(pin), Some(id_of(&loaded, "Pad.2")));
}

#[test]
fn older_files_record_their_migrations() {
    for (name, steps) in [("v1_part.mfd", 2), ("v2_part_points.mfd", 1)] {
        let log = load_document(&golden(name)).unwrap().document;
        assert_eq!(log.migration_log().len(), steps, "{name}");
        assert!(log.migration_log().iter().all(|e| e.starts_with("schema ")));
    }
}
