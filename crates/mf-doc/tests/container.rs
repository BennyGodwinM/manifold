//! File container, migrations and autosave.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use mf_doc::*;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn sample() -> Document {
    let mut d = part();
    d.mark_order_dependent("feat").unwrap();
    let a = add(&mut d, "feat", 0.1 + 0.2, &[]);
    let b = add(&mut d, "feat", 1.0 / 3.0, &[a]);
    d.transact("v", |tx| {
        tx.set_param(a, "t", Value::Transform(IDENTITY))?;
        tx.set_param(a, "p", Value::Point([1e-300, -0.0, 1e300]))?;
        tx.set_param(a, "v", Value::Vector([1.0, 2.0, 3.0]))?;
        tx.set_param(
            a,
            "s",
            Param::new(Value::Text("µ \"x\"".into())).with_expr("e"),
        )?;
        tx.set_param(a, "i", Value::Int(i64::MIN))?;
        tx.set_param(a, "g", Value::Angle(1.5))?;
        tx.set_param(a, "b", Value::Bool(false))?;
        tx.set_param(
            a,
            "l",
            Param::new(Value::Length(2.0)).with_limits(Some(0.0), None),
        )?;
        tx.set_suppressed(b, true)?;
        tx.set_visible(b, false)
    })
    .unwrap();
    d
}

fn file(name: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    (dir, path)
}

fn saved() -> (tempfile::TempDir, PathBuf, Vec<u8>) {
    let (dir, path) = file("a.mfd");
    save_document(&path, &sample(), &[]).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    (dir, path, bytes)
}

fn load_bytes(bytes: &[u8]) -> Result<LoadedDocument> {
    let (_dir, path) = file("b.mfd");
    std::fs::write(&path, bytes).unwrap();
    load_document(&path)
}

#[test]
fn round_trip() {
    let (_dir, path) = file("a.mfd");
    let d = sample();
    save_document(&path, &d, &[]).unwrap();
    let l = load_document(&path).unwrap();
    assert_eq!(l.document, d);
    assert_eq!(l.manifest.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(l.manifest.kind, DocKind::Part);
    assert!(l.extra_sections.is_empty());
    assert!(l.document.undo_stack_names().is_empty());
    let order: Vec<_> = l.document.order_dependent_kinds().collect();
    assert_eq!(order, ["feat"]);
    // Everything not suppressed must be rebuilt.
    assert_eq!(l.document.dirty_nodes().count(), 2);
}

#[test]
fn next_id_survives() {
    let (_dir, path) = file("a.mfd");
    let mut d = sample();
    let last = add(&mut d, "f", 0.0, &[]);
    d.transact("rm", |tx| tx.remove(last)).unwrap();
    save_document(&path, &d, &[]).unwrap();
    let mut l = load_document(&path).unwrap().document;
    assert!(add(&mut l, "f", 0.0, &[]) > last);
}

#[test]
fn header_layout_matches_spec() {
    let (_dir, _, b) = saved();
    assert_eq!(&b[..4], b"MFLD");
    assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 2);
    assert_eq!(&b[12..16], b"MANI");
    let offset = u64::from_le_bytes(b[16..24].try_into().unwrap());
    assert_eq!(offset, 12 + 2 * 33);
    let len = u64::from_le_bytes(b[24..32].try_into().unwrap());
    let crc = u32::from_le_bytes(b[40..44].try_into().unwrap());
    let body = &b[offset as usize..(offset + len) as usize];
    assert_eq!(crc32fast::hash(body), crc);
    assert_eq!(b[44], 0);
    assert_eq!(&b[45..49], b"TREE");
    assert_eq!(b[77], 1);
}

#[test]
fn unknown_sections_are_preserved_byte_for_byte() {
    let (_dir, path) = file("a.mfd");
    let extra = vec![
        Section::new(*b"XTRA", Codec::Raw, &[0, 1, 2, 255]),
        Section::new(*b"DISP", Codec::Lz4, &[7u8; 5000]),
    ];
    save_document(&path, &sample(), &extra).unwrap();
    let l = load_document(&path).unwrap();
    assert_eq!(l.extra_sections, extra);
    save_document(&path, &l.document, &l.extra_sections).unwrap();
    let again = load_document(&path).unwrap();
    assert_eq!(again.extra_sections, extra);
    assert_eq!(again.extra_sections[1].data().unwrap(), vec![7u8; 5000]);
    assert!(again.extra_sections[1].stored().len() < 100);
}

