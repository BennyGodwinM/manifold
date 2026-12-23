//! The specification tree with a large product: only the rows in view are laid
//! out, the keyboard moves through them and a pick in the view reveals its row.

use super::*;

const INSTANCES: u64 = 500;

fn large() -> Harness {
    let mut h = Harness::empty();
    h.run(
        "debug.stress_product",
        serde_json::json!({ "shapes": 2, "instances": INSTANCES }),
    );
    h.wait();
    h
}

/// Instance rows present in the accessibility tree.
fn laid_out(h: &Harness) -> usize {
    let rows = h.nodes.iter().filter(|n| n.0.starts_with("Instance."));
    rows.count()
}

fn label_of(h: &Harness) -> String {
    let selected = h.app.state.selection();
    let node = selected.first().and_then(|&n| h.app.state.tree.node(n));
    node.map(|n| n.label.clone()).unwrap_or_default()
}

#[test]
fn only_the_rows_in_view_are_laid_out() {
    let h = large();
    assert!(h.app.state.tree.row_count() as u64 > INSTANCES);
    let shown = laid_out(&h);
    assert!(shown > 5 && shown < 60, "{shown} rows");
    assert!(h.find("Instance.500").is_none());
}

#[test]
fn keys_move_the_selection_and_keep_it_in_view() {
    let mut h = large();
    h.key(Key::Home, Modifiers::NONE);
    assert_eq!(label_of(&h), "Stress");
    h.key(Key::ArrowDown, Modifiers::NONE);
    h.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(label_of(&h), "Instance.1");
    h.key(Key::End, Modifiers::NONE);
    assert_eq!(label_of(&h), "Instance.500");
    assert!(h.find("Instance.500").is_some(), "scrolled to the end");
    h.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(label_of(&h), "Instance.499");
    h.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(label_of(&h), "Stress");
    assert!(h.find("Stress").is_some());
    let rows = h.app.state.tree.row_count();
    h.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(h.app.state.tree.row_count(), 1, "closed from {rows}");
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(h.app.state.tree.row_count(), rows);
}

#[test]
fn a_pick_in_the_view_reveals_its_row() {
    let mut h = large();
    let target = h.id_of("Instance.400");
    let source: &dyn crate::viewport::source::SceneSource = &h.app.state.scene;
    let pick = source
        .instances()
        .iter()
        .map(|i| i.pick_id)
        .find(|&p| h.app.state.scene.node_of(p) == Some(mf_doc::NodeId(target)));
    assert!(h.find("Instance.400").is_none());
    h.run("edit.select", serde_json::json!({ "id": pick.unwrap() }));
    assert!(h.find("Instance.400").is_some());
}

/// Opens the context menu of a row and picks an entry.
fn menu(h: &mut Harness, row: &str, entry: &str) {
    let at = h.find(row).unwrap_or_default();
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![Event::PointerMoved(at)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.settle();
    h.click_on(entry);
}

#[test]
fn the_context_menu_sets_the_in_work_object_and_moves_features() {
    let mut h = Harness::empty();
    h.run("doc.new_part", serde_json::json!({}));
    for kind in ["prim.block", "prim.cylinder", "prim.sphere"] {
        h.run("feature.insert", serde_json::json!({ "kind": kind }));
    }
    let entry = |h: &Harness, label: &str| {
        let node = h.app.state.tree.nodes().find(|n| n.label == label);
        node.map(|n| (n.active, n.in_work)).unwrap_or_default()
    };
    menu(&mut h, "Cylinder.1", "Define In Work Object");
    assert_eq!(entry(&h, "Cylinder.1"), (true, true));
    assert_eq!(entry(&h, "Sphere.1"), (false, false));
    assert_eq!(items(&h), 2);
    menu(&mut h, "PartBody", "Define In Work Object");
    assert_eq!(entry(&h, "Sphere.1"), (true, false));
    assert_eq!(items(&h), 3);

    let labels = |h: &Harness| {
        let body = h.id_of("PartBody");
        let doc = h.app.state.session.active().map(|d| d.document());
        let body = doc.and_then(|d| d.node(mf_doc::NodeId(body)).map(|n| (d, n)));
        body.map(|(d, b)| {
            let names = b.children.iter().filter_map(|&c| d.node(c));
            names.map(|n| n.name.clone()).collect::<Vec<_>>()
        })
        .unwrap_or_default()
    };
    menu(&mut h, "Sphere.1", "Move Up");
    assert_eq!(labels(&h), ["Block.1", "Sphere.1", "Cylinder.1"]);
    menu(&mut h, "Block.1", "Move Down");
    assert_eq!(labels(&h), ["Sphere.1", "Block.1", "Cylinder.1"]);
}

/// Items the view draws.
fn items(h: &Harness) -> usize {
    let source: &dyn crate::viewport::source::SceneSource = &h.app.state.scene;
    source.instances().len()
}
