#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_expr::{EvalError, Options, ParamType, ParameterSet, SetError, Source, Value};

use ParamType::{Length, Real};

fn set(formulas: &[(&str, &str)]) -> ParameterSet {
    let mut s = ParameterSet::new(Options::default());
    for (name, text) in formulas {
        s.add_formula(name, Length, text).unwrap();
    }
    s
}

fn number(s: &ParameterSet, name: &str) -> f64 {
    s.result(name).unwrap().unwrap().number
}

fn error(s: &ParameterSet, name: &str) -> String {
    s.result(name).unwrap().unwrap_err().to_string()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

#[test]
fn chain_and_diamond() {
    // Defined before what they use, to prove order does not matter.
    let mut s = set(&[
        ("top", "left + right"),
        ("left", "base * 2"),
        ("right", "base + 1mm"),
        ("base", "10mm"),
        ("other", "1mm"),
    ]);
    let order = s.order().unwrap();
    let at = |n: &str| order.iter().position(|x| *x == n).unwrap();
    assert!(at("base") < at("left") && at("base") < at("right"));
    assert!(at("left") < at("top") && at("right") < at("top"));
    assert_eq!(s.evaluate_all().len(), 5);
    assert_eq!(number(&s, "top"), 31.0);
    assert!(s.refresh().is_empty());

    s.set_formula("base", "20mm").unwrap();
    let done = s.refresh();
    assert_eq!(done.first().unwrap(), "base");
    assert_eq!(done.last().unwrap(), "top");
    assert_eq!(sorted(done), ["base", "left", "right", "top"]);
    assert_eq!(number(&s, "top"), 61.0);

    s.set_formula("left", "1mm").unwrap();
    assert_eq!(s.refresh(), ["left", "top"]);
    // 'left' no longer depends on 'base'.
    s.set_literal("base", Value::length(1.0)).unwrap();
    assert_eq!(sorted(s.refresh()), ["base", "right", "top"]);
}

#[test]
fn cycles_are_named() {
    let mut s = set(&[
        ("a", "b + 1mm"),
        ("b", "c"),
        ("c", "a"),
        ("d", "a"),
        ("x", "1mm"),
    ]);
    let cycle = s.order().unwrap_err();
    assert_eq!(*cycle.0, ["a", "b", "c"]);
    assert_eq!(cycle.to_string(), "a -> b -> c -> a");
    s.evaluate_all();
    for name in ["a", "b", "c"] {
        assert_eq!(error(&s, name), "circular definition: a -> b -> c -> a");
    }
    assert_eq!(error(&s, "d"), "depends on failed parameter a");
    assert_eq!(number(&s, "x"), 1.0);
    s.set_formula("c", "x").unwrap();
    s.refresh();
    assert_eq!(number(&s, "d"), 2.0);
    assert!(s.order().is_ok());
    // Closing a loop on itself.
    s.set_formula("x", "x + 1mm").unwrap();
    s.refresh();
    assert_eq!(error(&s, "x"), "circular definition: x -> x");
    assert_eq!(error(&s, "c"), "depends on failed parameter x");
}

#[test]
fn unknown_names_and_propagation() {
    let mut s = set(&[
        ("a", "missing * 2"),
        ("b", "a + 1mm"),
        ("c", "b"),
        ("z", "1mm / 0"),
    ]);
    s.evaluate_all();
    assert_eq!(error(&s, "a"), "unknown parameter missing");
    assert_eq!(error(&s, "b"), "depends on failed parameter a");
    assert_eq!(error(&s, "c"), "depends on failed parameter b");
    assert_eq!(error(&s, "z"), "/: division by zero");
    s.add_literal("missing", Length, Value::length(3.0))
        .unwrap();
    assert_eq!(sorted(s.refresh()), ["a", "b", "c", "missing"]);
    assert_eq!(number(&s, "c"), 7.0);
    s.remove("missing").unwrap();
    assert_eq!(sorted(s.refresh()), ["a", "b", "c"]);
    assert_eq!(error(&s, "a"), "unknown parameter missing");
    assert_eq!(s.len(), 4);
}

#[test]
fn types_are_enforced() {
    let mut s = set(&[("L", "30deg")]);
    s.evaluate_all();
    assert_eq!(
        error(&s, "L"),
        "L expects a length, the formula gives an angle"
    );
    assert!(matches!(
        s.result("L"),
        Some(Err(EvalError::Mismatch { .. }))
    ));
    assert!(
        s.add_literal("n", ParamType::Integer, Value::real(1.5))
            .is_err()
    );
    assert!(s.add_literal("r", Real, Value::real(f64::NAN)).is_err());
    assert!(s.set_literal("L", Value::angle(1.0)).is_err());
    assert!(matches!(
        s.add_formula("L", Real, "1"),
        Err(SetError::Duplicate(_))
    ));
    assert!(matches!(
        s.add_formula("a`b", Real, "1"),
        Err(SetError::InvalidName(_))
    ));
    let before = s.get("L").map(|(_, source)| source.clone());
    assert!(s.set_formula("L", "1 +").is_err());
    assert_eq!(s.get("L").map(|(_, source)| source.clone()), before);
    assert!(matches!(s.remove("nope"), Err(SetError::Unknown(_))));
}

#[test]
fn rename_rewrites_formulas() {
    let mut s = set(&[
        ("Wall", "2mm"),
        ("Pad", "2 * Wall + Wall"),
        ("Q", "Thick + 1mm"),
    ]);
    s.evaluate_all();
    s.rename("Wall", "Wall thickness").unwrap();
    let Some((_, Source::Formula(expr))) = s.get("Pad") else {
        panic!("formula expected")
    };
    assert_eq!(expr.to_string(), "2 * `Wall thickness` + `Wall thickness`");
    s.refresh();
    assert_eq!(number(&s, "Pad"), 6.0);
    assert!(s.get("Wall").is_none());
    assert!(s.rename("Pad", "Q").is_err());
    // A formula waiting for the new name picks it up.
    s.rename("Wall thickness", "Thick").unwrap();
    s.refresh();
    assert_eq!(number(&s, "Q"), 3.0);
    s.set_formula("Thick", "5mm").unwrap();
    assert_eq!(sorted(s.refresh()), ["Pad", "Q", "Thick"]);
}

#[test]
fn serde_round_trip_and_validation() {
    let mut s = set(&[("b", "a * 2")]);
    s.add_literal("a", Length, Value::length(0.1 + 0.2))
        .unwrap();
    s.add_literal("t", ParamType::String, Value::string("steel"))
        .unwrap();
    s.add_formula("on", ParamType::Boolean, "a > 0mm").unwrap();
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"formula\":\"a * 2\""), "{json}");
    let mut back: ParameterSet = serde_json::from_str(&json).unwrap();
    assert_eq!(back.to_data(), s.to_data());
    back.evaluate_all();
    assert_eq!(number(&back, "b"), (0.1 + 0.2) * 2.0);
    for (from, to) in [
        ("a * 2", "a *"),
        ("\"name\":\"a\"", "\"name\":\"b\""),
        ("\"type\":\"string\"", "\"type\":\"real\""),
    ] {
        let bad = json.replacen(from, to, 1);
        assert_ne!(bad, json);
        assert!(serde_json::from_str::<ParameterSet>(&bad).is_err(), "{bad}");
    }
}

#[test]
fn large_chain_and_large_cycle() {
    let mut s = ParameterSet::new(Options::default());
    s.add_formula("p0", Length, "1mm").unwrap();
    for i in 1..20_000 {
        s.add_formula(&format!("p{i}"), Length, &format!("p{} + 1mm", i - 1))
            .unwrap();
    }
    s.evaluate_all();
    assert_eq!(number(&s, "p19999"), 20_000.0);
    s.set_formula("p19990", "0mm").unwrap();
    assert_eq!(s.refresh().len(), 10);
    s.set_formula("p0", "p19999").unwrap();
    s.refresh();
    assert!(s.order().is_ok());
    s.set_formula("p19990", "p19989").unwrap();
    assert_eq!(s.order().unwrap_err().0.len(), 20_000);
    s.refresh();
    assert!(error(&s, "p5").starts_with("circular definition"));
}