#[test]
fn unknown_codec_is_preserved_but_not_decoded() {
    let (_dir, path) = file("a.mfd");
    save_document(
        &path,
        &sample(),
        &[Section::new(*b"ZZZZ", Codec::Raw, b"abc")],
    )
    .unwrap();
    let mut b = std::fs::read(&path).unwrap();
    b[12 + 2 * 33 + 32] = 9;
    let l = load_bytes(&b).unwrap();
    assert!(matches!(
        l.extra_sections[0].data(),
        Err(DocError::UnknownCodec { codec: 9, .. })
    ));
    save_document(&path, &l.document, &l.extra_sections).unwrap();
    let again = load_document(&path).unwrap();
    assert_eq!(again.extra_sections, l.extra_sections);
}

#[test]
fn reserved_and_duplicate_extras_are_rejected() {
    let (_dir, path) = file("a.mfd");
    let s = |t: &[u8; 4]| Section::new(*t, Codec::Raw, b"x");
    let r = save_document(&path, &sample(), &[s(b"TREE")]);
    assert!(matches!(r, Err(DocError::ReservedSection(_))));
    let r = save_document(&path, &sample(), &[s(b"THMB"), s(b"THMB")]);
    assert!(matches!(r, Err(DocError::DuplicateSection(_))));
    assert!(!path.exists());
}

#[test]
fn bad_magic() {
    let (_dir, _, mut b) = saved();
    b[0] = b'X';
    assert!(matches!(load_bytes(&b), Err(DocError::BadMagic)));
    assert!(matches!(load_bytes(b"PK"), Err(DocError::BadMagic)));
}

#[test]
fn newer_container_version() {
    let (_dir, _, mut b) = saved();
    b[4] = 2;
    assert!(matches!(
        load_bytes(&b),
        Err(DocError::NewerContainer {
            found: 2,
            supported: 1
        })
    ));
    b[4] = 0;
    assert!(matches!(
        load_bytes(&b),
        Err(DocError::UnsupportedContainer(0))
    ));
}

#[test]
fn truncation_anywhere_is_reported() {
    let (_dir, _, b) = saved();
    for len in [0, 2, 8, 20, 70, 90, b.len() - 1] {
        let r = load_bytes(&b[..len]);
        assert!(matches!(r, Err(DocError::Truncated(_))), "{len}: {r:?}");
    }
}

#[test]
fn flipped_payload_byte_is_a_crc_mismatch() {
    let (_dir, _, mut b) = saved();
    let last = b.len() - 1;
    b[last] ^= 1;
    assert!(matches!(load_bytes(&b), Err(DocError::CrcMismatch(t)) if t == "TREE"));
}

#[test]
fn absurd_raw_length_is_rejected_without_allocating() {
    let (_dir, _, mut b) = saved();
    b[45 + 20..45 + 28].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(matches!(load_bytes(&b), Err(DocError::Decompress(_))));
}

#[test]
fn missing_section() {
    let c = Container {
        sections: vec![Section::new(
            *b"MANI",
            Codec::Raw,
            b"{\"schema_version\":1}",
        )],
    };
    let r = load_bytes(&c.to_bytes().unwrap());
    assert!(matches!(r, Err(DocError::MissingSection(t)) if t == "TREE"));
}

#[test]
fn inconsistent_tree_is_rejected() {
    let manifest = r#"{"app_version":"0","kind":"part","schema_version":1,
        "units":{},"tolerance":{"linear":1e-5,"angular":1e-11}}"#;
    let root = r#"{"id":1,"kind":"part","name":"p","children":[2]}"#;
    let cases = [
        "",
        r#",{"id":2,"kind":"f","name":"a","parent":2}"#,
        r#",{"id":2,"kind":"f","name":"a","parent":1,"params":[["r",{"value":{"type":"Ref","v":9}}]]}"#,
        r#",{"id":2,"kind":"f","name":"a","parent":1,"params":[["r",{"value":{"type":"Ref","v":2}}]]}"#,
    ];
    for case in cases {
        let tree = format!(r#"{{"name":"p","root":1,"next_id":3,"nodes":[{root}{case}]}}"#);
        let c = Container {
            sections: vec![
                Section::new(*b"MANI", Codec::Raw, manifest.as_bytes()),
                Section::new(*b"TREE", Codec::Raw, tree.as_bytes()),
            ],
        };
        let r = load_bytes(&c.to_bytes().unwrap());
        assert!(
            matches!(r, Err(DocError::InvalidDocument(_))),
            "{case}: {r:?}"
        );
    }
}

