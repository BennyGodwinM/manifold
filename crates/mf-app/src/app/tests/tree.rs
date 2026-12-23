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
