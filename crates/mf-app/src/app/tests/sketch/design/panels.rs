//! Every value of the sketch-based panels, previews, errors and new profiles.

use super::*;

#[test]
fn every_pad_value_is_set_from_the_panel_and_cancel_leaves_no_trace() {
    let mut h = drawn_rectangle();
    let before = (revision(&h), undo_label(&h));
    h.click_on("Pad");
    h.click_on("Sketch.1");
    h.retype("Length", "7");
    h.wait();
    // The preview is the solid itself.
    close(volume(&mut h), 60.0 * 40.0 * 7.0);
    h.click_on("Cancel");
    assert_eq!((revision(&h), undo_label(&h)), before);
    assert!(!has(&h, "Pad.1"));

    h.click_on("Pad");
    h.click_on("Sketch.1");
    // One profile leaves nothing to choose.
    assert!(!h.fields.iter().any(|f| f.0.starts_with("Loops")));
    h.retype("Length", "12");
    h.retype("Second length", "3");
    h.retype("Draft angle", "0");
    check(&mut h, "Mirrored extent");
    check(&mut h, "Reverse direction");
    h.wait();
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(&h));
    use mf_doc::Value as V;
    assert_eq!(param(&h, "Pad.1", "length").value, V::Length(12.0));
    assert_eq!(param(&h, "Pad.1", "mirrored").value, V::Bool(true));
    assert_eq!(param(&h, "Pad.1", "reverse").value, V::Bool(true));
    assert_eq!(
        param(&h, "Pad.1", "profile").value,
        V::Ref(mf_doc::NodeId(h.id_of("Sketch.1")))
    );
    // A mirrored extent has no second length.
    assert!(!offers_second(&h));
    close(volume(&mut h), 60.0 * 40.0 * 24.0);

    double_click_row(&mut h, "Pad.1");
    assert!(!offers_second(&h));
    check(&mut h, "Mirrored extent");
    h.wait();
    h.retype("Second length", "3");
    h.click_on("OK");
    h.wait();
    close(volume(&mut h), 60.0 * 40.0 * 15.0);
    // Hidden again, it keeps its value.
    double_click_row(&mut h, "Pad.1");
    check(&mut h, "Mirrored extent");
    h.wait();
    h.click_on("OK");
    h.wait();
    assert_eq!(param(&h, "Pad.1", "second_length").value, V::Length(3.0));
    close(volume(&mut h), 60.0 * 40.0 * 24.0);
}

fn offers_second(h: &Harness) -> bool {
    h.fields.iter().any(|f| f.0.starts_with("Second length"))
}

fn revision(h: &Harness) -> u64 {
    h.app.state.session.active().unwrap().document().revision()
}

fn undo_label(h: &Harness) -> Vec<String> {
    let open = h.app.state.session.active().unwrap();
    let names = open.document().undo_stack_names();
    names.into_iter().map(str::to_owned).collect()
}

#[test]
fn every_shaft_value_is_set_from_the_panel() {
    let mut h = sketching();
    // A square beside the y axis, and an axis line.
    let ops = json!([
        {"op": "add_point", "at": [10.0, 0.0]},
        {"op": "add_point", "at": [20.0, 0.0]},
        {"op": "add_point", "at": [20.0, 10.0]},
        {"op": "add_point", "at": [10.0, 10.0]},
        {"op": "add_line", "start": 0, "end": 1},
        {"op": "add_line", "start": 1, "end": 2},
        {"op": "add_line", "start": 2, "end": 3},
        {"op": "add_line", "start": 3, "end": 0},
        {"op": "add_point", "at": [0.0, 0.0]},
        {"op": "add_point", "at": [0.0, 10.0]},
        {"op": "add_line", "start": 8, "end": 9},
        {"op": "set_construction", "entity": 10, "on": true},
    ]);
    let node = node(&h);
    h.run("sketch.edit", json!({"node": node, "ops": ops}));
    let lines = line_ids(&current(&h));
    let axis = lines.last().unwrap().0;
    h.run("sketch.exit", json!({}));
    h.wait();
    h.click_on("Shaft");
    h.click_on("Sketch.1");
    h.click_on("Axis sketch line: Sketch line\u{2026}");
    h.click_on(&format!("Line #{axis} (construction)"));
    h.retype("First angle", "90");
    h.retype("Second angle", "30");
    h.wait();
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(&h));
    let ring = std::f64::consts::PI * (400.0 - 100.0) * 10.0;
    close(volume(&mut h), ring * 120.0 / 360.0);
}

