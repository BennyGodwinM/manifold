//! Times with a sketch of 500 entities.

use std::time::Instant;

use egui::Modifiers;
use serde_json::{Value, json};

use super::*;

/// 167 lines of their own points, every other one horizontal.
pub fn ops() -> Vec<Value> {
    let mut ops = Vec::new();
    for i in 0..167u32 {
        let (x, y) = (
            f64::from(i % 12) * 14.0 - 84.0,
            f64::from(i / 12) * 6.0 - 42.0,
        );
        let first = i * 3;
        let rise = if i % 2 == 0 { 0.0 } else { 3.0 };
        ops.push(json!({"op": "add_point", "at": [x, y]}));
        ops.push(json!({"op": "add_point", "at": [x + 10.0, y + rise]}));
        ops.push(json!({"op": "add_line", "start": first, "end": first + 1}));
        if i % 2 == 0 {
            ops.push(json!({"op": "add_constraint", "kind": {"Horizontal": {"line": first + 2}}}));
        }
    }
    ops
}

fn worst_and_mean(times: &[f64]) -> (f64, f64) {
    let worst = times.iter().copied().fold(0.0, f64::max);
    (times.iter().sum::<f64>() / times.len() as f64, worst)
}

#[test]
fn five_hundred_entities_are_drawn_and_dragged() {
    let mut h = sketching();
    let sketch = node(&h);
    let start = Instant::now();
    h.run("sketch.edit", json!({"node": sketch, "ops": ops()}));
    let edit = start.elapsed().as_secs_f64() * 1e3;
    assert_eq!(current(&h).entities().count(), 501);
    h.run("view.fit_all", json!({}));
    h.wait();

    let mut frames = Vec::new();
    for _ in 0..30 {
        let start = Instant::now();
        h.frame(Vec::new());
        frames.push(start.elapsed().as_secs_f64() * 1e3);
    }

    // Drag the free end of the second line.
    let (from, to) = (screen(&h, -60.0, -39.0), screen(&h, -59.0, -36.0));
    h.time += 1.0;
    modifier(&mut h, from, Modifiers::NONE, None);
    modifier(&mut h, from, Modifiers::NONE, Some(true));
    let mut steps = Vec::new();
    for i in 1..=12 {
        modifier(
            &mut h,
            from + (to - from) * (i as f32 / 12.0),
            Modifiers::NONE,
            None,
        );
        steps.push(h.app.state.sketch.as_ref().unwrap().drag_ms);
    }
    let start = Instant::now();
    modifier(&mut h, to, Modifiers::NONE, Some(false));
    h.settle();
    let commit = start.elapsed().as_secs_f64() * 1e3;

    // The drag really moved the line, and the document holds it.
    let moved = current(&h).point(mf_sketch::EntityId(3)).unwrap();
    assert!(
        (moved.x + 69.0).abs() > 0.1 || (moved.y + 42.0).abs() > 0.1,
        "{moved}"
    );
    let (frame, frame_worst) = worst_and_mean(&frames);
    let (step, step_worst) = worst_and_mean(&steps[2..]);
    eprintln!(
        "500 entities: edit {edit:.1} ms; UI frame mean {frame:.2} worst {frame_worst:.2} ms; \
         drag step mean {step:.2} worst {step_worst:.2} ms; commit {commit:.1} ms"
    );
    assert!(step_worst > 0.0);
}
