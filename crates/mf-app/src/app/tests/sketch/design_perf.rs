//! The cost of picking a face, edge or vertex on a heavy part.

use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::pick::{Filter, Picks, View};

/// A 200 x 200 plate with 10 x 10 round holes, as sketch operations.
fn plate() -> Vec<Value> {
    let mut ops = Vec::new();
    for (x, y) in [(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)] {
        ops.push(json!({"op": "add_point", "at": [x, y]}));
    }
    for i in 0..4 {
        ops.push(json!({"op": "add_line", "start": i, "end": (i + 1) % 4}));
    }
    for i in 0..100 {
        let at = [
            f64::from(i % 10) * 20.0 + 10.0,
            f64::from(i / 10) * 20.0 + 10.0,
        ];
        ops.push(json!({"op": "add_point", "at": at}));
        ops.push(json!({"op": "add_circle", "center": 8 + 2 * i, "radius": 6.0}));
    }
    ops
}

#[test]
fn picking_a_plate_with_a_hundred_holes_stays_within_a_frame() {
    let mut h = sketching();
    let sketch = node(&h);
    h.run("sketch.edit", json!({"node": sketch, "ops": plate()}));
    h.run("sketch.exit", json!({}));
    h.run(
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": sketch, "length": 10}}),
    );
    h.run("view.iso", json!({}));
    h.run("view.fit_all", json!({}));
    h.wait();
    let area = h.app.viewport_rect.unwrap();
    let view = View::new(h.app.state.view.camera, area);
    let filter = Filter::of(&h.app.state);

    // What the rebuild of the scene pays so that the first hover need not.
    let placed = Picks::placed(&mut h.app.state);
    let mut cold = crate::pick::Cache::default();
    let start = Instant::now();
    cold.get(&placed[0]).unwrap();
    let rebuild = start.elapsed().as_secs_f64() * 1e3;
    crate::pick::at(&mut h.app.state, &view, area.center(), filter);
    let first = h.app.state.picks.last_pick_ms;

    let mut times = Vec::new();
    let mut found = 0;
    for i in 0..20u16 {
        for j in 0..10u16 {
            let share = egui::vec2(f32::from(i) / 20.0, f32::from(j) / 10.0);
            let pos = area.center() + (share - egui::vec2(0.5, 0.5)) * area.size() * 0.35;
            found += usize::from(crate::pick::at(&mut h.app.state, &view, pos, filter).is_some());
            times.push(h.app.state.picks.last_pick_ms);
        }
    }
    times.sort_by(f64::total_cmp);
    let (median, worst) = (times[times.len() / 2], times[times.len() - 1]);
    let faces = crate::pick::all(&mut h.app.state, filter).len();
    println!(
        "{faces} elements, {found} of 200 hits: tessellated at rebuild {rebuild:.1} ms, first {first:.3} ms, \
         median {median:.3} ms, worst {worst:.3} ms"
    );
    assert!(found > 20);
    // A frame at 60 Hz; unoptimised builds are several times slower.
    let budget = if cfg!(debug_assertions) { 100.0 } else { 16.0 };
    assert!(worst < budget, "{worst} ms");
}
