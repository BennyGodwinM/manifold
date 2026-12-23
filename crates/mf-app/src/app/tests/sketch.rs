//! The Sketcher, driven by pointer and keys.

use egui::{Event, Key, Modifiers, PointerButton};
use mf_math::DVec2;
use mf_sketch::{ConstraintKind, EntityId, Geometry, Sketch};
use serde_json::json;

use super::{Harness, Pos2};
use crate::sketcher::Projector;

mod constraints;
mod design;
mod design_perf;
mod operations;
mod perf;
mod select;
mod snaps;
mod tools;

/// A new part, in the Sketcher on the xy plane, the view arrived.
fn sketching() -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
    h
}

/// The screen position of sketch coordinates.
fn screen(h: &Harness, x: f64, y: f64) -> Pos2 {
    let k = h.app.state.sketch.as_ref().unwrap();
    let area = h.app.viewport_rect.unwrap();
    let projector = Projector::new(h.app.state.view.camera, k.frame, area);
    projector.screen(DVec2::new(x, y)).unwrap()
}

fn tool(h: &mut Harness, id: &str) {
    h.run(&format!("sketch.tool.{id}"), json!({}));
}

/// Moves the pointer and clicks at sketch coordinates.
fn at(h: &mut Harness, x: f64, y: f64) {
    let p = screen(h, x, y);
    h.time += 1.0;
    h.click(p);
}

