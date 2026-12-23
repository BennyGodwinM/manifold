//! Settings validation and JSON behaviour.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_cmd::value::{format_color, parse_color};
use mf_cmd::{SettingDef, SettingError, SettingValue, Settings, UserConfig};
use serde_json::{Value, json};

fn sample() -> Settings {
    let mut s = Settings::new();
    for def in [
        SettingDef::bool("a.flag", "A", "Flag", true),
        SettingDef::int("a.count", "A", "Count", 3, 0, 10),
        SettingDef::float("a.size", "A", "Size", 2.5, 1.0, 4.0),
        SettingDef::text("a.name", "A", "Name", "x"),
        SettingDef::color("a.color", "A", "Colour", [1, 2, 3, 255]),
        SettingDef::choice("a.mode", "A", "Mode", "one", &["one", "two"]),
    ] {
        s.define(def).unwrap();
    }
    s
}

fn map(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn defaults_are_returned() {
    let s = sample();
    assert_eq!(s.get_bool("a.flag"), Some(true));
    assert_eq!(s.get_int("a.count"), Some(3));
    assert_eq!(s.get_float("a.size"), Some(2.5));
    assert_eq!(s.get_str("a.name"), Some("x"));
    assert_eq!(s.get_color("a.color"), Some([1, 2, 3, 255]));
    assert_eq!(s.get_str("a.mode"), Some("one"));
}

#[test]
fn unknown_id_is_rejected() {
    let mut s = sample();
    assert_eq!(s.get("nope"), None);
    let r = s.set("nope", SettingValue::Bool(true));
    assert_eq!(r, Err(SettingError::Unknown("nope".into())));
    assert!(s.reset("nope").is_err());
}

#[test]
fn duplicate_definition_is_rejected() {
    let mut s = sample();
    let r = s.define(SettingDef::bool("a.flag", "A", "Again", false));
    assert_eq!(r, Err(SettingError::Duplicate("a.flag".into())));
}

#[test]
fn invalid_default_is_rejected() {
    let mut s = Settings::new();
    assert!(s.define(SettingDef::int("i", "A", "I", 20, 0, 10)).is_err());
}

#[test]
fn wrong_type_is_rejected() {
    let mut s = sample();
    assert!(s.set("a.flag", SettingValue::Int(1)).is_err());
    assert_eq!(s.get_bool("a.flag"), Some(true));
}

#[test]
fn integer_range_is_enforced() {
    let mut s = sample();
    assert!(s.set("a.count", SettingValue::Int(11)).is_err());
    assert!(s.set("a.count", SettingValue::Int(-1)).is_err());
    assert!(s.set("a.count", SettingValue::Int(10)).is_ok());
}

#[test]
fn float_range_and_finiteness_are_enforced() {
    let mut s = sample();
    assert!(s.set("a.size", SettingValue::Float(0.5)).is_err());
    assert!(s.set("a.size", SettingValue::Float(f64::NAN)).is_err());
    assert!(s.set("a.size", SettingValue::Float(f64::INFINITY)).is_err());
    assert!(s.set("a.size", SettingValue::Float(4.0)).is_ok());
}

#[test]
fn choice_must_be_listed() {
    let mut s = sample();
    assert!(
        s.set("a.mode", SettingValue::Choice("three".into()))
            .is_err()
    );
    assert!(s.set("a.mode", SettingValue::Choice("two".into())).is_ok());
    assert_eq!(s.get_str("a.mode"), Some("two"));
}

#[test]
fn revision_counts_real_changes_only() {
    let mut s = sample();
    let start = s.revision();
    s.set("a.count", SettingValue::Int(3)).unwrap();
    assert_eq!(s.revision(), start);
    s.set("a.count", SettingValue::Int(4)).unwrap();
    assert_eq!(s.revision(), start + 1);
    s.reset("a.count").unwrap();
    assert_eq!(s.revision(), start + 2);
}

#[test]
fn reset_one_and_all() {
    let mut s = sample();
    s.set("a.count", SettingValue::Int(4)).unwrap();
    s.set("a.flag", SettingValue::Bool(false)).unwrap();
    s.reset("a.count").unwrap();
    assert_eq!(s.get_int("a.count"), Some(3));
    assert!(s.is_modified("a.flag"));
    s.reset_all();
    assert_eq!(s.get_bool("a.flag"), Some(true));
}

#[test]
fn json_round_trip_keeps_unknown_keys() {
    let mut s = sample();
    let warnings = s.load_json(&map(json!({"a.count": 7, "future.key": {"x": 1}})));
    assert!(warnings.is_empty());
    assert_eq!(s.get_int("a.count"), Some(7));
    assert_eq!(s.get_bool("a.flag"), Some(true));
    let out = s.to_json();
    assert_eq!(out["future.key"], json!({"x": 1}));
    assert_eq!(out["a.count"], json!(7));
    assert!(!out.contains_key("a.flag"));
}

#[test]
fn invalid_stored_value_falls_back_and_is_kept() {
    let mut s = sample();
    let warnings = s.load_json(&map(json!({"a.count": "lots", "a.size": 99.0})));
    assert_eq!(warnings.len(), 2);
    assert_eq!(s.get_int("a.count"), Some(3));
    assert_eq!(s.to_json()["a.count"], json!("lots"));
    s.set("a.count", SettingValue::Int(5)).unwrap();
    assert_eq!(s.to_json()["a.count"], json!(5));
}

#[test]
fn late_definition_picks_up_stored_value() {
    let mut s = Settings::new();
    s.load_json(&map(json!({"late": 8})));
    s.define(SettingDef::int("late", "A", "Late", 1, 0, 10))
        .unwrap();
    assert_eq!(s.get_int("late"), Some(8));
}

#[test]
fn colour_text_form() {
    assert_eq!(format_color([0, 128, 255, 10]), "#0080ff0a");
    assert_eq!(parse_color("#0080FF"), Some([0, 128, 255, 255]));
    assert_eq!(parse_color("0080ff0a"), Some([0, 128, 255, 10]));
    assert_eq!(parse_color("#12"), None);
    assert_eq!(parse_color("#zzzzzz"), None);
    assert_eq!(parse_color("#é0000"), None);
}

#[test]
fn config_file_round_trip() {
    let dir = std::env::temp_dir().join(format!("mf-cmd-test-{}", std::process::id()));
    let mut a = UserConfig::new(sample(), Default::default(), Default::default());
    a.settings
        .set("a.color", SettingValue::Color([9, 8, 7, 6]))
        .unwrap();
    a.keys.bind("cmd.x", "Ctrl+K").unwrap();
    a.save(&dir).unwrap();
    a.save(&dir).unwrap();
    let mut b = UserConfig::new(sample(), Default::default(), Default::default());
    assert!(b.load(&dir).unwrap().is_empty());
    assert_eq!(b.settings.get_color("a.color"), Some([9, 8, 7, 6]));
    assert_eq!(b.keys.command("ctrl+K"), Some("cmd.x"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn config_missing_file_is_fine_and_bad_json_is_an_error() {
    let mut c = UserConfig::new(sample(), Default::default(), Default::default());
    let none = std::env::temp_dir().join("mf-cmd-test-does-not-exist");
    assert!(c.load(&none).unwrap().is_empty());
    assert!(c.load_str("{ not json").is_err());
    assert!(c.load_str("[1]").is_err());
}

#[test]
fn config_keeps_unknown_top_level_entries() {
    let mut c = UserConfig::new(sample(), Default::default(), Default::default());
    c.load_str(r#"{"plugins": [1, 2]}"#).unwrap();
    assert_eq!(c.to_json()["plugins"], json!([1, 2]));
}
