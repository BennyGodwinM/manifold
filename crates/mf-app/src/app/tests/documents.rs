//! Creating, editing, saving, closing and recovering real documents.

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use mf_doc::NodeId;
use mf_session::{Mode, Session, SessionOptions, TreeNode, TreeState};
use serde_json::json;

use super::Harness;
use crate::batch;
use crate::cli::Options;
use crate::files::Purpose;
use crate::layout::dialogs::{Confirm, Recoverable};
use crate::test_dir::TestDir;
use crate::viewport::source::SceneSource;

fn tree(h: &mut Harness) -> TreeNode {
    h.app.state.session.tree().unwrap()
}

/// What is drawn, independent of pick ids.
fn drawn(h: &Harness) -> Vec<String> {
    let scene = &h.app.state.scene;
    let mut out: Vec<String> = scene
        .instances()
        .iter()
        .map(|i| {
            let shape = scene.shapes().iter().find(|s| s.key == i.shape).unwrap();
            let bounds = shape.bounds.transformed(&i.transform);
            format!("{:?} {:?} {}", bounds.min, bounds.max, i.visible)
        })
        .collect();
    out.sort();
    out
}

fn volume(h: &mut Harness, label: &str) -> f64 {
    let node = NodeId(h.id_of(label));
    h.app.state.session.mass_of(node).unwrap().volume
}

#[test]
fn a_part_is_built_edited_saved_and_reopened() {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Bracket"}));
    h.click_on("Block");
    let field = h.app.state.panel.as_ref().unwrap().fields[0].label.clone();
    let before = volume(&mut h, "Block.1");
    h.retype(&field, "25");
    h.wait();
    // The preview follows the typing without an explicit Preview.
    let previewed = volume(&mut h, "Block.1");
    assert!((previewed - before * 2.5).abs() < 1e-6, "{previewed}");
    h.click_on("OK");
    assert!(h.app.state.panel.is_none());

    // Change a dimension of the finished feature, then take it back.
    let at = h.find("Block.1").unwrap();
    h.double_click(at);
    assert!(h.app.state.panel.is_some(), "double-click edits a feature");
    h.retype(&field, "50");
    h.wait();
    assert!(volume(&mut h, "Block.1") > previewed * 1.9);
    h.click_on("Cancel");
    assert!((volume(&mut h, "Block.1") - previewed).abs() < 1e-6);
    let at = h.find("Block.1").unwrap();
    h.double_click(at);
    h.retype(&field, "50");
    h.click_on("OK");
    assert!(volume(&mut h, "Block.1") > previewed * 1.9);

    // Exactly one step per accepted panel.
    h.key(Key::Z, Modifiers::COMMAND);
    assert!((volume(&mut h, "Block.1") - previewed).abs() < 1e-6);
    assert_eq!(h.app.state.prompt, "Undone: change values");
    h.key(Key::Y, Modifiers::COMMAND);
    assert!(volume(&mut h, "Block.1") > previewed * 1.9);

    h.click_on("Block.1");
    h.key(Key::F2, Modifiers::NONE);
    h.key(Key::A, Modifiers::COMMAND);
    h.text("Base");
    h.key(Key::Enter, Modifiers::NONE);
    h.click_on("Review");
    h.click_on("Hide/Show");
    // A hidden feature of a body has no item at all.
    assert!(drawn(&h).is_empty());
    h.key(Key::Escape, Modifiers::NONE);

    let file = h.dir.path().join("bracket.mfd");
    h.run("doc.save_as", json!({"path": file.display().to_string()}));
    let (saved_tree, saved_scene) = (tree(&mut h), drawn(&h));
    h.run("doc.close", json!({}));
    assert!(
        h.app.state.confirm.is_none(),
        "saved documents close at once"
    );
    assert_eq!(h.app.state.session.documents().count(), 0);

    h.run("doc.open", json!({"path": file.display().to_string()}));
    h.wait();
    assert_eq!(h.app.state.session.active().unwrap().mode(), Mode::Design);
    let mut reopened = tree(&mut h);
    reopened.selected = saved_tree.selected;
    assert_eq!(reopened, saved_tree);
    assert_eq!(drawn(&h), saved_scene);
}

#[test]
fn an_invalid_parameter_shows_in_the_panel_and_tree_and_can_be_undone() {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({}));
    h.run("part.torus", json!({}));
    let panel = h.app.state.panel.as_ref().unwrap();
    let minor = panel.fields[1].label.clone();
    h.retype(&minor, "500");
    h.wait();
    let error = h.app.state.panel.as_ref().unwrap().error.clone().unwrap();
    assert!(error.contains("minor"), "{error}");
    let torus = |h: &mut Harness| {
        let body = tree(h).children.pop().unwrap();
        body.children.first().map(|n| (n.state, n.message.clone()))
    };
    let (state, message) = torus(&mut h).unwrap();
    assert_eq!(state, TreeState::Error);
    assert_eq!(message.as_deref(), Some(error.as_str()));

    // Text that is not a number keeps the panel open.
    h.retype(&minor, "abc");
    h.click_on("OK");
    let error = h.app.state.panel.as_ref().unwrap().error.clone().unwrap();
    assert!(error.contains("abc"), "{error}");

    h.retype(&minor, "500");
    h.click_on("OK");
    assert!(h.app.state.panel.is_none());
    assert_eq!(torus(&mut h).unwrap().0, TreeState::Error);
    h.key(Key::Z, Modifiers::COMMAND);
    assert!(torus(&mut h).is_none());
}

