//! The viewport, translation, clipboard and file browser through the whole app.

use egui::{Event, Key, Modifiers, PointerButton};
use mf_cmd::Args;

use super::Harness;
use crate::test_dir::TestDir;

#[test]
fn no_user_visible_text_is_missing_from_the_string_table() {
    let mut h = Harness::new();
    // The main window with both workbenches, a panel, help and the log.
    for command in [
        "part.block",
        "app.help",
        "app.show_log",
        "view.toggle_stats",
        "edit.select",
        "tools.record_macro",
    ] {
        let _ = h.app.execute(command, &Args::new());
        h.settle();
    }
    h.app.state.crash = Some(crate::diag::CrashNotice {
        path: "crash.json".into(),
        report: None,
    });
    h.settle();
    for command in [
        "measure.mass_properties",
        "workbench.assembly_design",
        "doc.close",
        "app.confirm_cancel",
        "doc.open",
        "doc.save_as",
    ] {
        let _ = h.app.execute(command, &Args::new());
        h.settle();
    }
    h.app.state.confirm = Some(crate::layout::dialogs::Confirm::Delete(Vec::new()));
    h.app.state.recovery = vec![crate::layout::dialogs::Recoverable {
        path: Some("part.mfd".into()),
        journal: "part.mfd.recover".into(),
    }];
    h.app.state.notify("text".to_owned());
    h.settle();
    // Every label a panel or the tree can show.
    for schema in h.app.state.session.features().schemas() {
        let labels = schema.params.iter().map(|p| &p.label_key);
        for key in labels.chain([&schema.label_key]) {
            assert_ne!(&crate::strings::tr(key), key);
        }
    }
    // Every Preferences page and the search results.
    h.app.state.confirm = None;
    h.app.state.recovery.clear();
    let _ = h.app.execute("app.preferences", &Args::new());
    let pages: std::collections::BTreeSet<String> = h
        .app
        .state
        .config
        .settings
        .defs()
        .iter()
        .map(|d| d.category.clone())
        .collect();
    h.app.state.crash = None;
    h.app.state.help_open = false;
    h.app.state.log_open = false;
    crate::panel::cancel(&mut h.app.state);
    for page in pages.iter().map(String::as_str).chain(["Key bindings"]) {
        h.app.prefs.open_page(page);
        h.settle();
        assert!(h.find(page).is_some(), "page {page} not listed");
    }
    h.app.prefs.search("o");
    h.settle();
    let missing = crate::strings::missing();
    assert!(missing.is_empty(), "no text for: {missing:?}");
    let shown: Vec<&String> = h
        .nodes
        .iter()
        .map(|n| &n.0)
        .filter(|n| {
            ["ui.", "cmd.", "setting.", "choice.", "category."]
                .iter()
                .any(|p| n.starts_with(p))
        })
        .collect();
    assert!(shown.is_empty(), "keys on screen: {shown:?}");
}

#[test]
fn the_translation_template_holds_the_whole_interface() {
    let _ = Harness::new();
    let template = mf_diag::i18n::export_template().unwrap();
    let strings: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&template).unwrap();
    for (key, english) in [
        ("cmd.doc.save.label", "Save"),
        ("cmd.view.fit_all.tooltip", "Fit the model in the view"),
        ("setting.nav.preset.label", "Mouse preset"),
        ("category.Navigation", "Navigation"),
        ("choice.catia", "catia"),
        ("ui.status.selected", "{count} selected"),
        ("bench.part_design", "Part Design"),
        ("section.part_design.model", "Model"),
    ] {
        assert_eq!(strings.get(key).map(String::as_str), Some(english), "{key}");
    }
    let dir = TestDir::new();
    let file = dir.path().join("strings.template.json");
    std::fs::write(&file, &template).unwrap();
    assert!(std::fs::metadata(file).unwrap().len() > 4096);
}

#[test]
fn an_idle_viewport_does_not_render_again() {
    let Some(mut h) = Harness::rendering() else {
        return;
    };
    h.wait();
    let renders = h.app.viewport.renders();
    assert!(renders > 0 && h.app.viewport.ready());
    for _ in 0..50 {
        h.frame(Vec::new());
    }
    assert_eq!(h.app.viewport.renders(), renders);
    // A change of scene, camera or setting renders once it is noticed.
    for command in ["edit.select", "view.toggle_projection"] {
        let before = h.app.viewport.renders();
        h.app.execute(command, &Args::new()).unwrap();
        h.settle();
        assert_eq!(h.app.viewport.renders(), before + 1, "{command}");
    }
}

