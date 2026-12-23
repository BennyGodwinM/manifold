use mf_cmd::Args;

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
        AppState::new(config),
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
        assert!(icons::exists(&meta.icon), "{}", meta.icon);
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
    let selected = |s: &AppState| -> Vec<u32> {
        let parts = s.scene.instances().iter();
        parts.filter(|i| i.selected).map(|i| i.pick_id).collect()
    };
    for expected in [1, 2, 3, 4, 5, 6, 1] {
        r.execute("edit.select", &mut s, &Args::new()).unwrap();
        assert_eq!(selected(&s), [expected]);
    }
    r.execute("edit.deselect", &mut s, &Args::new()).unwrap();
    assert!(selected(&s).is_empty());
}

#[test]
fn open_and_save_ask_for_a_file_or_take_a_path() {
    let (r, mut s) = parts();
    r.execute("file.save", &mut s, &Args::new()).unwrap();
    assert_eq!(s.dialog.take(), Some(crate::files::DialogKind::Save));
    let args = Args::from([("path".to_owned(), Value::from("a.mfd"))]);
    r.execute("file.open", &mut s, &args).unwrap();
    assert_eq!(s.dialog, None);
    assert!(s.prompt.ends_with("a.mfd"));
}
