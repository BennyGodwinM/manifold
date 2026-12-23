//! The same script gives the same file with any number of threads.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use serde_json::json;

fn script(path: &std::path::Path, threads: usize) -> Vec<u8> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        let mut s = session();
        all_primitives(&mut s);
        let block = node(&s, "Block.1");
        run(
            &mut s,
            "feature.set_param",
            json!({"node": block, "name": "dx", "value": 13}),
        );
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.redo", json!({}));
        run(
            &mut s,
            "doc.save_as",
            json!({"path": path.to_str().unwrap()}),
        );
        std::fs::read(path).unwrap()
    })
}

fn stress(path: &std::path::Path, threads: usize) -> Vec<u8> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        let mut s = session();
        run(
            &mut s,
            "debug.stress_product",
            json!({"shapes": 12, "instances": 200}),
        );
        run(
            &mut s,
            "doc.save_as",
            json!({"path": path.to_str().unwrap()}),
        );
        std::fs::read(path).unwrap()
    })
}

#[test]
fn saved_files_are_byte_identical_for_one_and_eight_threads() {
    let dir = tempfile::tempdir().unwrap();
    let one = script(&dir.path().join("a.mfd"), 1);
    assert_eq!(one, script(&dir.path().join("b.mfd"), 8));
    let one = stress(&dir.path().join("c.mfd"), 1);
    assert_eq!(one, stress(&dir.path().join("d.mfd"), 8));
}