#[test]
fn closing_and_quitting_ask_about_unsaved_changes() {
    let mut h = Harness::new();
    h.run("doc.close", json!({}));
    assert!(matches!(h.app.state.confirm, Some(Confirm::Close(_))));
    h.click_on("Cancel");
    assert_eq!(h.app.state.session.documents().count(), 1);

    h.run("app.quit", json!({}));
    assert!(matches!(h.app.state.confirm, Some(Confirm::Close(_))));
    h.click_on("Cancel");
    assert!(!h.app.state.quitting && !h.app.state.quit);

    h.run("doc.close", json!({}));
    h.click_on("Discard");
    assert_eq!(h.app.state.session.documents().count(), 0);

    // Save asks for a name, saves and then closes.
    h.run("doc.new_part", json!({}));
    h.run("feature.insert", json!({"kind": "prim.sphere"}));
    let dir = TestDir::new();
    let start = dir.path().join("start.mfd");
    h.run("doc.save_as", json!({"path": start.display().to_string()}));
    h.run("feature.insert", json!({"kind": "prim.cone"}));
    h.run("doc.close", json!({}));
    h.click_on("Save");
    h.wait();
    assert_eq!(h.app.state.session.documents().count(), 0);
    let mut check = Session::new(SessionOptions::default());
    check.open(&start).unwrap();
    assert_eq!(check.tree().unwrap().children[3].children.len(), 2);

    // A cancelled file dialog leaves the document open.
    h.run("doc.new_part", json!({}));
    h.run("feature.insert", json!({"kind": "prim.sphere"}));
    h.run("app.quit", json!({}));
    h.click_on("Save");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.app.state.quitting && !h.app.state.quit);
    assert_eq!(h.app.state.session.documents().count(), 1);
}

/// A journal as a crashed run would leave it.
fn plant(dir: &TestDir) {
    let options = SessionOptions {
        recovery_dir: dir.path().join("recovery"),
        ..SessionOptions::default()
    };
    let mut session = Session::new(options);
    session.new_part(Some("Lost work")).unwrap();
    session
        .execute_json("feature.insert", &json!({"kind": "prim.block"}))
        .unwrap();
    let report = session.autosave_tick(Instant::now(), Duration::ZERO);
    assert_eq!(report.written.len(), 1);
}

#[test]
fn recovery_journals_are_offered_recovered_and_discarded() {
    let dir = TestDir::new();
    plant(&dir);
    let mut h = Harness::in_dir(dir, None);
    h.app.state.recovery = Recoverable::find(&h.app.state.session, &[]);
    assert_eq!(h.app.state.recovery.len(), 1);
    h.settle();
    h.wait();
    h.click_on("Recover");
    h.wait();
    let notices: Vec<&str> = h
        .app
        .state
        .notices
        .iter()
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(notices, Vec::<&str>::new());
    assert!(h.app.state.recovery.is_empty());
    h.id_of("Block.1");
    assert!(h.app.state.session.active().unwrap().is_dirty());

    let dir = TestDir::new();
    plant(&dir);
    let mut h = Harness::in_dir(dir, None);
    h.app.state.recovery = Recoverable::find(&h.app.state.session, &[]);
    let journal = h.app.state.recovery[0].journal.clone();
    h.wait();
    h.click_on("Discard");
    h.wait();
    assert!(!journal.exists() && h.app.state.recovery.is_empty());
}

#[test]
fn a_crash_writes_the_journal_of_unsaved_work() {
    let h = Harness::new();
    h.app.state.journals.flush();
    let options = h.app.state.session.options().clone();
    // The crash: the program is gone, and with it its hold on the journal.
    let Harness { app, dir, .. } = h;
    drop(app);
    let found = mf_session::Session::new(options).recoverable_unsaved();
    let found = found.unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with(dir.path().join("recovery")));
}

#[test]
fn deleting_what_others_depend_on_asks_first() {
    let mut h = Harness::new();
    h.click_on("PartBody");
    h.key(Key::Delete, Modifiers::NONE);
    assert!(matches!(h.app.state.confirm, Some(Confirm::Delete(_))));
    h.click_on("Delete All");
    assert!(drawn(&h).is_empty());
    h.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(drawn(&h).len(), 6);
    // A single feature goes without a question.
    h.click_on("Torus.1");
    h.key(Key::Delete, Modifiers::NONE);
    assert!(h.app.state.confirm.is_none());
    assert_eq!(drawn(&h).len(), 5);
}