fn modifier(h: &mut Harness, pos: Pos2, modifiers: Modifiers, pressed: Option<bool>) {
    let mut events = vec![Event::ModifiersChanged(modifiers), Event::PointerMoved(pos)];
    if let Some(pressed) = pressed {
        events.push(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    h.frame(events);
}

/// A click with keys held.
fn click_with(h: &mut Harness, pos: Pos2, modifiers: Modifiers) {
    h.time += 1.0;
    modifier(h, pos, modifiers, None);
    modifier(h, pos, modifiers, Some(true));
    modifier(h, pos, modifiers, Some(false));
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    h.settle();
}

/// Presses at one place, moves, and releases at another.
fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    h.time += 1.0;
    modifier(h, from, Modifiers::NONE, None);
    modifier(h, from, Modifiers::NONE, Some(true));
    for i in 1..=4 {
        modifier(
            h,
            from + (to - from) * (i as f32 / 4.0),
            Modifiers::NONE,
            None,
        );
    }
    modifier(h, to, Modifiers::NONE, Some(false));
    h.settle();
}

/// The sketch as the document stores it.
fn stored(h: &Harness, node: u64) -> Sketch {
    let open = h.app.state.session.active().unwrap();
    let target = open.document().node(mf_doc::NodeId(node)).unwrap();
    match target.params.value("sketch") {
        Some(value) => mf_feat::read_sketch(value).unwrap(),
        None => Sketch::new(),
    }
}

fn node(h: &Harness) -> u64 {
    h.app.state.sketch.as_ref().unwrap().node.0
}

fn current(h: &Harness) -> Sketch {
    stored(h, node(h))
}

fn count(s: &Sketch, pred: impl Fn(&Geometry) -> bool) -> usize {
    s.entities().filter(|(_, e)| pred(&e.geometry)).count()
}

fn points(s: &Sketch) -> usize {
    count(s, |g| matches!(g, Geometry::Point { .. }))
}

fn lines(s: &Sketch) -> usize {
    count(s, |g| matches!(g, Geometry::Line { .. }))
}

fn circles(s: &Sketch) -> usize {
    count(s, |g| matches!(g, Geometry::Circle { .. }))
}

fn arcs(s: &Sketch) -> usize {
    count(s, |g| matches!(g, Geometry::Arc { .. }))
}

/// The names of the constraint kinds, sorted.
fn kinds(s: &Sketch) -> Vec<String> {
    let mut out: Vec<String> = s
        .constraints()
        .map(|(_, c)| {
            let text = format!("{:?}", c.kind);
            text.split([' ', '{']).next().unwrap_or_default().to_owned()
        })
        .collect();
    out.sort();
    out
}

fn has(s: &Sketch, pred: impl Fn(&ConstraintKind) -> bool) -> bool {
    s.constraints().any(|(_, c)| pred(&c.kind))
}

/// Entities of one kind in the order they were made.
fn ids(s: &Sketch, pred: impl Fn(&Geometry) -> bool) -> Vec<EntityId> {
    s.entities()
        .filter(|(_, e)| pred(&e.geometry))
        .map(|(id, _)| id)
        .collect()
}

fn line_ids(s: &Sketch) -> Vec<EntityId> {
    ids(s, |g| matches!(g, Geometry::Line { .. }))
}

fn point_at(s: &Sketch, x: f64, y: f64) -> EntityId {
    let target = DVec2::new(x, y);
    let found = s
        .entities()
        .find(|(id, _)| s.point(*id).is_ok_and(|p| p.distance(target) < 1e-6));
    found.unwrap_or_else(|| panic!("no point at {x} {y}")).0
}

fn undo(h: &mut Harness) {
    h.key(Key::Z, Modifiers::COMMAND);
}

#[test]
fn sketch_rectangle_circle_exit_pad_and_undo() {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    let before = h.app.state.view.camera;
    let workbench = h.app.state.workbench.clone();
    h.click_on("xy plane");
    h.click_on("Sketch");
    h.wait();
    let sketch = node(&h);
    assert_eq!(h.app.state.workbench, "sketcher");
    assert!(h.find("Exit Workbench").is_some());
    assert!(
        h.find("Sketch.1 \u{b7} 0 DOF").is_some(),
        "{:?}",
        h.app.state.prompt
    );
    // Looking straight down on the plane.
    assert!(h.app.state.view.camera.forward().dot(mf_math::DVec3::NEG_Z) > 0.999999);

    h.click_on("Rectangle");
    at(&mut h, -20.0, -16.0);
    at(&mut h, 30.0, 20.0);
    let s = current(&h);
    assert_eq!((lines(&s), points(&s), circles(&s)), (4, 4, 0));
    assert_eq!(
        kinds(&s),
        ["Horizontal", "Horizontal", "Vertical", "Vertical"]
    );
    // Shared corners are the coincidences.
    for l in line_ids(&s) {
        for p in s.entity(l).unwrap().geometry.end_points().unwrap() {
            let users = s
                .entities()
                .filter(|(_, e)| e.geometry.points().contains(&p));
            assert_eq!(users.count(), 2);
        }
    }
    let rectangle = s;

    h.click_on("Circle");
    at(&mut h, 0.0, 0.0);
    at(&mut h, 10.0, 0.0);
    let s = current(&h);
    assert_eq!((lines(&s), points(&s), circles(&s)), (4, 5, 1));
    let both = s;

    h.click_on("Exit Workbench");
    h.wait();
    assert!(h.app.state.sketch.is_none());
    assert_eq!(h.app.state.workbench, workbench);
    assert!(
        h.app
            .state
            .view
            .camera
            .orientation
            .abs_diff_eq(before.orientation, 1e-9)
    );

    h.run(
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": sketch, "length": 20}}),
    );
    let body = h
        .app
        .state
        .session
        .active()
        .unwrap()
        .document()
        .node(mf_doc::NodeId(sketch));
    assert!(body.is_some());
    let pad = h.id_of("Pad.1");
    let args = serde_json::from_value(json!({"node": pad})).unwrap();
    let report = h
        .app
        .state
        .session
        .execute("measure.mass_properties", &args)
        .unwrap();
    let volume = report.data["volume"].as_f64().unwrap();
    let expected = (50.0 * 36.0 - std::f64::consts::PI * 100.0) * 20.0;
    assert!(
        (volume - expected).abs() < 1e-3 * expected,
        "{volume} {expected}"
    );

    undo(&mut h);
    assert!(h.app.state.tree.nodes().all(|n| n.label != "Pad.1"));
    assert_eq!(stored(&h, sketch), both);
    undo(&mut h);
    assert_eq!(stored(&h, sketch), rectangle);
    undo(&mut h);
    assert_eq!(stored(&h, sketch), Sketch::new());
    undo(&mut h);
    assert!(h.app.state.tree.nodes().all(|n| n.label != "Sketch.1"));
}

#[test]
fn double_click_edits_and_undoing_the_sketch_leaves_the_workbench() {
    let mut h = sketching();
    h.key(Key::E, Modifiers::COMMAND);
    h.wait();
    assert!(h.app.state.sketch.is_none());
    let row = h.find("Sketch.1").unwrap();
    h.double_click(row);
    h.wait();
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
    undo(&mut h);
    h.wait();
    assert!(h.app.state.sketch.is_none());
    assert_ne!(h.app.state.workbench, "sketcher");
}

#[test]
fn the_sketch_command_alone_asks_for_a_support() {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    h.run("part.sketch", json!({}));
    assert!(h.app.state.sketch_pick);
    h.click_on("yz plane");
    h.wait();
    let k = h.app.state.sketch.as_ref().unwrap();
    assert!(k.frame.z.x.abs() > 0.999999);
}

#[test]
fn a_planar_face_picked_in_the_view_supports_a_sketch() {
    let Some(mut h) = Harness::rendering() else {
        return;
    };
    h.run("doc.new_part", json!({"name": "Box"}));
    h.run(
        "feature.insert",
        json!({"kind": "prim.block", "params": {"dx": 40, "dy": 40, "dz": 20}}),
    );
    h.run("view.top", json!({}));
    h.run("view.fit_all", json!({}));
    h.wait();
    h.run("part.sketch", json!({}));
    let centre = h.app.viewport_rect.unwrap().center();
    h.click(centre);
    h.wait();
    let k = h.app.state.sketch.as_ref().expect("a sketch on the face");
    assert!(
        (k.frame.origin.z - 20.0).abs() < 1e-6,
        "{:?}",
        k.frame.origin
    );
}

#[test]
fn escape_cancels_a_tool_without_a_trace() {
    let mut h = sketching();
    let revision = |h: &Harness| h.app.state.session.active().unwrap().document().revision();
    let before = (revision(&h), current(&h));
    for (id, clicks) in [
        ("line", 1),
        ("rectangle", 1),
        ("centred_rectangle", 1),
        ("circle", 1),
        ("circle3", 2),
        ("arc", 2),
        ("arc3", 2),
        ("ellipse", 2),
        ("spline", 3),
    ] {
        tool(&mut h, id);
        for i in 0..clicks {
            let x = f64::from(i) * 12.0;
            at(&mut h, x, x * x / 24.0);
        }
        assert!(h.app.state.sketch.as_ref().unwrap().tool.is_some(), "{id}");
        h.key(Key::Escape, Modifiers::NONE);
        assert!(h.app.state.sketch.as_ref().unwrap().tool.is_none(), "{id}");
        assert_eq!((revision(&h), current(&h)), before, "{id}");
    }
    // Nothing of it is on the undo stack: one undo removes the sketch itself.
    undo(&mut h);
    h.wait();
    assert!(h.app.state.tree.nodes().all(|n| n.label != "Sketch.1"));
}

#[test]
fn edit_in_the_context_menu_enters_the_sketch() {
    let mut h = sketching();
    h.run("sketch.exit", json!({}));
    h.wait();
    let row = h.find("Sketch.1").unwrap();
    for pressed in [true, false] {
        h.frame(vec![
            Event::PointerMoved(row),
            Event::PointerButton {
                pos: row,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    h.settle();
    h.click_on("Edit");
    h.wait();
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
}
