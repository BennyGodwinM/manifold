//! Drives the whole shell headlessly: synthetic input in, widgets found
//! through the accessibility tree.

#[path = "../../../mf-render/tests/support/mod.rs"]
mod gpu_support;

mod access;
mod closing;
mod dependents;
mod documents;
mod macros;
mod sketch;
mod tree;
mod usability;
mod viewport;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TextureId, accesskit};
use mf_cmd::SettingValue;

use super::setup::load_config;
use super::*;
use crate::commands;
use crate::test_dir::TestDir;
use crate::viewport::View3d;
use crate::viewport::gpu::{Gpu, TextureHost};

/// Stands in for egui-wgpu when the renderer runs without a window.
#[derive(Default)]
struct Textures;

impl TextureHost for Textures {
    fn register(&mut self, _: &wgpu::Device, _: &wgpu::TextureView) -> TextureId {
        TextureId::User(1)
    }
    fn update(&mut self, _: &wgpu::Device, _: &wgpu::TextureView, _: TextureId) {}
    fn free(&mut self, _: TextureId) {}
}

struct Harness {
    app: App,
    ctx: egui::Context,
    nodes: Vec<(String, Pos2)>,
    /// Text fields only; their names repeat the labels beside them.
    fields: Vec<(String, Pos2)>,
    time: f64,
    dir: TestDir,
    /// The accessibility tree of the last frame.
    access: Option<accesskit::TreeUpdate>,
    /// This test's turn on the GPU. Last, so it outlives the renderer in `app`.
    turn: Option<gpu_support::TestGpu>,
}

impl Harness {
    fn new() -> Self {
        Self::with(None)
    }

    /// With a real renderer on the shared headless device; `None` means the
    /// test is to be skipped. Only one such harness can exist at a time.
    fn rendering() -> Option<Self> {
        let gpu = gpu_support::test_gpu()?;
        let renderer = Gpu::new(gpu.device.clone(), gpu.queue.clone(), Box::new(Textures));
        let mut harness = Self::with(Some(renderer));
        harness.turn = Some(gpu);
        Some(harness)
    }

    fn with(gpu: Option<Gpu>) -> Self {
        let mut harness = Self::in_dir(TestDir::new(), gpu);
        for step in demo::steps("Demonstration") {
            harness.app.execute(&step.id, &step.args).unwrap();
        }
        harness.settle();
        harness
    }

    /// No document open.
    fn empty() -> Self {
        Self::in_dir(TestDir::new(), None)
    }

    /// Settings, journals and macros go under `dir`.
    fn in_dir(dir: TestDir, gpu: Option<Gpu>) -> Self {
        let (mut config, _) = load_config(None).unwrap();
        config
            .settings
            .set("files.native_dialogs", SettingValue::Bool(false))
            .unwrap();
        let registry = commands::registry(&config.layout).unwrap();
        let viewport = Box::new(View3d::new(gpu, false));
        let config_dir = Some(dir.path().to_path_buf());
        let state = AppState::new(config, config_dir.clone());
        let app = App::new(state, registry, viewport, config_dir);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Self {
            app,
            ctx,
            nodes: Vec::new(),
            fields: Vec::new(),
            time: 0.0,
            dir,
            access: None,
            turn: None,
        };
        harness.settle();
        harness
    }

    /// Runs a command with arguments given as a JSON object.
    fn run(&mut self, id: &str, args: serde_json::Value) {
        let args = serde_json::from_value(args).unwrap();
        self.app.execute(id, &args).unwrap();
        self.settle();
    }

    /// Lets debounces and lightweight loading finish.
    fn wait(&mut self) {
        for _ in 0..12 {
            self.frame(Vec::new());
        }
    }

    /// The id of the node with this label in the active tree.
    fn id_of(&self, label: &str) -> u64 {
        let node = self.app.state.tree.nodes().find(|n| n.label == label);
        node.unwrap_or_else(|| panic!("no node {label}")).id.0
    }

    /// Replaces the text of the field with this name.
    fn retype(&mut self, field: &str, text: &str) {
        // Field names end in their unit.
        let with_unit = format!("{field} (");
        let at = self
            .fields
            .iter()
            .find(|f| f.0 == field || f.0.starts_with(&with_unit))
            .map(|f| f.1);
        assert!(at.is_some(), "no field '{field}'");
        self.click(at.unwrap_or_default());
        self.key(Key::A, Modifiers::COMMAND);
        self.text(text);
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 900.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.draw(ui, None));
        output.textures_delta.clear();
        if let Some(update) = output.platform_output.accesskit_update {
            self.nodes = update.nodes.iter().filter_map(|(_, n)| named(n)).collect();
            let fields = update.nodes.iter().map(|(_, n)| n);
            let fields = fields.filter(|n| n.role() == accesskit::Role::TextInput);
            self.fields = fields.filter_map(named).collect();
            self.access = Some(update);
        }
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    fn find(&self, name: &str) -> Option<Pos2> {
        self.nodes.iter().find(|(n, _)| n == name).map(|n| n.1)
    }

    fn click(&mut self, at: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.settle();
    }

    fn double_click(&mut self, at: Pos2) {
        // Not to be taken as the third click after an earlier one.
        self.time += 1.0;
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        for pressed in [true, false, true, false] {
            self.frame(vec![button(pressed)]);
        }
        self.settle();
    }

