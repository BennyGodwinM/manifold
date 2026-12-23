//! Shortcuts, key bindings and the action-bar layout.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_cmd::{ActionBarLayout, KeyBindings, KeyError, Section, Shortcut, UserConfig, Workbench};
use serde_json::json;

fn keys() -> KeyBindings {
    let mut k = KeyBindings::new();
    k.set_default("file.save", "Ctrl+S").unwrap();
    k.set_default("file.open", "Ctrl+O").unwrap();
    k.set_default("view.tree", "F3").unwrap();
    k
}

#[test]
fn shortcut_is_normalised() {
    let s: Shortcut = " shift + CTRL + s ".parse().unwrap();
    assert_eq!(s.to_string(), "Ctrl+Shift+S");
    assert_eq!(s.modifier_count(), 2);
}

#[test]
fn plus_key_parses() {
    let s: Shortcut = "Ctrl++".parse().unwrap();
    assert_eq!((s.ctrl, s.key.as_str()), (true, "Plus"));
    assert_eq!("+".parse::<Shortcut>().unwrap().key, "Plus");
}

#[test]
fn bad_shortcuts_are_rejected() {
    assert_eq!("".parse::<Shortcut>(), Err(KeyError::Empty));
    assert!(matches!(
        "Ctrl".parse::<Shortcut>(),
        Err(KeyError::NoKey(_))
    ));
    assert!(matches!(
        "A+B".parse::<Shortcut>(),
        Err(KeyError::TwoKeys(_))
    ));
    assert!(matches!(
        "Ctrl+".parse::<Shortcut>(),
        Err(KeyError::NoKey(_))
    ));
}

#[test]
fn lookup_works_both_ways() {
    let k = keys();
    assert_eq!(k.command("ctrl+s"), Some("file.save"));
    assert_eq!(k.shortcut("view.tree").unwrap().to_string(), "F3");
    assert_eq!(k.command("F12"), None);
}

#[test]
fn bind_reports_conflicts() {
    let mut k = keys();
    let others = k.bind("file.open", "Ctrl+S").unwrap();
    assert_eq!(others, ["file.save"]);
    let conflicts = k.conflicts();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].1, ["file.open", "file.save"]);
}

#[test]
fn unbind_and_reset() {
    let mut k = keys();
    k.unbind("file.save");
    assert!(k.shortcut("file.save").is_none());
    assert_eq!(k.command("Ctrl+S"), None);
    k.reset("file.save");
    assert_eq!(k.command("Ctrl+S"), Some("file.save"));
    k.bind("file.open", "Alt+O").unwrap();
    k.reset_all();
    assert!(k.to_json().is_empty());
}

#[test]
fn binding_the_default_stores_nothing() {
    let mut k = keys();
    k.bind("file.save", "Ctrl+S").unwrap();
    assert!(k.to_json().is_empty());
}

#[test]
fn key_overrides_round_trip() {
    let mut k = keys();
    k.bind("file.save", "Alt+S").unwrap();
    k.unbind("view.tree");
    let mut again = keys();
    assert!(again.load_json(&k.to_json()).is_empty());
    assert_eq!(again.command("Alt+S"), Some("file.save"));
    assert!(again.shortcut("view.tree").is_none());
}

#[test]
fn unreadable_binding_is_kept() {
    let mut k = keys();
    let stored = json!({"file.save": 12});
    let warnings = k.load_json(stored.as_object().unwrap());
    assert_eq!(warnings.len(), 1);
    assert_eq!(k.command("Ctrl+S"), Some("file.save"));
    assert_eq!(k.to_json()["file.save"], json!(12));
}

fn layout() -> ActionBarLayout {
    ActionBarLayout {
        workbenches: vec![Workbench {
            id: "part".into(),
            label: "Part".into(),
            sections: vec![Section::new("std", "Standard", &["a", "b"])],
        }],
    }
}

#[test]
fn layout_round_trip() {
    let l = layout();
    let text = serde_json::to_string(&l).unwrap();
    assert_eq!(serde_json::from_str::<ActionBarLayout>(&text).unwrap(), l);
}

#[test]
fn layout_reports_unknown_commands() {
    assert_eq!(layout().unknown_commands(|c| c == "a"), ["b"]);
}

#[test]
fn customised_layout_is_saved_and_new_workbenches_appear() {
    let mut a = UserConfig::new(Default::default(), Default::default(), layout());
    assert!(a.to_json().get("action_bar").is_none());
    a.layout.workbenches[0].sections[0].commands.reverse();
    let text = a.to_json().to_string();

    let mut newer = layout();
    newer.workbenches.push(Workbench {
        id: "asm".into(),
        ..Default::default()
    });
    let mut b = UserConfig::new(Default::default(), Default::default(), newer);
    b.load_str(&text).unwrap();
    let part = b.layout.workbench("part").unwrap();
    assert_eq!(part.sections[0].commands, ["b", "a"]);
    assert!(b.layout.workbench("asm").is_some());
}
