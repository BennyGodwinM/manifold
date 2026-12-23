#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{failure, value};
use mf_expr::{Dimension, EvalError, Options, ParamType, ParameterSet, Value, evaluate, parse};

fn with(text: &str, names: &[(&str, Value)]) -> Result<Value, EvalError> {
    let expr = parse(text, &Options::default()).unwrap_or_else(|e| panic!("{text}: {e}"));
    evaluate(&expr, &|n| {
        names.iter().find(|p| p.0 == n).map(|p| p.1.clone())
    })
}

#[test]
fn guards_do_not_run_what_they_guard() {
    let zero = [("x", Value::real(0.0)), ("L", Value::length(10.0))];
    for (text, expected) in [
        ("if(x == 0, 0mm, L / x)", Value::length(0.0)),
        ("if(x != 0, L / x, 0mm)", Value::length(0.0)),
        ("x != 0 and 1/x > 2", Value::boolean(false)),
        ("x == 0 or 1/x > 2", Value::boolean(true)),
        ("x != 0 and 1/x > 2 and ln(x) > 0", Value::boolean(false)),
        (
            "if(x == 0, if(x > 0, ln(x), 2), sqrt(x - 1))",
            Value::integer(2),
        ),
        (
            "if(x > 0, if(ln(x) > 0, 1/x, sqrt(x - 2)), 3)",
            Value::integer(3),
        ),
        ("if(x == 0, 1mm, L^(1/x))", Value::length(1.0)),
    ] {
        assert_eq!(with(text, &zero), Ok(expected), "{text}");
    }
}

#[test]
fn code_not_run_is_still_checked() {
    for (text, message) in [
        (
            "if(true, 1mm, 30deg)",
            "if: cannot combine a length and an angle",
        ),
        (
            "if(false, 1mm, 30deg)",
            "if: cannot combine an angle and a length",
        ),
        ("if(true, 1, if(false, 1mm, 2mm))", "if: cannot combine"),
        ("if(true, 1, 1/0 * 1mm)", "if: cannot combine"),
        ("if(true, 1mm, 2mm + 30deg)", "+: cannot combine"),
        ("if(true, 1mm, sin(1) * 1mm)", "sin: needs an angle"),
        ("if(true, 1mm, \"a\")", "the branches give"),
        ("if(true, 1, nope)", "unknown parameter nope"),
        ("if(false, nope, 1)", "unknown parameter nope"),
        ("false and nope", "unknown parameter nope"),
        ("true or 5", "or: needs a true/false value"),
        ("false and 1mm > 1s", ">: cannot combine"),
    ] {
        let got = failure(text);
        assert!(got.contains(message), "{text}: {got}");
    }
    assert_eq!(value("if(true, 1mm, sqrt(-1mm^2))").number, 1.0);
}

#[test]
fn guards_in_a_set_ignore_failed_parameters() {
    let mut s = ParameterSet::new(Options::default());
    s.add_formula("x", ParamType::Real, "0").unwrap();
    s.add_formula("bad", ParamType::Length, "1mm / x").unwrap();
    s.add_formula("g", ParamType::Length, "if(x == 0, 0mm, bad)")
        .unwrap();
    s.add_formula("h2", ParamType::Boolean, "x != 0 and bad > 1mm")
        .unwrap();
    s.add_formula("used", ParamType::Length, "if(x == 0, bad, 0mm)")
        .unwrap();
    s.evaluate_all();
    assert_eq!(s.result("g").unwrap().unwrap().number, 0.0);
    assert_eq!(s.result("h2").unwrap().unwrap().number, 0.0);
    assert_eq!(
        s.result("used").unwrap(),
        Err(&EvalError::FailedDependency("bad".into()))
    );
}

