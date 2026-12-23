//! Units, product structure and scale.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use mf_doc::product::{compose, translation};
use mf_doc::*;
use std::f64::consts::PI;
use std::time::Instant;

#[test]
fn length_conversions() {
    for (unit, mm) in [
        (LengthUnit::Mm, 1.0),
        (LengthUnit::Cm, 10.0),
        (LengthUnit::M, 1000.0),
        (LengthUnit::In, 25.4),
        (LengthUnit::Ft, 304.8),
        (LengthUnit::Um, 0.001),
    ] {
        assert_eq!(unit.to_mm(1.0), mm);
        assert!((unit.from_mm(unit.to_mm(3.7)) - 3.7).abs() < 1e-12);
    }
}

#[test]
fn angle_conversions_and_symbols() {
    assert!((AngleUnit::Deg.to_rad(180.0) - PI).abs() < 1e-15);
    assert_eq!(AngleUnit::Rad.to_rad(2.0), 2.0);
    for u in LengthUnit::ALL {
        assert_eq!(LengthUnit::from_symbol(u.symbol()), Some(u));
    }
    for u in AngleUnit::ALL {
        assert_eq!(AngleUnit::from_symbol(u.symbol()), Some(u));
    }
    assert_eq!(LengthUnit::from_symbol("um"), Some(LengthUnit::Um));
    assert_eq!(LengthUnit::from_symbol("yd"), None);
}

#[test]
fn formatting() {
    assert_eq!(LengthUnit::In.format(25.4, 2), "1.00 in");
    assert_eq!(LengthUnit::Um.format(0.5, 0), "500 µm");
    assert_eq!(LengthUnit::Mm.format(-1e-9, 3), "0.000 mm");
    assert_eq!(LengthUnit::Mm.format(-0.5, 2), "-0.50 mm");
    assert_eq!(Units::default().format_angle(PI / 2.0), "90.00 deg");
    assert_eq!(Units::default().format_length(1.0), "1.000 mm");
}

#[test]
fn transforms_compose_in_order() {
    let mut turn = IDENTITY; // 90 degrees about Z
    turn[0] = 0.0;
    turn[1] = 1.0;
    turn[4] = -1.0;
    turn[5] = 0.0;
    let m = compose(&turn, &translation(1.0, 0.0, 0.0));
    assert_eq!(&m[12..15], &[0.0, 1.0, 0.0]);
    assert_eq!(compose(&IDENTITY, &m), m);
}

fn product() -> Document {
    Document::new(DocKind::Product, "asm")
}

#[test]
fn nested_instances_accumulate_transforms() {
    let mut d = product();
    let root = d.root();
    let (a, b, c) = d
        .transact("i", |tx| {
            let a = tx.add_instance(
                root,
                "a",
                "sub.mfd",
                SourceNode::External(7),
                translation(1.0, 0.0, 0.0),
            )?;
            let group = tx.add(a, NodeSpec::new("group", "g"))?;
            let b = tx.add_instance(
                group,
                "b",
                "",
                SourceNode::External(3),
                translation(0.0, 2.0, 0.0),
            )?;
            let c = tx.add_instance(root, "c", "c.mfd", SourceNode::External(1), IDENTITY)?;
            tx.set_visible(a, false)?;
            Ok((a, b, c))
        })
        .unwrap();
    let all: Vec<_> = d.instances().collect::<Result<_>>().unwrap();
    let ids: Vec<_> = all.iter().map(|i| i.node.id).collect();
    assert_eq!(ids, [a, b, c]);
    assert_eq!(&all[1].world[12..15], &[1.0, 2.0, 0.0]);
    assert_eq!((all[0].depth, all[1].depth, all[2].depth), (0, 1, 0));
    assert_eq!(
        (all[0].visible, all[1].visible, all[2].visible),
        (false, false, true)
    );
    assert_eq!(all[0].source.path, "sub.mfd");
    assert_eq!(all[0].source.node, Some(SourceNode::External(7)));
    assert_eq!(all[1].parent, Some(0));
    d.transact("s", |tx| tx.set_suppressed(a, true)).unwrap();
    assert_eq!(d.instance_count().unwrap(), 1);
}

#[test]
fn hundred_thousand_nodes() {
    let mut d = part();
    d.mark_order_dependent("feat").unwrap();
    let root = d.root();
    let t = Instant::now();
    d.transact("build", |tx| {
        let mut body = root;
        let mut last = root;
        for i in 0..100_000 {
            if i % 1000 == 0 {
                body = tx.add(root, NodeSpec::new("body", "b"))?;
            }
            let mut spec = NodeSpec::new("feat", "f").with_param("x", Value::Real(1.0));
            if i % 7 == 0 {
                spec = spec.with_param("r", Value::Ref(last));
            }
            last = tx.add(body, spec)?;
        }
        Ok(())
    })
    .unwrap();
    println!("build 100k nodes: {:?}", t.elapsed());
    let t = Instant::now();
    let order = d.topological_order();
    let order_time = t.elapsed();
    println!("topological order of {}: {order_time:?}", order.len());
    assert_eq!(order.len(), d.len());
    assert!(order_time.as_secs_f64() < 1.0);
    let (reg, _) = registry();
    let t = Instant::now();
    let r = d.rebuild(&reg);
    println!("full rebuild, trivial evaluator: {:?}", t.elapsed());
    assert_eq!(r.failed, 0);
    let t = Instant::now();
    let last = *order.last().unwrap();
    set_x(&mut d, last, 2.0);
    assert_eq!(d.rebuild(&reg).evaluated, 1);
    println!("edit + incremental rebuild of 1: {:?}", t.elapsed());
    assert!(t.elapsed().as_secs_f64() < 1.0);
}

#[test]
fn ten_thousand_instances() {
    let mut d = product();
    let root = d.root();
    let t = Instant::now();
    d.transact("build", |tx| {
        for i in 0..10_000 {
            tx.add_instance(
                root,
                format!("part.{i}"),
                "p.mfd",
                SourceNode::External(2),
                translation(f64::from(i), 0.0, 0.0),
            )?;
        }
        Ok(())
    })
    .unwrap();
    println!("build 10k instances: {:?}", t.elapsed());
    let t = Instant::now();
    let sum: f64 = d.instances().map(|i| i.unwrap().world[12]).sum();
    let iterate = t.elapsed();
    println!("iterate 10k instances: {iterate:?}");
    assert_eq!(sum, 9999.0 * 10_000.0 / 2.0);
    assert!(iterate.as_secs_f64() < 1.0);
    let t = Instant::now();
    assert_eq!(d.topological_order().len(), 10_001);
    println!("topological order: {:?}", t.elapsed());
    assert!(t.elapsed().as_secs_f64() < 1.0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.mfd");
    let t = Instant::now();
    save_document(&path, &d, &[]).unwrap();
    println!("save: {:?}", t.elapsed());
    let t = Instant::now();
    assert_eq!(load_document(&path).unwrap().document, d);
    println!("load: {:?}", t.elapsed());
}
