//! Independent review cases: values worked out by hand, separately from the
//! implementation's own tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_expr::{Dimension, Options, Value, evaluate, parse};

fn eval(text: &str, lookup: &dyn Fn(&str) -> Option<Value>) -> Result<Value, String> {
    let expr = parse(text, &Options::default()).map_err(|e| e.to_string())?;
    evaluate(&expr, lookup).map_err(|e| e.to_string())
}

fn params(name: &str) -> Option<Value> {
    match name {
        "x" => Some(Value::real(0.0)),
        "n" => Some(Value::real(4.0)),
        "L" => Some(Value::length(120.0)),
        "Wall" => Some(Value::length(3.0)),
        "h" => Some(Value::length(2.0)),
        _ => None,
    }
}

fn number(text: &str) -> f64 {
    eval(text, &params)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .number
}

#[test]
fn guards_protect_the_untaken_branch() {
    // x = 0: the division is never carried out.
    assert_eq!(number("if(x == 0, 0mm, L / x)"), 0.0);
    assert_eq!(number("if(n == 0, 0mm, L / n)"), 30.0);
    let v = eval("x != 0 and 1 / x > 2", &params).unwrap();
    assert_eq!(v.number, 0.0);
    let v = eval("x == 0 or 1 / x > 2", &params).unwrap();
    assert_eq!(v.number, 1.0);
    // Without the guard the same division is an error.
    assert!(
        eval("L / x", &params)
            .unwrap_err()
            .contains("division by zero")
    );
}

#[test]
fn branches_must_still_agree_in_dimension() {
    // The angle branch is not taken, but a length-or-angle result is a mistake
    // whatever x is.
    let e = eval("if(x == 0, 5mm, 30deg)", &params).unwrap_err();
    assert!(e.contains("length") && e.contains("angle"), "{e}");
}

#[test]
fn typical_design_formulas() {
    // 2 * 3 + 5 = 11 mm.
    let v = eval("2 * Wall + 5mm", &params).unwrap();
    assert_eq!((v.number, v.dimension), (11.0, Dimension::LENGTH));
    // Pitch of 4 holes over 120 mm with 3 mm margins: (120 - 6) / 3 = 38.
    assert_eq!(number("(L - 2 * Wall) / (n - 1)"), 38.0);
    // Chord of a 60 degree arc of radius 10 mm: 2 r sin(30 deg) = 10.
    assert!((number("2 * 10mm * sin(60deg / 2)") - 10.0).abs() < 1e-12);
    // 1 in = 25.4 mm; 1 ft = 304.8 mm.
    assert!((number("1ft - 12in")).abs() < 1e-9);
    // Steel plate 100 x 50 x 2 mm at 7850 kg/m3: 0.0785 kg.
    let v = eval("100mm * 50mm * 2mm * 7850kg/m3", &params).unwrap();
    assert!((v.number - 0.0785).abs() < 1e-12, "{}", v.number);
}

#[test]
fn unit_or_parameter_is_never_guessed() {
    // `h` is both the hour and a parameter here.
    let e = eval("5mm/h", &params).unwrap_err();
    assert!(e.to_lowercase().contains("ambiguous"), "{e}");
    // With spaces it is a division by the parameter: 5 / 2 (dimensionless).
    let v = eval("5mm / h", &params).unwrap();
    assert_eq!((v.number, v.dimension), (2.5, Dimension::NONE));
}

#[test]
fn long_sums_and_deep_nesting() {
    let sum = (1..=1000)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(" + ");
    assert_eq!(number(&sum), 500_500.0);
    let deep = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
    assert!(parse(&deep, &Options::default()).is_err());
}