#[test]
fn an_existing_part_is_placed_in_a_product_by_relative_path() {
    let mut h = Harness::new();
    let part = h.dir.path().join("parts").join("demo.mfd");
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    h.run("doc.save_as", json!({"path": part.display().to_string()}));
    h.run("doc.new_product", json!({}));
    assert_eq!(h.app.state.workbench, "assembly_design");
    let args = Default::default();
    assert!(h.app.execute("product.insert_instance", &args).is_err());
    assert!(h.app.state.request.is_none() && !h.app.state.notices.is_empty());
    let product = h.dir.path().join("top.mfd");
    h.run(
        "doc.save_as",
        json!({"path": product.display().to_string()}),
    );
    h.app.chosen(Purpose::Component, &part);
    h.wait();
    assert_eq!(drawn(&h).len(), 6);
}

#[test]
fn an_edit_of_a_large_product_changes_only_what_it_touches() {
    let mut h = Harness::empty();
    h.run(
        "debug.stress_product",
        json!({"shapes": 5, "instances": 200}),
    );
    assert_eq!(h.app.state.scene.instances().len(), 200);
    let shapes: Vec<_> = h.app.state.scene.shapes().to_vec();
    let node = h.id_of("Instance.7");
    h.run("node.set_visible", json!({"node": node, "visible": false}));
    let hidden = drawn(&h).iter().filter(|d| d.ends_with("false")).count();
    assert_eq!(hidden, 1);
    for (a, b) in shapes.iter().zip(h.app.state.scene.shapes()) {
        assert!(std::sync::Arc::ptr_eq(&a.lods, &b.lods), "re-converted");
    }
}

fn options(script: &std::path::Path) -> Options {
    Options {
        batch: true,
        script: Some(script.to_path_buf()),
        ..Options::default()
    }
}

#[test]
fn batch_builds_and_saves_and_names_the_bad_line() {
    let dir = TestDir::new();
    let file = dir.path().join("six.mfd");
    let script = dir.path().join("six.jsonl");
    let mut lines = vec![json!({"id": "doc.new_part"})];
    for step in crate::app::demo::steps("Six").into_iter().skip(1) {
        lines.push(json!({"id": step.id, "args": step.args}));
    }
    lines.push(json!({"id": "doc.save_as", "args": {"path": file.display().to_string()}}));
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&script, &text).unwrap();
    let mut session = Session::new(SessionOptions::default());
    let report = batch::execute(&mut session, &options(&script));
    assert_eq!(report["ok"], true, "{report}");
    let mut reopened = Session::new(SessionOptions::default());
    reopened.open(&file).unwrap();
    assert_eq!(reopened.tree().unwrap().children[3].children.len(), 6);

    std::fs::write(&script, "{\"id\":\"doc.new_part\"}\n{\"id\":\"no.such\"}\n").unwrap();
    let report = batch::execute(&mut session, &options(&script));
    assert_eq!(report["ok"], false);
    assert_eq!(report["line"], 2);
    assert!(report["error"].as_str().unwrap().contains("no.such"));
}

#[test]
fn a_recorded_macro_replays_to_the_same_document() {
    let mut h = Harness::empty();
    let script = h.dir.path().join("recorded.jsonl");
    h.run("doc.new_part", json!({}));
    h.run(
        "tools.record_start",
        json!({"path": script.display().to_string()}),
    );
    h.run("part.block", json!({}));
    let field = h.app.state.panel.as_ref().unwrap().fields[0].label.clone();
    h.retype(&field, "33");
    h.click_on("OK");
    // A cancelled panel leaves nothing to replay.
    h.run("part.sphere", json!({}));
    h.click_on("Cancel");
    h.run("part.cylinder", json!({}));
    h.click_on("OK");
    let at = h.find("Cylinder.1").unwrap();
    h.double_click(at);
    h.retype(&field_of(&h, 1), "44");
    h.click_on("OK");
    h.key(Key::Z, Modifiers::COMMAND);
    h.key(Key::Y, Modifiers::COMMAND);
    h.run("tools.record_stop", json!({}));

    let text = std::fs::read_to_string(&script).unwrap();
    assert!(!text.contains("sphere"), "{text}");
    let mut session = Session::new(SessionOptions::default());
    let report = batch::execute(&mut session, &options(&script));
    assert_eq!(report["ok"], true, "{report}");
    let mut replayed = session.tree().unwrap();
    let mut original = tree(&mut h);
    for t in [&mut replayed, &mut original] {
        unselect(t);
    }
    assert_eq!(replayed, original);
    let nodes = |s: &Session| {
        let doc = s.active().unwrap().document();
        doc.nodes()
            .map(|n| format!("{} {} {:?}", n.name, n.kind, n.params))
            .collect::<Vec<_>>()
    };
    assert_eq!(nodes(&session), nodes(&h.app.state.session));
}

fn field_of(h: &Harness, index: usize) -> String {
    h.app.state.panel.as_ref().unwrap().fields[index]
        .label
        .clone()
}

fn unselect(node: &mut TreeNode) {
    node.selected = false;
    node.children.iter_mut().for_each(unselect);
}