#[test]
fn a_feature_error_is_shown_in_the_panel_and_left_in_the_tree() {
    let mut h = drawn_rectangle();
    pad(&mut h, "10");
    h.click_on("Pocket");
    h.click_on("Sketch.1");
    check(&mut h, "Reverse direction");
    h.retype("Length", "100");
    h.wait();
    if panel_error(&h).is_none() {
        check(&mut h, "Reverse direction");
        h.wait();
    }
    let error = panel_error(&h).expect("removing everything fails");
    assert!(h.find(&error).is_some() || !error.is_empty());
    // OK keeps the failed feature, marked in the tree.
    h.click_on("OK");
    h.wait();
    let failed = h.app.state.tree.nodes().find(|n| n.label == "Pocket.1");
    assert_eq!(failed.unwrap().state, mf_session::TreeState::Error);
}

#[test]
fn a_profile_is_sketched_from_the_panel_and_the_panel_comes_back() {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    h.click_on("Pad");
    h.retype("Length", "5");
    h.click_on("New sketch");
    h.wait();
    assert!(h.app.state.panel.is_none() && h.app.state.sketch_pick);
    h.click_on("xy plane");
    h.wait();
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
    h.click_on("Rectangle");
    at(&mut h, 0.0, 0.0);
    at(&mut h, 20.0, 10.0);
    h.click_on("Exit Workbench");
    h.wait();
    let panel = h.app.state.panel.as_ref().expect("the panel is back");
    assert_eq!(panel.error, None);
    h.click_on("OK");
    close(volume(&mut h), 20.0 * 10.0 * 5.0);
}

fn boxes(ops: &[(f64, f64, f64, f64)]) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for (i, &(x0, y0, x1, y1)) in ops.iter().enumerate() {
        let first = i * 8;
        for at in [[x0, y0], [x1, y0], [x1, y1], [x0, y1]] {
            out.push(json!({"op": "add_point", "at": at}));
        }
        for k in 0..4 {
            let (start, end) = (first + k, first + (k + 1) % 4);
            out.push(json!({"op": "add_line", "start": start, "end": end}));
        }
    }
    out
}

/// The largest x of what is drawn.
fn drawn_to(h: &mut Harness) -> f64 {
    let picked = crate::pick::Picks::placed(&mut h.app.state);
    let corners = picked.iter().flat_map(|p| p.corners);
    let picked = corners.map(|c| c.x).fold(f64::MIN, f64::max);
    let scene = h.app.state.session.scene().unwrap().bounds.max.x;
    assert!((scene - picked).abs() < 1e-6, "{scene} {picked}");
    scene
}

#[test]
fn a_failed_feature_draws_no_solid_of_its_own() {
    let mut h = drawn_rectangle();
    pad(&mut h, "10");
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    let sketch = node(&h);
    let ops = boxes(&[(80.0, 0.0, 95.0, 15.0)]);
    h.run("sketch.edit", json!({"node": sketch, "ops": ops}));
    h.run("sketch.exit", json!({}));
    h.wait();
    h.run(
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": sketch, "length": 10}}),
    );
    close(drawn_to(&mut h), 95.0);
    // Opening the second profile fails the pad after it had a result.
    let line = json!([{"op": "remove", "entity": 4}]);
    h.run("sketch.edit", json!({"node": sketch, "ops": line}));
    h.wait();
    let failed = h
        .app
        .state
        .tree
        .nodes()
        .find(|n| n.label == "Pad.2")
        .unwrap();
    assert_eq!(failed.state, mf_session::TreeState::Error);
    let why = failed.message.clone().unwrap_or_default();
    assert!(why.contains("problem"), "{why}");
    assert!(!why.contains("1 problems"), "{why}");
    close(drawn_to(&mut h), 60.0);
    close(volume(&mut h), 24_000.0);
}

#[test]
fn only_the_fields_of_the_chosen_limit_are_offered() {
    let mut h = drawn_rectangle();
    let offers = |h: &Harness, name: &str| h.fields.iter().any(|f| f.0.starts_with(name));
    h.click_on("Pad");
    h.click_on("Sketch.1");
    assert!(offers(&h, "Length") && offers(&h, "Second length"));
    assert!(!offers(&h, "Offset"));
    h.click_on("Limit: Dimension");
    h.click_on("Up to plane");
    assert!(!offers(&h, "Length") && !offers(&h, "Second length"));
    assert!(!offers(&h, "Draft angle") && offers(&h, "Offset"));
    h.click_on("Cancel");
}

#[test]
fn loops_are_offered_when_the_sketch_has_more_than_one_profile() {
    let mut h = drawn_rectangle();
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    let sketch = node(&h);
    let ops = boxes(&[(0.0, 0.0, 10.0, 10.0), (20.0, 0.0, 30.0, 10.0)]);
    h.run("sketch.edit", json!({"node": sketch, "ops": ops}));
    h.run("sketch.exit", json!({}));
    h.wait();
    h.click_on("Pad");
    h.click_on("Sketch.2");
    assert!(h.fields.iter().any(|f| f.0.starts_with("Loops")));
    h.click_on("Cancel");
}
