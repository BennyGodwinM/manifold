//! Deleting what others use asks what to do with them; products offer no
//! picking of faces, edges and vertices.

use serde_json::json;

use super::*;
use crate::layout::dialogs::Confirm;

/// A part with a sketch and a pad that uses it.
fn padded() -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({ "name": "Uses" }));
    h.run("sketch.create", json!({ "support": 2 }));
    let sketch = h.id_of("Sketch.1");
    let corners = [[0, 0], [40, 0], [40, 30], [0, 30]];
    let points = corners
        .iter()
        .map(|at| json!({ "op": "add_point", "at": at }));
    let lines = (0..4).map(|i| json!({ "op": "add_line", "start": i, "end": (i + 1) % 4 }));
    let ops: Vec<serde_json::Value> = points.chain(lines).collect();
    h.run("sketch.edit", json!({ "node": sketch, "ops": ops }));
    if h.app.state.sketch.is_some() {
        h.run("sketch.exit", json!({}));
    }
    h.run(
        "feature.insert",
        json!({ "kind": "part.pad", "params": { "profile": sketch, "length": 20 } }),
    );
    h.wait();
    h
}

fn has(h: &Harness, name: &str) -> bool {
    let open = h.app.state.session.active().unwrap();
    open.document().nodes().any(|n| n.name == name)
}

fn delete_sketch(h: &mut Harness) {
    let sketch = h.id_of("Sketch.1");
    h.run("select.set", json!({ "nodes": [sketch] }));
    h.key(Key::Delete, Modifiers::NONE);
    h.wait();
}

#[test]
fn deleting_what_is_used_lists_the_dependents_and_offers_three_choices() {
    let mut h = padded();
    delete_sketch(&mut h);
    assert!(matches!(
        h.app.state.confirm,
        Some(Confirm::DeleteDependents { .. })
    ));
    assert!(h.find("• Pad.1").is_some(), "the dependent is listed");
    for button in ["Delete All", "Keep Dependents", "Cancel"] {
        assert!(h.find(button).is_some(), "{button}");
    }
    h.click_on("Cancel");
    assert!(has(&h, "Sketch.1") && h.app.state.confirm.is_none());

    delete_sketch(&mut h);
    h.click_on("Keep Dependents");
    assert!(!has(&h, "Sketch.1") && has(&h, "Pad.1"));
    let pad = mf_doc::NodeId(h.id_of("Pad.1"));
    let open = h.app.state.session.active().unwrap();
    let state = &open.document().node(pad).unwrap().state;
    assert!(
        matches!(state, mf_doc::NodeState::Error(_)),
        "the pad reports what is missing: {state:?}"
    );
    h.key(Key::Z, Modifiers::COMMAND);
    assert!(has(&h, "Sketch.1"));

    delete_sketch(&mut h);
    h.click_on("Delete All");
    assert!(!has(&h, "Sketch.1") && !has(&h, "Pad.1"));
    h.key(Key::Z, Modifiers::COMMAND);
    assert!(has(&h, "Sketch.1") && has(&h, "Pad.1"), "one undo step");
}

#[test]
fn the_setting_chooses_where_the_question_starts_and_the_keyboard_answers() {
    for (choice, button) in [
        ("refuse", "Cancel"),
        ("delete", "Delete All"),
        ("keep", "Keep Dependents"),
    ] {
        let mut h = padded();
        h.app
            .state
            .config
            .settings
            .set("edit.delete_default", SettingValue::Choice(choice.into()))
            .unwrap();
        delete_sketch(&mut h);
        assert_eq!(h.focused_name(), button);
        h.key(Key::Enter, Modifiers::NONE);
        h.wait();
        assert!(h.app.state.confirm.is_none());
        assert_eq!(has(&h, "Sketch.1"), choice == "refuse", "{choice}");
        assert_eq!(has(&h, "Pad.1"), choice != "delete", "{choice}");
    }
}

#[test]
fn a_script_without_a_choice_is_refused() {
    let mut h = padded();
    let sketch = h.id_of("Sketch.1");
    let args = serde_json::from_value(json!({ "node": sketch })).unwrap();
    assert!(h.app.execute("feature.delete", &args).is_err());
    assert!(has(&h, "Sketch.1") && h.app.state.confirm.is_none());
}

#[test]
fn products_disable_the_sub_element_filters_and_say_why() {
    let mut h = Harness::new();
    let enabled = |h: &Harness, name: &str| !h.named_node_disabled(name);
    for name in ["Faces", "Edges", "Vertices", "Features"] {
        assert!(enabled(&h, name), "{name} in a part");
    }
    h.run("doc.new_product", json!({}));
    h.wait();
    for name in ["Faces", "Edges", "Vertices"] {
        assert!(!enabled(&h, name), "{name} in a product");
    }
    assert!(enabled(&h, "Features"));

    let before = h.app.state.flag("select.filter.faces");
    let args = Default::default();
    assert!(h.app.execute("pick.filter_faces", &args).is_err());
    assert_eq!(h.app.state.flag("select.filter.faces"), before);

    let at = h.find("Faces").unwrap();
    h.frame(vec![Event::PointerMoved(at)]);
    for _ in 0..40 {
        h.frame(Vec::new());
    }
    let why = "Picking faces, edges and vertices in products comes with the Assembly workbench";
    assert!(h.find(why).is_some(), "the tooltip");
}