    fn click_on(&mut self, name: &str) {
        let at = self.find(name);
        assert!(at.is_some(), "no widget '{name}'");
        self.click(at.unwrap_or_default());
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
        self.settle();
    }

    fn text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
        self.settle();
    }
}

fn named(node: &accesskit::Node) -> Option<(String, Pos2)> {
    let name = node.label().or_else(|| node.value())?;
    let b = node.bounds()?;
    let centre = Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    Some((name.to_owned(), centre))
}

#[test]
fn f3_hides_and_shows_the_tree() {
    let mut h = Harness::new();
    assert!(h.find("PartBody").is_some());
    h.key(Key::F3, Modifiers::NONE);
    assert!(h.find("PartBody").is_none());
    h.key(Key::F3, Modifiers::NONE);
    assert!(h.find("PartBody").is_some());
}

#[test]
fn clicking_the_tree_selects_and_escape_clears() {
    let mut h = Harness::new();
    h.click_on("Cone.1");
    let cone = h.id_of("Cone.1");
    assert_eq!(h.app.state.selection(), [mf_doc::NodeId(cone)]);
    assert!(h.find("1 selected").is_some());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.state.selection().is_empty());
}

#[test]
fn f2_renames_the_selected_node() {
    let mut h = Harness::new();
    h.click_on("Sphere.1");
    h.key(Key::F2, Modifiers::NONE);
    h.key(Key::A, Modifiers::COMMAND);
    h.text("Ball");
    h.key(Key::Enter, Modifiers::NONE);
    h.id_of("Ball");
}

#[test]
fn an_action_bar_button_opens_its_panel_and_ok_keeps_the_feature() {
    let mut h = Harness::new();
    h.click_on("Block");
    assert!(h.app.state.panel.is_some());
    h.click_on("OK");
    assert!(h.app.state.panel.is_none());
    h.id_of("Block.2");
}

#[test]
fn section_tabs_collapse_and_planned_commands() {
    let mut h = Harness::new();
    assert!(h.find("Translate").is_none());
    assert!(h.find("Pad").is_some(), "features are on the first page");
    h.click_on("Review");
    assert!(h.find("Mass Properties").is_some());
    assert!(h.find("Torus").is_none());
    h.click_on("Collapse the action bar");
    assert!(h.find("Mass Properties").is_none());
    h.app
        .state
        .config
        .settings
        .set("ui.show_planned_commands", SettingValue::Bool(true))
        .unwrap();
    h.settle();
    h.click_on("Transform");
    assert!(h.find("Translate").is_some());
    h.click_on("Translate");
    assert!(h.app.state.panel.is_none() && h.app.state.notices.is_empty());
}

#[test]
fn search_runs_the_chosen_command() {
    let mut h = Harness::new();
    let width = 1600.0 / 2.0;
    h.click(Pos2::new(width, h.app.look.unwrap().s.topbar / 2.0));
    h.text("prefer");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.app.state.prefs_open);
}

#[test]
fn preferences_pages_render_and_bindings_can_be_captured() {
    let mut h = Harness::new();
    h.key(Key::Comma, Modifiers::COMMAND);
    assert!(h.app.state.prefs_open);
    for page in [
        "Units",
        "Sizes",
        "Theme: OLED",
        "Theme: Light",
        "Key bindings",
    ] {
        h.click_on(page);
    }
    // The list is long; search rather than rely on where a command lands.
    h.app.prefs.search("doc.open");
    h.settle();
    h.click_on("Key for Open: Ctrl+O");
    assert!(h.app.prefs.capturing());
    h.key(Key::J, Modifiers::ALT);
    assert_eq!(h.app.state.config.keys.command("Alt+J"), Some("doc.open"));
}

#[test]
fn compass_menu_switches_workbench() {
    let mut h = Harness::new();
    let s = h.app.look.unwrap().s;
    h.click(Pos2::new(s.gap + s.compass / 2.0, s.topbar / 2.0));
    h.click_on("Assembly Design");
    assert_eq!(h.app.state.workbench, "assembly_design");
}

#[test]
fn every_document_has_a_tab_and_the_title_marks_changes() {
    let mut h = Harness::new();
    assert!(h.find("Manifold | Demonstration *").is_some());
    h.key(Key::N, Modifiers::COMMAND);
    assert!(h.find("Manifold | Part1").is_some());
    assert_eq!(h.app.state.session.documents().count(), 2);
    h.click_on("Demonstration *");
    assert!(h.find("Manifold | Demonstration *").is_some());
}

#[test]
fn a_damaged_file_is_explained_and_changes_nothing() {
    let mut h = Harness::empty();
    let file = h.dir.path().join("broken.mfd");
    std::fs::write(&file, b"not a document").unwrap();
    let path = file.display().to_string();
    let args = Args::from([("path".to_owned(), path.clone().into())]);
    let error = h.app.execute("doc.open", &args).unwrap_err();
    assert!(
        error.contains("Could not open") && error.contains(&path),
        "{error}"
    );
    assert_eq!(h.app.state.session.documents().count(), 0);
    assert_eq!(h.app.state.notices.len(), 1);
}