#[test]
fn lazy_reading() {
    let (_dir, path) = file("a.mfd");
    let extra = Section::new(*b"THMB", Codec::Raw, b"png");
    save_document(&path, &sample(), std::slice::from_ref(&extra)).unwrap();
    let mut f = ContainerFile::open(&path).unwrap();
    assert_eq!(f.tags().collect::<Vec<_>>(), [*b"MANI", *b"TREE", *b"THMB"]);
    assert_eq!(f.section(*b"THMB").unwrap(), Some(extra));
    assert_eq!(f.section(*b"NONE").unwrap(), None);
}

#[test]
fn failed_atomic_write_keeps_old_file() {
    let (dir, path, old) = saved();
    let r = atomic_write(&path, |w| {
        w.write_all(&[0u8; 100_000])?;
        w.flush()?;
        Err(std::io::Error::other("disk full"))
    });
    assert_eq!(r.unwrap_err().to_string(), "disk full");
    assert_eq!(std::fs::read(&path).unwrap(), old);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn atomic_write_replaces() {
    let (dir, path, _) = saved();
    atomic_write(&path, |w| w.write_all(b"new")).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

/// Fake version 0 called the document name "title".
fn v0_to_v1(mut data: serde_json::Value) -> Result<serde_json::Value> {
    let tree = data["tree"].as_object_mut().unwrap();
    let title = tree.remove("title").unwrap();
    tree.insert("name".into(), title);
    Ok(data)
}

fn v0_file() -> (tempfile::TempDir, PathBuf) {
    let manifest = r#"{"app_version":"0.0","kind":"part","schema_version":0,
        "units":{},"tolerance":{"linear":1e-5,"angular":1e-11}}"#;
    let tree = r#"{"title":"old","root":1,"next_id":2,
        "nodes":[{"id":1,"kind":"part","name":"old"}]}"#;
    let (dir, path) = file("v0.mfd");
    Container {
        sections: vec![
            Section::new(*b"MANI", Codec::Raw, manifest.as_bytes()),
            Section::new(*b"TREE", Codec::Raw, tree.as_bytes()),
        ],
    }
    .save(&path)
    .unwrap();
    (dir, path)
}

#[test]
fn migration_v0_to_v1() {
    let (_dir, path) = v0_file();
    let m = Migrations::default().with_step(0, v0_to_v1);
    let l = load_document_with(&path, &m).unwrap();
    assert_eq!(l.document.name(), "old");
    assert_eq!(l.manifest.schema_version, CURRENT_SCHEMA_VERSION);
}

#[test]
fn missing_migration_and_newer_schema() {
    let (_dir, path) = v0_file();
    assert!(matches!(
        load_document(&path),
        Err(DocError::NoMigration(0))
    ));
    let m = Migrations::new(1).with_step(0, v0_to_v1);
    assert!(matches!(
        m.apply(2, serde_json::Value::Null),
        Err(DocError::NewerSchema {
            found: 2,
            supported: 1
        })
    ));
}

fn age(path: &std::path::Path, seconds: u64) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .unwrap();
}

#[test]
fn recovery_newer_than_file_is_found_and_cleared_by_save() {
    let (_dir, path, _) = saved();
    assert_eq!(find_recovery(&path).unwrap(), None);
    age(&path, 60);
    let mut d = sample();
    add(&mut d, "f", 1.0, &[]);
    let journal = write_recovery(RecoveryTarget::Saved(&path), &d, &[]).unwrap();
    assert_eq!(journal, recovery_path(&path));
    assert!(journal.to_string_lossy().ends_with("a.mfd.recover"));
    let found = find_recovery(&path).unwrap().unwrap();
    assert_eq!(load_document(&found.journal).unwrap().document, d);
    save_document(&path, &d, &[]).unwrap();
    assert!(!journal.exists());
    assert_eq!(find_recovery(&path).unwrap(), None);
}

#[test]
fn stale_recovery_is_ignored() {
    let (_dir, path, _) = saved();
    let journal = write_recovery(RecoveryTarget::Saved(&path), &sample(), &[]).unwrap();
    age(&journal, 60);
    assert_eq!(find_recovery(&path).unwrap(), None);
    discard_recovery(&path).unwrap();
    discard_recovery(&path).unwrap();
    assert!(!journal.exists());
}

#[test]
fn unsaved_documents_recover_from_a_folder() {
    let (dir, _) = file("x");
    let folder = dir.path().join("recovery");
    assert!(find_unsaved_recoveries(&folder).unwrap().is_empty());
    let target = RecoveryTarget::Unsaved {
        folder: &folder,
        key: "../Part 1:2",
    };
    let journal = write_recovery(target, &sample(), &[]).unwrap();
    assert_eq!(journal.parent(), Some(folder.as_path()));
    let found = find_unsaved_recoveries(&folder).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(load_document(&journal).unwrap().document, sample());
}
