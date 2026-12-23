//! Times a product of 10,000 instances of 100 shapes.
//! `cargo run -p mf-session --release --example stress`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use mf_session::{Session, SessionError};
use serde_json::json;

fn time<T>(label: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let out = f();
    let taken = start.elapsed();
    println!("{label:<44} {:>10.2} ms", taken.as_secs_f64() * 1e3);
    (out, taken)
}

fn main() -> Result<(), SessionError> {
    let path = std::env::temp_dir().join(format!("mf-stress-{}.mfd", std::process::id()));
    let p = path.to_string_lossy().into_owned();

    let mut s = Session::default();
    let (built, _) = time("build 100 shapes, 10,000 instances", || {
        s.execute_json("debug.stress_product", &json!({}))
    });
    assert!(built?.errors.is_empty());
    time("save", || {
        s.execute_json("doc.save_as", &json!({ "path": p }))
    })
    .0?;
    let size = std::fs::metadata(&path)?.len();

    let mut s = Session::default();
    // `doc.open` also flattens the product into the scene.
    let (opened, open) = time("open from display cache (with scene)", || {
        s.execute_json("doc.open", &json!({ "path": p }))
    });
    let opened = opened?;
    let (scene, first) = time("first scene()", || s.scene());
    let scene = scene?;
    assert_eq!((scene.instances.len(), scene.shapes.len()), (10_000, 100));
    assert_eq!(s.features().evaluation_count(), 0);
    assert_eq!(opened.data["rebuilt"], json!(false));

    let node = scene.instances[5000].node;
    let mut moved = scene.instances[5000].transform;
    moved[14] += 100.0;
    let (edit, _) = time("one-instance placement edit", || {
        s.execute_json(
            "feature.set_param",
            &json!({ "node": node.0, "name": "placement", "value": moved }),
        )
    });
    edit?;
    let (delta, delta_time) = time("one-instance scene_delta", || s.scene_delta(scene.revision));
    assert_eq!(delta?.changed.len(), 1);
    time("design mode (first non-placement edit)", || {
        s.ensure_design_mode()
    })
    .0?;
    let revision = s.scene()?.revision;
    let (hide, _) = time("hide one instance (design mode)", || {
        s.execute_json(
            "node.set_visible",
            &json!({ "node": node.0, "visible": false }),
        )
    });
    hide?;
    let (delta, _) = time("scene_delta after hide", || s.scene_delta(revision));
    assert_eq!(delta?.changed.len(), 1);
    time("undo (full recompute)", || {
        s.execute_json("edit.undo", &json!({}))
    })
    .0?;
    time("scene_delta after undo", || s.scene_delta(revision)).0?;
    time("tree()", || s.tree()).0?;

    println!("file size {:.2} MiB", size as f64 / (1024.0 * 1024.0));
    std::fs::remove_file(&path)?;
    let budgets = [
        ("open", open, Duration::from_secs(2)),
        ("first scene", first, Duration::from_millis(200)),
        ("delta", delta_time, Duration::from_millis(5)),
    ];
    for (name, taken, budget) in budgets {
        let verdict = if taken <= budget { "ok" } else { "MISSED" };
        println!("budget {name}: {taken:?} of {budget:?} {verdict}");
    }
    Ok(())
}
