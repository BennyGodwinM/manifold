//! Autosave and recovery: never lose work.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::*;
use serde_json::json;

const INTERVAL: Duration = Duration::from_secs(60);

#[test]
fn autosave_journals_dirty_documents_and_save_removes_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let p = path.to_str().unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    run(&mut s, "doc.save_as", json!({"path": p}));
    let start = Instant::now();
    assert!(s.autosave_tick(start, INTERVAL).written.is_empty());
    insert(&mut s, "prim.block", json!({}));
    assert_eq!(s.autosave_tick(start, INTERVAL).written.len(), 1);
    assert!(
        s.autosave_tick(start + INTERVAL * 2, INTERVAL)
            .written
            .is_empty()
    );
    insert(&mut s, "prim.sphere", json!({}));
    assert!(
        s.autosave_tick(start + INTERVAL / 2, INTERVAL)
            .written
            .is_empty()
    );
    assert_eq!(s.autosave_tick(start + INTERVAL, INTERVAL).written.len(), 1);
    let journal = s.recoverable(&path).unwrap().unwrap();
    run(&mut s, "doc.save", json!({}));
    assert!(!journal.exists());
    assert!(s.recoverable(&path).unwrap().is_none());
}

#[test]
fn work_survives_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let p = path.to_str().unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    run(&mut s, "doc.save_as", json!({"path": p}));
    insert(&mut s, "prim.block", json!({}));
    let lost = s.active().unwrap().document().clone();
    s.autosave_tick(Instant::now(), INTERVAL);
    drop(s); // no save, no close

    let mut s = session_in(dir.path());
    let report = run(&mut s, "doc.recover", json!({"path": p}));
    assert!(report.errors.is_empty());
    assert_eq!(*s.active().unwrap().document(), lost);
    assert!(s.active().unwrap().is_dirty());
    assert_eq!(s.features().evaluation_count(), 0);
    assert_eq!(s.scene().unwrap().instances.len(), 1);
    run(&mut s, "doc.save", json!({}));
    assert!(s.recoverable(&path).unwrap().is_none());
    assert!(!s.active().unwrap().is_dirty());
}

#[test]
fn saving_over_a_pending_journal_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let p = path.to_str().unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    run(&mut s, "doc.save_as", json!({"path": p}));
    insert(&mut s, "prim.block", json!({}));
    s.autosave_tick(Instant::now(), INTERVAL);
    drop(s);

    let mut s = session_in(dir.path());
    let report = run(&mut s, "doc.open", json!({"path": p}));
    assert_eq!(report.data["recovery_available"], json!(true));
    insert(&mut s, "prim.sphere", json!({}));
    run(&mut s, "doc.save", json!({}));
    let kept = dir.path().join("p.mfd.recover.kept1");
    let doc = mf_doc::load_document(&kept).unwrap().document;
    assert!(doc.nodes().any(|n| n.name == "Block.1"));
}

#[test]
fn unsaved_documents_are_journaled_and_recovered() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.cone", json!({}));
    assert_eq!(s.autosave_tick(Instant::now(), INTERVAL).written.len(), 1);
    drop(s);
    let mut s = session_in(dir.path());
    let journals = s.recoverable_unsaved().unwrap();
    assert_eq!(journals.len(), 1);
    run(
        &mut s,
        "doc.recover",
        json!({"journal": journals[0].to_str().unwrap()}),
    );
    assert!(s.active().unwrap().path().is_none());
    assert_eq!(s.scene().unwrap().instances.len(), 1);
    run(
        &mut s,
        "doc.save_as",
        json!({"path": dir.path().join("x.mfd").to_str().unwrap()}),
    );
    assert!(!journals[0].exists());
}

#[test]
fn closing_removes_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    let written = s.autosave_tick(Instant::now(), INTERVAL).written;
    run(&mut s, "doc.close", json!({"discard": true}));
    assert!(!written[0].exists());
    assert!(fail(&mut s, "doc.recover", json!({"path": "nothing.mfd"})).contains("nothing"));
}

#[test]
fn an_unwritable_journal_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("recovery"), b"a file, not a folder").unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    insert(&mut s, "prim.block", json!({}));
    let report = s.autosave_tick(Instant::now(), INTERVAL);
    assert!(report.written.is_empty());
    assert_eq!(report.errors.len(), 1);
}

#[test]
fn a_failed_save_leaves_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    run(
        &mut s,
        "doc.save_as",
        json!({"path": path.to_str().unwrap()}),
    );
    let old = std::fs::read(&path).unwrap();
    insert(&mut s, "prim.block", json!({}));
    let bad = dir.path().join("no/such/folder/p.mfd");
    fail(
        &mut s,
        "doc.save_as",
        json!({"path": bad.to_str().unwrap()}),
    );
    assert_eq!(std::fs::read(&path).unwrap(), old);
    assert!(s.active().unwrap().is_dirty());
    assert_eq!(
        s.active().unwrap().path(),
        Some(std::path::absolute(&path).unwrap().as_path())
    );
}