#[test]
fn clicking_parts_in_the_view_selects_them() {
    let Some(mut h) = Harness::rendering() else {
        return;
    };
    h.wait();
    let selected = |h: &Harness| h.app.state.selection().len();
    let centre = h.find("3-D viewport").unwrap();
    // Walk outwards from the middle until a part is under the pointer.
    let hit = (0..40)
        .map(|i| centre + egui::vec2(f32::from(i as u8) * 12.0, 0.0))
        .find(|&at| {
            h.click(at);
            selected(&h) > 0
        })
        .expect("no part along the middle");
    assert_eq!(selected(&h), 1);
    assert!(h.find("1 selected").is_some());
    h.click(hit);
    assert_eq!(selected(&h), 1);
    let corner = centre + egui::vec2(700.0, -300.0);
    h.click(corner);
    assert_eq!(selected(&h), 0);
}

#[test]
fn the_middle_button_pans_and_the_wheel_zooms() {
    let Some(mut h) = Harness::rendering() else {
        return;
    };
    h.settle();
    let centre = h.find("3-D viewport").unwrap();
    let before = h.app.state.view.camera;
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Middle,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![Event::PointerMoved(centre)]);
    h.frame(vec![button(centre, true)]);
    let to = centre + egui::vec2(80.0, 30.0);
    h.frame(vec![Event::PointerMoved(to)]);
    h.frame(vec![button(to, false)]);
    let panned = h.app.state.view.camera;
    assert!((panned.eye - before.eye).length() > 1.0);
    assert_eq!(panned.orientation, before.orientation);
    h.frame(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    }]);
    assert!(h.app.state.view.camera.distance < panned.distance);
}

#[test]
fn pasting_reaches_the_search_field() {
    let mut h = Harness::new();
    h.key(Key::F, Modifiers::COMMAND);
    h.frame(vec![Event::Paste("prefer".to_owned())]);
    h.settle();
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.app.state.prefs_open);
}

#[test]
fn the_file_browser_saves_to_the_chosen_name() {
    let dir = TestDir::new();
    let mut h = Harness::new();
    let old = dir.path().join("old.mfd").display().to_string();
    h.run("doc.save_as", serde_json::json!({"path": old}));
    h.app.execute("doc.save_as", &Args::new()).unwrap();
    h.settle();
    h.text("bracket");
    h.key(Key::Enter, Modifiers::NONE);
    let saved = h.app.state.session.active().unwrap().path();
    assert_eq!(saved, Some(dir.path().join("bracket.mfd").as_path()));
}

#[test]
fn every_new_setting_has_its_documented_default() {
    let settings = crate::defaults::settings().unwrap();
    for (id, expected) in [
        ("view.projection", "perspective"),
        ("select.toggle_modifier", "ctrl"),
        ("render.samples", "4"),
        ("nav.preset", "catia"),
        ("nav.pivot", "model"),
        ("log.level", "info"),
        ("ui.language", "en"),
    ] {
        assert_eq!(settings.get_str(id), Some(expected), "{id}");
    }
    for id in [
        "view.fit_on_standard",
        "view.stats_overlay",
        "render.grid",
        "nav.invert_rotate_x",
        "nav.invert_rotate_y",
        "nav.invert_pan",
        "nav.invert_wheel",
        "nav.invert_drag_zoom",
    ] {
        assert_eq!(settings.get_bool(id), Some(false), "{id}");
    }
    for id in [
        "view.hover_highlight",
        "render.edges",
        "files.native_dialogs",
        "files.auto_design_mode",
    ] {
        assert_eq!(settings.get_bool(id), Some(true), "{id}");
    }
    // Every definition is within its own limits and has English text.
    for def in settings.defs() {
        assert_eq!(def.kind.check(&def.default), Ok(()), "{}", def.id);
        assert!(!def.label.is_empty(), "{}", def.id);
    }
    assert_eq!(settings.get_float("view.animation_ms"), Some(250.0));
    assert_eq!(settings.get_int("files.recent_max"), Some(8));
}

#[test]
fn saving_stores_a_thumbnail_of_the_view() {
    let Some(mut h) = Harness::rendering() else {
        return;
    };
    h.wait();
    let file = h.dir.path().join("thumb.mfd");
    h.run(
        "doc.save_as",
        serde_json::json!({"path": file.display().to_string()}),
    );
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.windows(8).any(|w| w == b"\x89PNG\r\n\x1a\n"));
}
