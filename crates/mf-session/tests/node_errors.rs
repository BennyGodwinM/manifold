//! The error of a node is stored with the key and arguments of its message, so
//! that a file read back keeps the code and words it in the reader's table.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::*;
use mf_doc::container::{Codec, Container, Section};
use mf_session::{Mode, Session};
use serde_json::{Value, json};

const GOLDEN: &str = "v3_node_errors.mfd";

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(GOLDEN)
}

/// A pad with a fillet that is too large and a chamfer behind it.
fn failing_part() -> Session {
    let mut s = session();
    run(&mut s, "doc.new_part", json!({ "name": "P" }));
    let sketch = run(&mut s, "sketch.create", json!({ "support": 2 }))
        .node
        .unwrap()
        .0;
    let mut ops: Vec<Value> = [[0, 0], [20, 0], [20, 10], [0, 10]]
        .iter()
        .map(|p| json!({ "op": "add_point", "at": p }))
        .collect();
    ops.extend((0..4).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % 4 })));
    run(&mut s, "sketch.edit", json!({ "node": sketch, "ops": ops }));
    let pad = insert(
        &mut s,
        "part.pad",
        json!({ "profile": sketch, "length": 10 }),
    );
    let pad = pad.node.unwrap().0;
    let edge = |a: u64, b: u64| {
        json!([{ "node": pad, "edge": { "faces": [
            { "role": "side", "element": a }, { "role": "side", "element": b } ] } }])
    };
    insert(
        &mut s,
        "part.fillet",
        json!({ "edges": edge(4, 5), "radius": 200 }),
    );
    insert(
        &mut s,
        "part.chamfer",
        json!({ "edges": edge(5, 6), "distance": 1 }),
    );
    s
}

/// `(node name, code, text)` of every node in error.
fn errors(s: &mut Session) -> Vec<(String, String, String)> {
    let report = run(s, "select.clear", json!({}));
    report
        .errors
        .into_iter()
        .map(|e| (e.name, e.code, e.message))
        .collect()
}

fn open(path: &Path) -> Session {
    let mut s = session();
    s.open(path).unwrap();
    assert_eq!(s.active().unwrap().mode(), Mode::Lightweight);
    s
}

fn save_as(s: &mut Session, path: &Path) -> Vec<u8> {
    run(s, "doc.save_as", json!({ "path": path }));
    std::fs::read(path).unwrap()
}

/// A copy of the golden file with its tree changed by `edit`.
fn edited(dir: &Path, edit: impl FnOnce(&mut Value)) -> PathBuf {
    let mut c = Container::from_bytes(&std::fs::read(golden()).unwrap()).unwrap();
    for section in &mut c.sections {
        if &section.tag() == b"TREE" {
            let mut tree = serde_json::from_slice(&section.data().unwrap()).unwrap();
            edit(&mut tree);
            *section = Section::new(*b"TREE", Codec::Lz4, &serde_json::to_vec(&tree).unwrap());
            break;
        }
    }
    let path = dir.join("edited.mfd");
    std::fs::write(&path, c.to_bytes().unwrap()).unwrap();
    path
}

const FILLET: &str = "Edge Fillet.1: the fillet of radius 200 mm cannot be built: ";

#[test]
fn stored_errors_keep_their_codes_and_words() {
    let before = std::fs::read(golden()).unwrap();
    let mut s = open(&golden());
    assert_eq!(s.features().evaluation_count(), 0);
    let shown = errors(&mut s);
    assert_eq!(shown.len(), 3, "{shown:?}");
    let by = |name: &str| shown.iter().find(|e| e.0 == name).unwrap();
    let fillet = by("Edge Fillet.1");
    assert_eq!(fillet.1, "feat.kernel.invalid_input");
    assert!(fillet.2.starts_with(FILLET), "{}", fillet.2);
    let chamfer = by("Chamfer.1");
    assert_eq!(chamfer.1, "doc.blocked.failed");
    assert_eq!(chamfer.2, "depends on failed node 'Edge Fillet.1'");
    assert_eq!(by("PartBody").1, "doc.blocked.failed");
    assert_eq!(std::fs::read(golden()).unwrap(), before);
}

#[test]
fn saving_what_was_loaded_gives_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = failing_part();
    let want = errors(&mut s);
    save_as(&mut s, &dir.path().join("a.mfd"));
    let b = save_as(
        &mut open(&dir.path().join("a.mfd")),
        &dir.path().join("b.mfd"),
    );
    let mut again = open(&dir.path().join("b.mfd"));
    assert_eq!(errors(&mut again), want);
    let c = save_as(&mut again, &dir.path().join("c.mfd"));
    assert_eq!(b, c);
}

#[test]
fn a_renamed_node_is_named_as_it_is_now() {
    let dir = tempfile::tempdir().unwrap();
    let path = edited(dir.path(), |tree| {
        for node in tree["nodes"].as_array_mut().unwrap() {
            if node["name"] == "Edge Fillet.1" {
                node["name"] = json!("Rounding");
            }
        }
    });
    let shown = errors(&mut open(&path));
    let chamfer = shown.iter().find(|e| e.0 == "Chamfer.1").unwrap();
    assert_eq!(chamfer.2, "depends on failed node 'Rounding'");
}

#[test]
fn a_key_the_table_lacks_shows_the_stored_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = edited(dir.path(), |tree| {
        for record in tree["messages"].as_object_mut().unwrap().values_mut() {
            record["key"] = json!("later.build");
        }
    });
    let shown = errors(&mut open(&path));
    let chamfer = shown.iter().find(|e| e.0 == "Chamfer.1").unwrap();
    assert_eq!(chamfer.1, "later.build");
    assert_eq!(chamfer.2, "depends on failed node 'Edge Fillet.1'");
}

/// Files written before the record existed behave as they did.
#[test]
fn a_text_without_a_record_has_the_general_code() {
    let dir = tempfile::tempdir().unwrap();
    let path = edited(dir.path(), |tree| {
        tree.as_object_mut().unwrap().remove("messages");
    });
    let shown = errors(&mut open(&path));
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert!(shown.iter().all(|e| e.1 == "node.error"), "{shown:?}");
}
