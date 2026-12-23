//! Files of every schema version open with the same tree and the same solids.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;
use std::path::PathBuf;

use common::*;
use mf_session::{Mode, Session, TreeNode};
use serde_json::json;

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn labels(tree: &TreeNode, depth: usize, out: &mut Vec<String>) {
    out.push(format!("{}{}", "  ".repeat(depth), tree.label));
    for child in &tree.children {
        labels(child, depth + 1, out);
    }
}

fn tree(s: &mut Session) -> Vec<String> {
    let mut out = Vec::new();
    labels(&s.tree().unwrap(), 0, &mut out);
    out
}

#[track_caller]
fn mass(s: &mut Session, name: &str, volume: f64, area: f64) {
    let id = node(s, name);
    let m = s.mass_of(id).unwrap();
    assert!((m.volume - volume).abs() <= 1e-9 * volume, "{}", m.volume);
    assert!((m.area - area).abs() <= 1e-9 * area, "{}", m.area);
}

fn open(name: &str) -> Session {
    let mut s = session();
    s.open(&golden(name)).unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    assert_eq!(s.features().evaluation_count(), 0);
    s
}

fn log(s: &Session) -> &[String] {
    s.active().unwrap().document().migration_log()
}

// The numbers below were printed by the last schema 2 build for these files.

#[test]
fn version_1_opens_as_before() {
    let mut s = open("v1_part_with_display.mfd");
    let expected = [
        "All",
        "  xy plane",
        "  yz plane",
        "  zx plane",
        "  PartBody",
        "    Block.1",
        "    Cylinder.1",
        "    Cone.1",
        "    Sphere.1",
        "    Torus.1",
        "    Prism.1",
    ];
    assert_eq!(tree(&mut s), expected);
    assert_eq!(
        log(&s),
        [
            "schema 1 to 2: no changes",
            "schema 2 to 3: body member lists removed: 1"
        ]
    );
    mass(
        &mut s,
        "PartBody",
        3_906.972_336_049_568_6,
        2_864.346_656_687_166,
    );
}

#[test]
fn version_2_opens_as_before() {
    let mut s = open("v2_prism_points_with_display.mfd");
    let expected = [
        "Points",
        "  xy plane",
        "  yz plane",
        "  zx plane",
        "  PartBody",
        "    Prism.1",
    ];
    assert_eq!(tree(&mut s), expected);
    assert_eq!(log(&s), ["schema 2 to 3: body member lists removed: 1"]);
    mass(&mut s, "PartBody", 80.0, 112.000_000_000_000_01);
}

#[test]
fn version_3_part_with_display() {
    let mut s = open("v3_part_with_display.mfd");
    assert!(log(&s).is_empty());
    // The cylinder is in work: the sphere behind it is not part of the body.
    let scene = s.scene().unwrap();
    let drawn: Vec<_> = scene.instances.iter().map(|i| i.node).collect();
    assert_eq!(drawn, [node(&s, "Block.1"), node(&s, "Cylinder.1")]);
    let entries = s.tree().unwrap();
    assert!(find(&entries, "Cylinder.1").unwrap().in_work);
    assert!(!find(&entries, "Sphere.1").unwrap().active);
    let (volume, area) = (1000.0 + 250.0 * PI, 600.0 + 150.0 * PI);
    mass(&mut s, "PartBody", volume, area);
    // Saving again keeps the picture, with nothing to rebuild.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("again.mfd");
    let mut s = open("v3_part_with_display.mfd");
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    let mut again = session();
    again.open(&path).unwrap();
    assert_eq!(picture(&again.scene().unwrap()), picture(&scene));
    assert_eq!(again.features().evaluation_count(), 0);
}

#[test]
fn version_3_sketches_and_features() {
    let mut s = open("v3_sketches.mfd");
    let expected = [
        "Plate",
        "  xy plane",
        "  yz plane",
        "  zx plane",
        "  PartBody",
        "    Sketch.1",
        "    Pad.1",
        "    Sketch.2",
        "    Pad.2",
        "    Sketch.3",
        "    Shaft.1",
        "    Shown",
    ];
    assert_eq!(tree(&mut s), expected);
    let report = run(&mut s, "doc.design_mode", json!({}));
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(tree(&mut s), expected);
    // Pads 100 x 50 x 20 and radius 10 x 15, and a circle of radius 3.3 turned
    // one radian at radius 70.
    let volume = 100_000.0 + 1_500.0 * PI + PI * 3.3 * 3.3 * 70.0;
    let body = node(&s, "PartBody");
    let m = s.mass_of(body).unwrap();
    assert!((m.volume - volume).abs() <= 1e-9 * volume, "{}", m.volume);
    let sketch = node(&s, "Sketch.1").0;
    let data = run(&mut s, "sketch.measure", json!({ "node": sketch })).data;
    assert_eq!(data["degrees_of_freedom"], 0);
    assert_eq!(data["area"].as_f64(), Some(5_000.0));
}
