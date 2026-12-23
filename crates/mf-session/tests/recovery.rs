//! Autosave and recovery: never lose work.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::*;
use mf_session::{Session, SessionOptions};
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

#[test]
fn kept_journals_are_listed_recoverable_and_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let p = path.to_str().unwrap();
    let options = SessionOptions {
        recovery_dir: dir.path().join("recovery"),
        kept_recoveries: 2,
        ..SessionOptions::default()
    };
    let mut s = Session::new(options.clone());
    run(&mut s, "doc.new_part", json!({}));
    run(&mut s, "doc.save_as", json!({"path": p}));
    drop(s);
    // Four sessions crash, and each following one saves over the journal.
    for kind in ["prim.block", "prim.sphere", "prim.cone", "prim.torus"] {
        let mut s = Session::new(options.clone());
        run(&mut s, "doc.open", json!({"path": p}));
        insert(&mut s, kind, json!({}));
        s.autosave_tick(Instant::now(), INTERVAL);
        drop(s);
        let mut s = Session::new(options.clone());
        run(&mut s, "doc.open", json!({"path": p}));
        run(&mut s, "doc.save", json!({}));
    }
    let mut s = Session::new(options.clone());
    let report = run(&mut s, "doc.open", json!({"path": p}));
    assert_eq!(report.data["kept_journals"].as_array().unwrap().len(), 2);
    let kept = s.recoveries(&path).unwrap();
    assert_eq!(kept.len(), 2);
    assert!(kept[0].modified >= kept[1].modified);
    run(&mut s, "doc.close", json!({}));

    // A live journal must survive recovering and saving a kept one.
    run(&mut s, "doc.open", json!({"path": p}));
    insert(&mut s, "prim.cylinder", json!({}));
    s.autosave_tick(Instant::now(), INTERVAL);
    drop(s);
    let mut s = Session::new(options);
    let old = kept[1].journal.to_str().unwrap();
    run(&mut s, "doc.recover", json!({"path": p, "journal": old}));
    let doc = s.active().unwrap().document();
    assert!(doc.nodes().any(|n| n.name == "Cone.1"));
    assert!(s.active().unwrap().is_dirty());
    run(&mut s, "doc.save", json!({}));
    let newest = &s.recoveries(&path).unwrap()[0];
    let doc = mf_doc::load_document(&newest.journal).unwrap().document;
    assert!(doc.nodes().any(|n| n.name == "Cylinder.1"));
    assert!(
        fail(
            &mut s,
            "doc.recover",
            json!({"path": "x.mfd", "journal": p})
        )
        .contains("not a")
    );
}

#[test]
fn the_retention_count_is_a_setting() {
    let mut settings = mf_cmd::Settings::new();
    SessionOptions::define_settings(&mut settings).unwrap();
    assert_eq!(
        SessionOptions::from_settings(&settings).kept_recoveries,
        mf_doc::DEFAULT_KEPT_RECOVERIES
    );
    settings
        .set("files.kept_recoveries", mf_cmd::SettingValue::Int(9))
        .unwrap();
    assert_eq!(SessionOptions::from_settings(&settings).kept_recoveries, 9);
}

#[test]
fn a_running_instance_keeps_its_journals_to_itself() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let p = path.to_str().unwrap();
    let mut first = session_in(dir.path());
    run(&mut first, "doc.new_part", json!({}));
    run(&mut first, "doc.save_as", json!({"path": p}));
    insert(&mut first, "prim.block", json!({}));
    run(&mut first, "doc.new_part", json!({}));
    insert(&mut first, "prim.sphere", json!({}));
    let written = first.autosave_tick(Instant::now(), INTERVAL).written;
    assert_eq!(written.len(), 2);

    // A second instance sees nothing to recover and destroys nothing.
    let mut second = session_in(dir.path());
    assert!(second.recoverable(&path).unwrap().is_none());
    assert!(second.recoverable_unsaved().unwrap().is_empty());
    second.discard_recovery(&path).unwrap();
    run(&mut second, "doc.open", json!({"path": p}));
    insert(&mut second, "prim.cone", json!({}));
    let spare = second.autosave_tick(Instant::now(), INTERVAL).written;
    assert_eq!(spare.len(), 1);
    assert!(!written.contains(&spare[0]));
    run(&mut second, "doc.save", json!({}));
    assert!(written.iter().all(|j| j.exists()));
    drop(second);

    // Once the first is gone, its journals are offered.
    drop(first);
    let third = session_in(dir.path());
    assert_eq!(third.recoverable_unsaved().unwrap().len(), 1);
    // The file was saved by the second instance after the first's journal.
    assert!(written.iter().all(|j| j.exists()));
}

#[test]
fn a_stale_owner_counts_as_crashed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let p = path.to_str().unwrap();
    let mut s = session_in(dir.path());
    run(&mut s, "doc.new_part", json!({}));
    run(&mut s, "doc.save_as", json!({"path": p}));
    insert(&mut s, "prim.block", json!({}));
    let written = s.autosave_tick(Instant::now(), INTERVAL).written;
    drop(s);
    // A crash leaves the lock file behind, unlocked.
    let mut lock = written[0].clone().into_os_string();
    lock.push(".lock");
    std::fs::write(&lock, b"").unwrap();

    let mut s = session_in(dir.path());
    assert!(s.recoverable(&path).unwrap().is_some());
    run(&mut s, "doc.recover", json!({"path": p}));
    let other = session_in(dir.path());
    assert!(
        other.recoverable(&path).unwrap().is_none(),
        "now being edited"
    );
}
