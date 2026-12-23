//! Part Design from end to end: pad, sketch on a face, pocket, formulas and
//! parameters, all through the interface.

use glam::DVec3;

use super::constraints::rectangle;
use super::*;
use crate::pick::View;

fn volume(h: &mut Harness) -> f64 {
    let body = h.id_of("PartBody");
    let args = serde_json::from_value(json!({ "node": body })).unwrap();
    let session = &mut h.app.state.session;
    let report = session.execute("measure.mass_properties", &args).unwrap();
    report.data["volume"].as_f64().unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3, "{a} is not {b}");
}

fn param(h: &Harness, node: &str, name: &str) -> mf_doc::Param {
    let id = mf_doc::NodeId(h.id_of(node));
    let open = h.app.state.session.active().unwrap();
    let found = open.document().node(id).unwrap().params.get(name);
    found.unwrap().clone()
}

fn has(h: &Harness, label: &str) -> bool {
    h.app.state.tree.nodes().any(|n| n.label == label)
}

fn panel_error(h: &Harness) -> Option<String> {
    h.app.state.panel.as_ref().and_then(|p| p.error.clone())
}

/// The screen position of a world point.
fn seen(h: &Harness, p: [f64; 3]) -> Pos2 {
    let area = h.app.viewport_rect.unwrap();
    let view = View::new(h.app.state.view.camera, area);
    view.screen(DVec3::from_array(p)).unwrap()
}

fn top_view(h: &mut Harness) {
    h.run("view.top", json!({}));
    h.run("view.fit_all", json!({}));
    h.wait();
}

/// A part with the finished 60 x 40 rectangle, outside the Sketcher.
fn drawn_rectangle() -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    h.click_on("xy plane");
    h.click_on("Sketch");
    h.wait();
    rectangle(&mut h);
    h.click_on("Exit Workbench");
    h.wait();
    h
}

/// Pads the sketch from the panel.
fn pad(h: &mut Harness, length: &str) {
    h.click_on("Pad");
    if h.app.state.panel.as_ref().unwrap().error.is_some() {
        h.click_on("Sketch.1");
    }
    h.retype("Length", length);
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(h));
}

/// A 40 x 30 x 20 block seen from above.
fn block() -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Box"}));
    h.run(
        "feature.insert",
        json!({"kind": "prim.block", "params": {"dx": 40, "dy": 30, "dz": 20}}),
    );
    top_view(&mut h);
    h
}

fn double_click_row(h: &mut Harness, row: &str) {
    let at = h.find(row);
    assert!(at.is_some(), "no row '{row}'");
    h.double_click(at.unwrap_or_default());
    h.wait();
}

fn new_parameter(h: &mut Harness, name: &str, value: &str) {
    h.click_on("New Parameter");
    h.retype("Name", name);
    h.retype("Value or formula", value);
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    let dialog = h.app.state.knowledge.as_ref();
    assert!(dialog.is_none(), "the parameter is refused");
}

/// Toggles a check box; its label beside it carries the same name.
fn check(h: &mut Harness, name: &str) {
    let update = h.access.as_ref().unwrap();
    let found = update
        .nodes
        .iter()
        .find(|(_, n)| n.role() == egui::accesskit::Role::CheckBox && n.label() == Some(name));
    let bounds = found.and_then(|(_, n)| n.bounds()).expect("a check box");
    let at = Pos2::new(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    h.time += 1.0;
    h.click(at);
}

mod features;
mod flows;
mod knowledge;
mod panels;
mod picking;
mod pictures;
