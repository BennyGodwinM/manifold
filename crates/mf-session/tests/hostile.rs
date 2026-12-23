//! Damaged files give errors (or a rebuild), never a panic; golden files
//! keep loading.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use common::*;
use mf_doc::{Codec, Container, Section};
use mf_session::Mode;
use proptest::prelude::*;
use serde_json::json;

static FILE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let mut s = session();
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    insert(&mut s, "prim.cylinder", json!({}));
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    std::fs::read(path).unwrap()
});

fn open(bytes: &[u8]) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.mfd");
    std::fs::write(&path, bytes).unwrap();
    let mut s = session();
    s.open(&path).map_err(|e| e.to_string())?;
    s.scene().map_err(|e| e.to_string())?;
    s.tree().map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn truncated_files_are_errors() {
    for n in (0..FILE.len()).step_by(FILE.len() / 60 + 1) {
        assert!(open(&FILE[..n]).is_err(), "{n}");
    }
    assert!(open(&FILE).is_ok());
}

/// Replaces a section and fixes the checksum, so the parsers behind it see
/// the damage.
fn with_section(tag: [u8; 4], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut file = Container::from_bytes(&FILE).unwrap();
    for section in &mut file.sections {
        if section.tag() == tag {
            let mut data = section.data().unwrap();
            edit(&mut data);
            *section = Section::new(tag, Codec::Lz4, &data);
            break;
        }
    }
    file.to_bytes().unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(80))]

    #[test]
    fn mutated_files_never_panic(at in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let mut bytes = FILE.clone();
        let i = at.index(bytes.len());
        bytes[i] = byte;
        let _ = open(&bytes);
    }

    #[test]
    fn mutated_display_caches_never_panic(at in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let bytes = with_section(*b"DISP", |d| {
            let i = at.index(d.len());
            d[i] = byte;
        });
        // The cache is disposable: the document must still open.
        prop_assert!(open(&bytes).is_ok());
    }

    #[test]
    fn mutated_trees_never_panic(at in any::<prop::sample::Index>(), byte in 32u8..127) {
        let bytes = with_section(*b"TREE", |d| {
            let i = at.index(d.len());
            d[i] = byte;
        });
        let _ = open(&bytes);
    }
}

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v1_part_with_display.mfd")
}

#[test]
fn golden_version_1_part_loads() {
    let mut s = session();
    s.open(&golden()).unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    let scene = s.scene().unwrap();
    assert_eq!(scene.instances.len(), 6);
    assert_eq!(s.features().evaluation_count(), 0);
    let tree = s.tree().unwrap();
    assert_eq!(find(&tree, "PartBody").unwrap().children.len(), 6);
    let body = node(&s, "PartBody");
    let pi = std::f64::consts::PI;
    let expected = 1000.0 + 250.0 * pi + 130.0 * pi + 500.0 / 3.0 * pi + 80.0 * pi * pi + 400.0;
    let volume = s.mass_of(body).unwrap().volume;
    assert!((volume - expected).abs() < 1e-6 * expected, "{volume}");
}

#[test]
fn golden_version_2_points_loads() {
    let mut s = session();
    s.open(&golden().with_file_name("v2_prism_points_with_display.mfd"))
        .unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    assert_eq!(s.scene().unwrap().instances.len(), 1);
    assert_eq!(s.features().evaluation_count(), 0);
    let prism = node(&s, "Prism.1");
    assert!((s.mass_of(prism).unwrap().volume - 80.0).abs() < 1e-6);
}

#[test]
fn a_legacy_profile_is_saved_in_the_new_form() {
    let mut s = session();
    s.open(&golden()).unwrap();
    let prism = node(&s, "Prism.1");
    let profile =
        |doc: &mf_doc::Document| doc.node(prism).unwrap().params.value("profile").cloned();
    let points = profile(s.active().unwrap().document()).unwrap();
    assert!(matches!(points, mf_doc::Value::Points2(_)));
    // Upgrading is not an edit and costs no rebuild.
    assert!(!s.active().unwrap().is_dirty());
    assert!(s.active().unwrap().document().undo_stack_names().is_empty());
    assert_eq!(s.features().evaluation_count(), 0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.mfd");
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    let loaded = mf_doc::load_document(&path).unwrap();
    assert_eq!(profile(&loaded.document), Some(points));
    let mut again = session();
    again.open(&path).unwrap();
    assert_eq!(again.scene().unwrap().instances.len(), 6);
    assert_eq!(again.features().evaluation_count(), 0);
}
