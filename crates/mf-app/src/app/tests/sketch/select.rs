//! Selection, deletion and dragging.

use egui::{Key, Modifiers};
use mf_math::DVec2;
use mf_sketch::{EntityId, Geometry};
use serde_json::json;

use super::*;
use crate::sketcher::State;

/// A rectangle from (-20,-16) to (30,20) with a circle of radius 10 inside.
fn drawn() -> Harness {
    let mut h = sketching();
    tool(&mut h, "rectangle");
    at(&mut h, -20.0, -16.0);
    at(&mut h, 30.0, 20.0);
    tool(&mut h, "circle");
    at(&mut h, 0.0, 0.0);
    at(&mut h, 10.0, 0.0);
    h
}

fn selected(h: &Harness) -> Vec<EntityId> {
    let k = h.app.state.sketch.as_ref().unwrap();
    k.selection.iter().copied().collect()
}

fn box_drag(h: &mut Harness, from: [f64; 2], to: [f64; 2]) -> (usize, usize, usize) {
    let (a, b) = (screen(h, from[0], from[1]), screen(h, to[0], to[1]));
    drag(h, a, b);
    let s = current(h);
    let mut found = (0, 0, 0);
    for id in selected(h) {
        match s.entity(id).unwrap().geometry {
            Geometry::Point { .. } => found.0 += 1,
            Geometry::Line { .. } => found.1 += 1,
            _ => found.2 += 1,
        }
    }
    found
}

#[test]
fn a_rectangle_takes_what_is_inside_one_way_and_what_it_crosses_the_other() {
    let mut h = drawn();
    let revision = h.app.state.session.active().unwrap().document().revision();
    // Left to right: the left side, its two corners, the circle and centre.
    assert_eq!(box_drag(&mut h, [-30.0, -28.0], [16.0, 30.0]), (3, 1, 1));
    // Right to left: also the top and bottom, which it crosses.
    assert_eq!(box_drag(&mut h, [16.0, 30.0], [-30.0, -28.0]), (3, 3, 1));
    let now = h.app.state.session.active().unwrap().document().revision();
    assert_eq!(now, revision);
}

#[test]
fn click_and_ctrl_click_select_and_the_pointer_highlights() {
    let mut h = drawn();
    let s = current(&h);
    let left = screen(&h, -20.0, 2.0);
    let ring = screen(&h, 0.0, 10.0);
    h.frame(vec![egui::Event::PointerMoved(left)]);
    h.settle();
    let hovered = h.app.state.sketch.as_ref().unwrap().hover.unwrap();
    assert!(matches!(
        s.entity(hovered).unwrap().geometry,
        Geometry::Line { .. }
    ));
    h.click(left);
    assert_eq!(selected(&h), [hovered]);
    click_with(&mut h, ring, Modifiers::COMMAND);
    assert_eq!(selected(&h).len(), 2);
    click_with(&mut h, ring, Modifiers::COMMAND);
    assert_eq!(selected(&h), [hovered]);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(selected(&h).is_empty());
}

#[test]
fn delete_removes_the_selection_with_its_constraints_and_orphans() {
    let mut h = drawn();
    let left = screen(&h, -20.0, 2.0);
    h.click(left);
    h.key(Key::Delete, Modifiers::NONE);
    let s = current(&h);
    // Its corners belong to the neighbours, so they stay.
    assert_eq!((lines(&s), points(&s), circles(&s)), (3, 5, 1));
    // With the one that holds the circle's centre on the origin.
    assert_eq!(s.constraints().count(), 4);
    let ring = screen(&h, 0.0, 10.0);
    h.click(ring);
    h.key(Key::Delete, Modifiers::NONE);
    let s = current(&h);
    assert_eq!((points(&s), circles(&s)), (4, 0));
    // One undo step each, and the sketch node is never what Delete takes.
    undo(&mut h);
    assert_eq!(circles(&current(&h)), 1);
    h.key(Key::Delete, Modifiers::NONE);
    assert!(h.app.state.sketch.is_some());
}

#[test]
fn dragging_a_free_end_moves_it_and_keeps_the_constraints() {
    let mut h = sketching();
    tool(&mut h, "line");
    at(&mut h, 10.0, 4.0);
    at(&mut h, 40.0, 4.0);
    let s = current(&h);
    let end = point_at(&s, 40.0, 4.0);
    let start = point_at(&s, 10.0, 4.0);
    let (a, b) = (screen(&h, 40.0, 4.0), screen(&h, 50.0, 20.0));
    drag(&mut h, a, b);
    let s = current(&h);
    let (p, q) = (s.point(start).unwrap(), s.point(end).unwrap());
    assert!(q.distance(DVec2::new(50.0, 20.0)) < 1e-3, "{q}");
    assert!((p.y - q.y).abs() < 1e-9, "{p} {q}");
    let dragged = s;
    undo(&mut h);
    assert_ne!(current(&h), dragged);
    point_at(&current(&h), 40.0, 4.0);
}

#[test]
fn dragging_a_line_moves_both_ends() {
    let mut h = sketching();
    tool(&mut h, "line");
    at(&mut h, -20.0, -10.0);
    at(&mut h, 10.0, 8.0);
    let (a, b) = (screen(&h, -5.0, -1.0), screen(&h, 5.0, 19.0));
    drag(&mut h, a, b);
    let s = current(&h);
    let line = line_ids(&s)[0];
    let ends = s.entity(line).unwrap().geometry.end_points().unwrap();
    let (p, q) = (s.point(ends[0]).unwrap(), s.point(ends[1]).unwrap());
    assert!(p.distance(DVec2::new(-10.0, 10.0)) < 1e-2, "{p}");
    assert!(q.distance(DVec2::new(20.0, 28.0)) < 1e-2, "{q}");
}

#[test]
fn a_fully_constrained_sketch_does_not_move_and_is_green() {
    let mut h = sketching();
    let sketch = node(&h);
    h.run(
        "sketch.edit",
        json!({"node": sketch, "ops": [
            {"op": "add_point", "at": [-20.0, -10.0]},
            {"op": "add_point", "at": [20.0, 6.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_constraint", "kind": {"Fix": {"entity": 0, "values": [-20.0, -10.0]}}},
            {"op": "add_constraint", "kind": {"Fix": {"entity": 1, "values": [20.0, 6.0]}}},
        ]}),
    );
    let before = current(&h);
    let revision = h.app.state.session.active().unwrap().document().revision();
    let model = &h.app.state.sketch.as_ref().unwrap().model;
    assert_eq!(model.dof, 0);
    assert!(
        before
            .entities()
            .all(|(id, _)| model.state(id) == State::Fixed)
    );
    let (a, b) = (screen(&h, 20.0, 6.0), screen(&h, 36.0, 30.0));
    drag(&mut h, a, b);
    assert_eq!(current(&h), before);
    let now = h.app.state.session.active().unwrap().document().revision();
    assert_eq!(now, revision);
}

#[test]
fn over_constrained_geometry_is_marked() {
    let mut h = sketching();
    let sketch = node(&h);
    h.run(
        "sketch.edit",
        json!({"node": sketch, "ops": [
            {"op": "add_point", "at": [-20.0, 0.0]},
            {"op": "add_point", "at": [20.0, 0.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_constraint", "kind": {"Length": {"line": 2, "value": 40.0}}},
            {"op": "add_constraint", "kind": {"Distance": {"a": 0, "b": 1, "value": 40.0}}},
        ]}),
    );
    let model = &h.app.state.sketch.as_ref().unwrap().model;
    assert_eq!(model.state(EntityId(2)), State::Over);
}