#[test]
fn compound_unit_against_parameter() {
    let speed = Dimension([1, 0, 0, -1]);
    // No parameter of that name: a unit.
    assert_eq!(with("5mm/h", &[]).unwrap().dimension, speed);
    let h = [("h", Value::real(2.0)), ("mm", Value::real(3.0))];
    let error = with("5mm/h", &h).unwrap_err().to_string();
    assert_eq!(
        error,
        "5mm/h is ambiguous: h is also a parameter; write 5mm / h to use the parameter, \
         or rename it"
    );
    // Spaced it is arithmetic, and a lone suffix is always the unit.
    assert_eq!(with("5mm / h", &h), Ok(Value::length(2.5)));
    assert_eq!(with("5mm", &h), Ok(Value::length(5.0)));
    assert_eq!(with("5h", &h).unwrap().dimension, Dimension::TIME);
    for (text, name, spaced) in [
        ("5kg/m3", "m3", "5kg / m^3"),
        ("5kg/m^3", "m", "5kg / m^3"),
        ("2kg*m/s^2", "s", "2kg*m / s^2"),
        ("2mm*mm", "mm", "2mm * mm"),
        ("if(true, 1, 5mm/h / 1mm)", "h", "5mm / h"),
        ("false and 5mm/h > 0mm/s", "h", "5mm / h"),
    ] {
        let got = with(text, &[(name, Value::real(1.0))])
            .unwrap_err()
            .to_string();
        assert!(got.contains(&format!("write {spaced} to")), "{text}: {got}");
    }
    // `m1` is never a unit power, so it stays a parameter.
    let m1 = [("m1", Value::real(2.0))];
    assert_eq!(with("4kg/m1", &m1).unwrap().number, 2.0);
}

#[test]
fn set_notices_names_appearing_and_going() {
    let mut s = ParameterSet::new(Options::default());
    let speed = ParamType::Quantity(Dimension([1, 0, 0, -1]));
    s.add_formula("v", speed, "5mm/h").unwrap();
    s.add_formula("other", ParamType::Length, "1mm").unwrap();
    s.evaluate_all();
    assert!(s.result("v").unwrap().is_ok());
    let ambiguous =
        |s: &ParameterSet| matches!(s.result("v"), Some(Err(EvalError::Ambiguous { .. })));
    s.add_formula("h", ParamType::Real, "2").unwrap();
    assert_eq!(s.refresh(), ["v", "h"]);
    assert!(ambiguous(&s));
    // Changing the value of h is no concern of v's.
    s.set_formula("h", "3").unwrap();
    assert_eq!(s.refresh(), ["h"]);
    s.rename("h", "height").unwrap();
    s.refresh();
    assert!(s.result("v").unwrap().is_ok());
    s.rename("other", "h").unwrap();
    s.refresh();
    assert!(ambiguous(&s));
    s.remove("h").unwrap();
    assert_eq!(s.refresh(), ["v"]);
    assert!(s.result("v").unwrap().is_ok());
    // A new formula without the unit forgets the clash.
    s.set_formula("v", "1mm/s").unwrap();
    s.add_formula("h", ParamType::Real, "1").unwrap();
    s.refresh();
    assert!(s.result("v").unwrap().is_ok());
}

#[test]
fn long_flat_chains() {
    let names: Vec<String> = (1..=1000).map(|i| format!("a{i}")).collect();
    let o = Options::default();
    let one = |_: &str| Some(Value::real(1.0));
    for (join, expected) in [(" + ", 1000.0), (" * ", 1.0), (" - ", -998.0)] {
        let text = names.join(join);
        let mut expr = parse(&text, &o).unwrap();
        assert_eq!(expr.to_string(), text);
        assert_eq!(parse(&text, &o).unwrap(), expr.clone());
        assert_eq!(expr.references().len(), 1000);
        assert_eq!(evaluate(&expr, &one).unwrap().number, expected);
        expr.rename("a1000", "z");
        assert!(expr.to_string().ends_with('z'));
        assert!(!format!("{expr:?}").is_empty());
    }
    let logic = vec!["true"; 1000].join(" and ");
    assert_eq!(value(&logic), Value::boolean(true));
    let mixed = format!("if(false, {}, 1)", names.join(" + "));
    assert_eq!(
        with(&mixed, &[]).unwrap_err().to_string(),
        "unknown parameter a1"
    );
    let parens = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
    let error = parse(&parens, &o).unwrap_err();
    assert!(error.message.contains("nested too deeply"), "{error}");
}
