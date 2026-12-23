//! Set-aside recovery journals: listed, and bounded.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use mf_doc::*;

fn journal(path: &Path, name: &str) {
    let d = Document::new(DocKind::Part, name);
    write_recovery(RecoveryTarget::Saved(path), &d, &[]).unwrap();
}

fn names(found: &[Recovery]) -> Vec<String> {
    found
        .iter()
        .map(|r| {
            load_document(&r.journal)
                .unwrap()
                .document
                .name()
                .to_owned()
        })
        .collect()
}

#[test]
fn kept_journals_are_listed_newest_first_and_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    assert!(keep_recovery(&path, 3).unwrap().is_none());
    assert!(find_recoveries(&path).unwrap().is_empty());
    for i in 1..=12 {
        journal(&path, &format!("work {i}"));
        keep_recovery(&path, 3).unwrap().unwrap();
    }
    // Another document's journals are not touched or listed.
    let other = dir.path().join("q.mfd");
    journal(&other, "other");
    keep_recovery(&other, 3).unwrap();
    std::fs::write(dir.path().join("p.mfd.recover.keptx"), b"?").unwrap();

    let found = find_recoveries(&path).unwrap();
    assert_eq!(names(&found), ["work 12", "work 11", "work 10"]);
    assert_eq!(
        found.iter().map(|r| r.kept).collect::<Vec<_>>(),
        [Some(12), Some(11), Some(10)]
    );
    assert!(found.windows(2).all(|w| w[0].modified >= w[1].modified));

    journal(&path, "live");
    let found = find_recoveries(&path).unwrap();
    assert_eq!(found.len(), 4);
    assert_eq!((found[0].kept, names(&found)[0].as_str()), (None, "live"));
    assert_eq!(find_unsaved_recoveries(dir.path()).unwrap().len(), 5);

    // A retention of zero still keeps the journal being set aside.
    keep_recovery(&path, 0).unwrap();
    assert_eq!(names(&find_recoveries(&path).unwrap()), ["live"]);
}
