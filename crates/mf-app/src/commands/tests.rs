use mf_cmd::Args;
use serde_json::Value;

use super::*;
use crate::defaults;
use crate::icons;

fn parts() -> (Registry, AppState) {
    let config = mf_cmd::UserConfig::new(
        defaults::settings().unwrap(),
        Default::default(),
        defaults::action_bar(),
    );
    (
        registry(&defaults::action_bar()).unwrap(),
        AppState::new(config, None),
    )
}

#[test]
fn layout_and_shortcuts_name_registered_commands() {
    let (r, _) = parts();
    let known = |id: &str| r.meta(id).is_some();
    assert!(defaults::action_bar().unknown_commands(known).is_empty());
    for (id, shortcut) in defaults::SHORTCUTS {
        assert!(known(id), "{id}");
        assert!(shortcut.parse::<mf_cmd::Shortcut>().is_ok(), "{shortcut}");
    }
    for meta in r.list() {
        assert!(icons::exists(&meta.icon), "{}: {}", meta.id, meta.icon);
    }
}

#[test]
fn every_session_command_is_registered_and_every_button_is_callable() {
    let (r, mut s) = parts();
    for command in mf_session::command_table() {
        assert!(r.meta(&command.meta.id).is_some(), "{}", command.meta.id);
    }
    r.execute("doc.new_part", &mut s, &Args::new()).unwrap();
    let layout = defaults::action_bar();
    let buttons: Vec<&String> = layout
        .workbenches
        .iter()
        .flat_map(|w| &w.sections)
        .flat_map(|section| &section.commands)
        .collect();
    for id in buttons {
        assert!(r.meta(id).is_some(), "{id}");
        assert!(r.enabled(id, &s), "{id}");
        // It runs, or explains why it cannot; it is never a stub.
        let result = r.execute(id, &mut s, &Args::new());
        if let Err(e) = result {
            assert!(!e.to_string().contains("planned"), "{id}: {e}");
        }
        crate::panel::cancel(&mut s);
    }
    for (_, _, _, (id, ..)) in parts::PLANNED {
        assert!(!r.enabled(id, &s), "{id}");
        assert!(
            !layout
                .workbenches
                .iter()
                .flat_map(|w| &w.sections)
                .any(|x| x.commands.iter().any(|c| c == id))
        );
    }
}

#[test]
fn theme_switch_and_tree_toggle_change_settings() {
    let (r, mut s) = parts();
    r.execute("view.switch_theme", &mut s, &Args::new())
        .unwrap();
    assert_eq!(s.theme(), "light");
    r.execute("view.toggle_tree", &mut s, &Args::new()).unwrap();
    assert!(!s.flag("tree.visible"));
}

#[test]
fn select_without_an_id_walks_through_the_parts() {
    let (r, mut s) = parts();
    r.execute("doc.new_part", &mut s, &Args::new()).unwrap();
    for kind in ["prim.block", "prim.sphere"] {
        let args = Args::from([("kind".to_owned(), Value::from(kind))]);
        r.execute("feature.insert", &mut s, &args).unwrap();
    }
    let mut seen = Vec::new();
    for _ in 0..3 {
        r.execute("edit.select", &mut s, &Args::new()).unwrap();
        assert_eq!(s.selection().len(), 1);
        seen.push(s.selection()[0]);
    }
    assert_eq!(seen[0], seen[2]);
    assert_ne!(seen[0], seen[1]);
    r.execute("edit.deselect", &mut s, &Args::new()).unwrap();
    assert!(s.selection().is_empty());
}

#[test]
fn open_and_save_ask_for_a_file_without_a_path() {
    use crate::files::Purpose;
    let (r, mut s) = parts();
    r.execute("doc.new_part", &mut s, &Args::new()).unwrap();
    r.execute("doc.save", &mut s, &Args::new()).unwrap();
    assert_eq!(s.request.take().map(|q| q.purpose), Some(Purpose::SaveAs));
    r.execute("doc.open", &mut s, &Args::new()).unwrap();
    assert_eq!(s.request.take().map(|q| q.purpose), Some(Purpose::Open));
    let args = Args::from([("path".to_owned(), Value::from("no-such-file.mfd"))]);
    let error = r.execute("doc.open", &mut s, &args).unwrap_err();
    assert!(error.to_string().contains("no-such-file.mfd"), "{error}");
}
