//! Accessibility and keyboard operation: every control has a role and a name,
//! and everything can be done without a pointer.

use std::collections::HashSet;

use accesskit::{Action, Node, NodeId, Role};

use super::*;
use crate::strings;

mod reach;
mod stage2;

impl Harness {
    fn update(&self) -> &accesskit::TreeUpdate {
        self.access.as_ref().expect("an accessibility tree")
    }

    fn node(&self, id: NodeId) -> Option<&Node> {
        let nodes = &self.update().nodes;
        nodes.iter().find(|(i, _)| *i == id).map(|(_, n)| n)
    }

    /// The accessible name: the label, else that of the labelling node.
    fn name_of(&self, node: &Node) -> String {
        if let Some(label) = node.label() {
            return label.to_owned();
        }
        node.labelled_by()
            .iter()
            .filter_map(|&id| self.node(id))
            .filter_map(|n| n.label().or_else(|| n.value()))
            .collect()
    }

    fn focus(&self) -> Option<&Node> {
        self.node(self.update().focus)
            .filter(|n| n.role() != Role::Window)
    }

    fn focused(&self) -> String {
        self.focus().map(|n| self.name_of(n)).unwrap_or_default()
    }

    fn named_node(&self, name: &str) -> &Node {
        let mut nodes = self.update().nodes.iter().map(|(_, n)| n);
        nodes
            .find(|n| self.name_of(n) == name)
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    pub(super) fn focused_name(&self) -> String {
        self.focused()
    }

    pub(super) fn named_node_disabled(&self, name: &str) -> bool {
        self.named_node(name).is_disabled()
    }

    fn tap(&mut self, key: Key) {
        self.key(key, Modifiers::NONE);
    }

    /// Presses `key` until the control called `name` has the keyboard.
    fn reach(&mut self, key: Key, modifiers: Modifiers, name: &str) {
        let mut seen = Vec::new();
        for _ in 0..300 {
            if self.focused() == name {
                return;
            }
            self.key(key, modifiers);
            seen.push(self.focused());
        }
        panic!("'{name}' not reached; saw {seen:?}");
    }

    fn tab_to(&mut self, name: &str) {
        self.reach(Key::Tab, Modifiers::NONE, name);
    }

    /// The names reached by Tab until it comes round again.
    fn tab_round(&mut self, modifiers: Modifiers) -> Vec<(NodeId, String)> {
        let mut seen: Vec<(NodeId, String)> = Vec::new();
        for _ in 0..300 {
            self.key(Key::Tab, modifiers);
            let id = self.update().focus;
            if self.focus().is_none() {
                continue;
            }
            if seen.iter().any(|(i, _)| *i == id) {
                return seen;
            }
            seen.push((id, self.focused()));
        }
        panic!("Tab never came round: {seen:?}");
    }
}

/// A raw key looks like `ui.files.name`.
fn raw_key(name: &str) -> bool {
    let word = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    name.split('.').count() > 1 && name.split('.').all(word)
}

/// Checks every interactive node of the tree and that the keyboard gets to
/// each; returns how many there are.
fn walk(h: &mut Harness, surface: &str) -> usize {
    walk_over(h, surface, &Default::default())
}

/// The same for a modal dialog, over the controls `behind` it.
fn walk_over(h: &mut Harness, surface: &str, behind: &HashSet<NodeId>) -> usize {
    let checked = check(h, surface);
    reach::reachable(h, surface, behind);
    checked
}

/// Every interactive node has a role and a name; returns how many there are.
fn check(h: &Harness, surface: &str) -> usize {
    let mut checked = 0;
    let mut bad = Vec::new();
    for (id, node) in &h.update().nodes {
        let acts = node.supports_action(Action::Click) || node.supports_action(Action::Focus);
        if !acts || node.role() == Role::Window {
            continue;
        }
        checked += 1;
        let name = h.name_of(node);
        let unknown = matches!(node.role(), Role::Unknown | Role::GenericContainer);
        if unknown || name.trim().is_empty() || raw_key(&name) {
            bad.push((id.0, node.role(), name, node.bounds()));
        }
    }
    assert!(bad.is_empty(), "{surface}: {bad:#?}");
    assert!(checked > 0, "{surface}: nothing to check");
    println!("a11y walk: {surface}: {checked} interactive nodes");
    checked
}

#[test]
fn every_interactive_node_has_a_role_and_a_name() {
    let mut h = Harness::new();
    let mut walked = 0;
    walked += walk(&mut h, "main window with a part");
    let behind = reach::behind(&h);
    h.key(Key::Comma, Modifiers::COMMAND);
    for page in ["Interface", "Theme: OLED", "Units", "Key bindings"] {
        h.app.prefs.open_page(page);
        h.settle();
        walked += walk_over(&mut h, &format!("preferences, {page}"), &behind);
    }
    h.tap(Key::Escape);
    h.run("part.block", serde_json::json!({}));
    h.wait();
    walked += walk(&mut h, "feature panel");
    h.tap(Key::Escape);
    h.key(Key::S, Modifiers::COMMAND);
    h.wait();
    walked += walk_over(&mut h, "file browser", &behind);
    h.tap(Key::Escape);
    h.run("doc.close", serde_json::json!({}));
    assert!(h.app.state.confirm.is_some());
    walked += walk_over(&mut h, "unsaved-changes dialog", &behind);
    h.tap(Key::Escape);
    h.key(Key::F1, Modifiers::NONE);
    walked += walk_over(&mut h, "help", &behind);
    h.tap(Key::Escape);
    h.key(Key::F12, Modifiers::NONE);
    walked += walk_over(&mut h, "log viewer", &behind);
    h.tap(Key::Escape);
    h.run(
        "measure.mass_properties",
        serde_json::json!({ "node": h.id_of("Cone.1") }),
    );
    walked += walk_over(&mut h, "properties", &behind);
    h.tap(Key::Escape);
    println!("a11y walk: stage 1 surfaces: {walked} nodes");
    walked += stage2::surfaces();
    println!("a11y walk: all surfaces: {walked} nodes");
    let missing = strings::missing();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn a_part_is_made_and_saved_by_keyboard_alone() {
    let mut h = Harness::empty();
    h.key(Key::N, Modifiers::COMMAND);
    // Insert a block through its panel.
    h.reach(Key::F6, Modifiers::NONE, "Block");
    h.tap(Key::Enter);
    assert!(h.app.state.panel.is_some());
    assert_eq!(h.focused(), "Length X (mm)", "first field");
    h.key(Key::A, Modifiers::COMMAND);
    h.text("25");
    h.wait();
    h.tab_to("OK");
    h.tap(Key::Enter);
    assert!(h.app.state.panel.is_none());
    assert_eq!(h.focused(), "Block", "focus returns to the button");
    // Change the dimension again, through the tree.
    h.reach(Key::F6, Modifiers::NONE, "Part1");
    h.tap(Key::End);
    assert_eq!(h.focused(), "Block.1");
    h.tap(Key::Enter);
    assert!(h.app.state.panel.is_some(), "Enter edits");
    h.key(Key::A, Modifiers::COMMAND);
    h.text("40");
    h.wait();
    h.tab_to("OK");
    h.tap(Key::Enter);
    assert!(h.app.state.panel.is_none());
    assert_eq!(h.focused(), "Block.1");
    // Rename.
    h.tap(Key::F2);
    h.key(Key::A, Modifiers::COMMAND);
    h.text("Base");
    h.tap(Key::Enter);
    h.id_of("Base");
    assert_eq!(h.focused(), "Base");
    // Hide from the context menu.
    h.key(Key::F10, Modifiers::SHIFT);
    h.reach(Key::ArrowDown, Modifiers::NONE, "Hide");
    h.tap(Key::Enter);
    let hidden = |h: &Harness| {
        let id = mf_doc::NodeId(h.id_of("Base"));
        !h.app.state.tree.node(id).unwrap().visible
    };
    assert!(hidden(&h));
    let said = h.named_node("Base").description().unwrap().to_owned();
    assert!(said.contains("Hidden"), "{said}");
    h.key(Key::Z, Modifiers::COMMAND);
    assert!(!hidden(&h), "undone");
    // A setting.
    let before = h.app.state.flag("ui.high_contrast");
    h.key(Key::Comma, Modifiers::COMMAND);
    h.tab_to("High contrast");
    h.tap(Key::Space);
    assert_ne!(h.app.state.flag("ui.high_contrast"), before);
    h.tap(Key::Escape);
    assert!(!h.app.state.prefs_open);
    // Save through the built-in browser.
    h.key(Key::S, Modifiers::COMMAND);
    h.wait();
    assert_eq!(h.focused(), "File name");
    h.reach(Key::Tab, Modifiers::SHIFT, "Folder or file path");
    h.key(Key::A, Modifiers::COMMAND);
    let folder = h.dir.path().display().to_string();
    h.text(&folder);
    h.tap(Key::Enter);
    h.tab_to("File name");
    h.key(Key::A, Modifiers::COMMAND);
    h.text("keys");
    h.tap(Key::Enter);
    h.wait();
    assert!(h.dir.path().join("keys.mfd").is_file());
}

#[test]
fn dialogs_trap_the_focus_and_give_it_back() {
    let mut h = Harness::new();
    // (opening keys, first control)
    let cases = [
        (
            Key::Comma,
            Modifiers::COMMAND,
            "Search settings and commands",
        ),
        (Key::F1, Modifiers::NONE, "Close"),
        (Key::F12, Modifiers::NONE, "Level"),
        (Key::S, Modifiers::COMMAND, "File name"),
    ];
    for (key, modifiers, first) in cases {
        h.reach(Key::F6, Modifiers::NONE, "Block");
        h.key(key, modifiers);
        h.wait();
        assert_eq!(h.focused(), first, "initial focus");
        let inside = h.tab_round(Modifiers::NONE);
        for outside in ["Block", "Demonstration *", "3-D viewport"] {
            assert!(
                !inside.iter().any(|(_, n)| n == outside),
                "{first}: {outside} reached"
            );
        }
        h.tap(Key::Escape);
        h.wait();
        assert_eq!(h.focused(), "Block", "{first}: focus not returned");
    }
}

#[test]
fn the_unsaved_changes_dialog_starts_on_cancel_and_returns_the_focus() {
    let mut h = Harness::new();
    h.reach(Key::F6, Modifiers::NONE, "Block");
    h.run("doc.close", serde_json::json!({}));
    h.wait();
    assert_eq!(h.focused(), "Cancel");
    let mut inside: Vec<String> = h
        .tab_round(Modifiers::NONE)
        .into_iter()
        .map(|p| p.1)
        .collect();
    inside.sort();
    assert_eq!(inside, ["Cancel", "Discard", "Save"]);
    h.tap(Key::Escape);
    h.wait();
    assert!(h.app.state.confirm.is_none());
    assert_eq!(h.focused(), "Block");
}

#[test]
fn delete_and_overwrite_questions_start_on_the_safe_choice() {
    let mut h = Harness::new();
    let body = h.id_of("PartBody");
    h.run("select.set", serde_json::json!({ "nodes": [body] }));
    h.tap(Key::Delete);
    h.wait();
    assert_eq!(h.focused(), "Cancel");
    h.tap(Key::Enter);
    assert!(h.app.state.confirm.is_none());
    let file = h.dir.path().join("there.mfd");
    std::fs::write(&file, b"x").unwrap();
    h.key(Key::S, Modifiers::COMMAND);
    h.wait();
    h.reach(Key::Tab, Modifiers::SHIFT, "Folder or file path");
    h.key(Key::A, Modifiers::COMMAND);
    h.text(&file.display().to_string());
    h.tap(Key::Enter);
    h.tab_to("File name");
    h.tap(Key::Enter);
    h.wait();
    assert_eq!(h.focused(), "Keep");
    h.tap(Key::Escape);
    h.wait();
    assert_eq!(h.focused(), "File name", "back to the browser");
}

#[test]
fn tab_covers_every_region_in_order_both_ways() {
    let mut h = Harness::new();
    let order = h.tab_round(Modifiers::NONE);
    let names: Vec<&str> = order.iter().map(|p| p.1.as_str()).collect();
    let at = |name: &str| {
        let found = names.iter().position(|n| *n == name);
        found.unwrap_or_else(|| panic!("{name} not in {names:?}"))
    };
    let landmarks = [
        "Compass: switch workbench",
        "Search commands",
        "Demonstration *",
        "New document",
        "3-D viewport",
        "View along the x axis",
        "Demonstration",
        "Model",
        "Block",
    ];
    // Round to the start of the window first.
    let start = at(landmarks[0]);
    let places: Vec<usize> = landmarks
        .iter()
        .map(|n| (at(n) + names.len() - start) % names.len())
        .collect();
    assert!(places.windows(2).all(|w| w[0] < w[1]), "{names:?}");
    let rows = names.iter().filter(|n| n.ends_with(".1")).count();
    assert!(rows <= 1, "the tree is one Tab stop: {names:?}");
    let mut back: Vec<NodeId> = h.tab_round(Modifiers::SHIFT).iter().map(|p| p.0).collect();
    back.reverse();
    assert_eq!(back.len(), order.len());
}

#[test]
fn the_region_shortcut_visits_every_region() {
    let mut h = Harness::new();
    let mut visited = Vec::new();
    for _ in 0..4 {
        h.tap(Key::F6);
        visited.push(h.focused());
    }
    assert_eq!(
        visited,
        ["Search commands", "Demonstration", "3-D viewport", "Block"]
    );
    h.key(Key::F6, Modifiers::SHIFT);
    assert_eq!(h.focused(), "3-D viewport");
}

#[test]
fn arrows_move_within_the_action_bar_and_the_tabs() {
    let mut h = Harness::new();
    h.reach(Key::F6, Modifiers::NONE, "Block");
    h.tap(Key::ArrowRight);
    assert_eq!(h.focused(), "Cylinder");
    h.tap(Key::ArrowLeft);
    h.tap(Key::ArrowUp);
    assert_eq!(h.focused(), "Model");
    h.tap(Key::ArrowRight);
    assert_eq!(h.focused(), "Dress-Up");
    h.tap(Key::ArrowRight);
    h.tap(Key::ArrowRight);
    assert_eq!(h.focused(), "Review");
    h.tap(Key::Enter);
    h.tap(Key::ArrowDown);
    assert_eq!(h.focused(), "Mass Properties");
    h.key(Key::N, Modifiers::COMMAND);
    h.tab_to("Part1");
    h.tap(Key::ArrowLeft);
    assert_eq!(h.focused(), "Demonstration *");
    h.tap(Key::Enter);
    assert!(h.find("Manifold | Demonstration *").is_some());
    h.key(Key::F10, Modifiers::SHIFT);
    h.wait();
    assert_eq!(h.focused(), "Close");
    h.tap(Key::Escape);
    assert_eq!(h.focused(), "Demonstration *");
}

#[test]
fn the_viewport_turns_zooms_and_reports_the_selection() {
    let mut h = Harness::new();
    h.reach(Key::F6, Modifiers::NONE, "3-D viewport");
    let camera = h.app.state.view.camera;
    h.tap(Key::ArrowLeft);
    h.wait();
    assert_ne!(h.app.state.view.camera.forward(), camera.forward());
    let distance = h.app.state.view.camera.distance;
    h.tap(Key::Minus);
    h.wait();
    assert!(h.app.state.view.camera.distance > distance);
    h.key(Key::Num5, Modifiers::COMMAND);
    h.wait();
    assert!(h.app.state.view.camera.forward().z < -0.99);
    let cone = h.id_of("Cone.1");
    h.run("select.set", serde_json::json!({ "nodes": [cone] }));
    assert_eq!(h.named_node("3-D viewport").value(), Some("1 selected"));
}

#[test]
fn tree_rows_and_fields_report_their_state() {
    let mut h = Harness::new();
    let root = h.named_node("Demonstration");
    assert_eq!(root.role(), Role::TreeItem);
    assert_eq!(root.level(), Some(1));
    assert_eq!(root.is_expanded(), Some(true));
    let body = h.named_node("PartBody");
    assert_eq!(body.level(), Some(2));
    assert!(body.position_in_set().is_some() && body.size_of_set().is_some());
    h.run("part.torus", serde_json::json!({}));
    h.wait();
    h.retype("Minor radius", "500");
    h.wait();
    let field = h.named_node("Minor radius (mm)");
    assert_eq!(field.value(), Some("500"));
    h.click_on("OK");
    let torus = h.named_node("Torus.2");
    let said = torus.description().unwrap_or_default();
    assert!(said.starts_with("Error: "), "{said}");
}
