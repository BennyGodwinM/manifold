//! Drives the whole shell headlessly: synthetic input in, widgets found
//! through the accessibility tree.

mod viewport;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TextureId, accesskit};
use mf_cmd::SettingValue;

use super::setup::load_config;
use super::*;
use crate::commands;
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
    time: f64,
}

impl Harness {
    fn new() -> Self {
        Self::with(None)
    }

    /// With a real renderer on a headless device.
    fn rendering() -> Self {
        let (device, queue) = mf_render::headless_device().unwrap();
        Self::with(Some(Gpu::new(device, queue, Box::new(Textures))))
    }

    fn with(gpu: Option<Gpu>) -> Self {
        let (mut config, _) = load_config(None).unwrap();
        config
            .settings
            .set("files.native_dialogs", SettingValue::Bool(false))
            .unwrap();
        let registry = commands::registry(&config.layout).unwrap();
        let viewport = Box::new(View3d::new(gpu, false));
        let app = App::new(AppState::new(config), registry, viewport, None);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Self {
            app,
            ctx,
            nodes: Vec::new(),
            time: 0.0,
        };
        harness.settle();
        harness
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
    h.click_on("Pocket.1");
    assert_eq!(h.app.state.tree.selection(), [9]);
    assert!(h.find("1 selected").is_some());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.state.tree.selection().is_empty());
}

#[test]
fn double_click_renames_a_node() {
    let mut h = Harness::new();
    let at = h.find("Hole.1").unwrap();
    h.double_click(at);
    h.key(Key::A, Modifiers::COMMAND);
    h.text("Bore.1");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.app.state.tree.node(10).unwrap().label, "Bore.1");
}

#[test]
fn action_bar_button_opens_the_pad_panel_and_ok_applies_it() {
    let mut h = Harness::new();
    h.click_on("Pad");
    assert!(h.app.state.panel.is_some());
    h.click_on("OK");
    assert!(h.app.state.panel.is_none());
    assert!(h.app.state.prompt.starts_with("Pad of length 20"));
}

#[test]
fn section_tabs_and_collapse_work() {
    let mut h = Harness::new();
    h.click_on("Refine");
    assert!(h.find("Chamfer").is_some());
    assert!(h.find("Pocket").is_none());
    h.click_on("Collapse the action bar");
    assert!(h.find("Chamfer").is_none());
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
    // The first row is the first registered command, "Open".
    h.click_on("Ctrl+O");
    assert!(h.app.prefs.capturing());
    h.key(Key::J, Modifiers::ALT);
    assert_eq!(h.app.state.config.keys.command("Alt+J"), Some("file.open"));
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
fn plus_adds_a_document_tab() {
    let mut h = Harness::new();
    h.key(Key::N, Modifiers::COMMAND);
    assert_eq!(h.app.state.documents, ["Part1", "Part2"]);
    assert!(h.find("Manifold | Part2").is_some());
}

#[test]
fn macro_recording_captures_commands() {
    let mut h = Harness::new();
    h.app.execute("tools.record_macro", &Args::new());
    h.key(Key::F3, Modifiers::NONE);
    assert!(
        h.app
            .registry
            .recorder()
            .script()
            .contains("view.toggle_tree")
    );
}
