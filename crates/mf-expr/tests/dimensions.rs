#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{close, failure, value};
use mf_expr::{Dimension, DisplayUnits, Options, ParamType, Value, evaluate, parse};
use std::f64::consts::PI;

const AREA: Dimension = Dimension([2, 0, 0, 0]);

#[test]
fn arithmetic_with_units() {
    close("2mm + 1in", 27.4, Dimension::LENGTH);
    close("10mm * 5mm", 50.0, AREA);
    close("sqrt(100mm^2)", 10.0, Dimension::LENGTH);
    close("(100mm^2)^0.5", 10.0, Dimension::LENGTH);
    close("(8mm^3)^(1/3)", 2.0, Dimension::LENGTH);
    close("sin(30deg)", 0.5, Dimension::NONE);
    close("90deg + 1rad", PI / 2.0 + 1.0, Dimension::ANGLE);
    close("atan2(1mm, 1mm)", PI / 4.0, Dimension::ANGLE);
    close("2700 kg/m3 * 0.001 m^3", 2.7, Dimension::MASS);
    close("10mm * (90deg / 1rad)", 5.0 * PI, Dimension::LENGTH);
    close("10mm / 2mm", 5.0, Dimension::NONE);
    close("1h + 30min", 5400.0, Dimension::TIME);
}

#[test]
fn mismatches_are_named() {
    let cases = [
        (
            "sin(0.5)",
            "sin: needs an angle, not a number; write a unit, as in 30deg or 0.5rad",
        ),
        ("cos(1mm)", "cos: needs an angle, not a length"),
        ("5mm + 30deg", "+: cannot combine a length and an angle"),
        ("5mm - 1", "-: cannot combine a length and a number"),
        ("1mm < 1kg", "<: cannot combine a length and a mass"),
        ("min(1mm, 1s)", "min: cannot combine a length and a time"),
        ("max(1, 1mm)", "max: cannot combine a number and a length"),
        ("atan2(1mm, 1)", "atan2: cannot combine"),
        ("asin(1mm)", "asin: needs a number, not a length"),
        ("exp(1mm)", "exp: needs a number, not a length"),
        ("ln(1deg)", "ln: needs a number, not an angle"),
        ("sqrt(1mm)", "sqrt: a length has no square root"),
        ("(2mm)^1.5", "no whole-number dimension"),
        ("2^(1mm)", "the exponent must be a number, not a length"),
        ("floor(2.5mm)", "floor: give the step"),
        ("if(true, 1mm, 30deg)", "if: cannot combine"),
        ("true + 1", "+: needs a number, not a true/false value"),
        ("1 and true", "and: needs a true/false value"),
        ("\"a\" == 1", "cannot compare text with a number"),
        ("\"a\" < \"b\"", "<: needs a number, not text"),
    ];
    for (text, message) in cases {
        let got = failure(text);
        assert!(got.contains(message), "{text}: {got}");
    }
}

#[test]
fn numeric_errors_name_the_operation() {
    let cases = [
        ("1 / 0", "/: division by zero"),
        ("1mm / 0mm", "/: division by zero"),
        ("mod(1, 0)", "mod: division by zero"),
        ("0^-1", "^: division by zero"),
        ("sqrt(-1)", "sqrt: cannot take"),
        ("asin(2)", "asin: the argument must be from -1 to 1"),
        ("acos(-2)", "acos: the argument"),
        ("ln(0)", "ln: the argument must be greater than 0"),
        ("log10(-1)", "log10: the argument"),
        ("(-8)^(1/3)", "^: a negative number"),
        ("atan2(0, 0)", "atan2: the direction"),
        ("exp(1000)", "exp: the result is too large"),
        ("1e200 * 1e200", "*: the result is too large"),
        ("1e308 + 1e308", "+: the result is too large"),
        ("10^400", "^: the result is too large"),
    ];
    for (text, message) in cases {
        let got = failure(text);
        assert!(got.contains(message), "{text}: {got}");
    }
}

#[test]
fn guards_and_short_circuits() {
    close("if(false, 1/0, 2)", 2.0, Dimension::NONE);
    assert_eq!(value("false and 1/0 == 1"), Value::boolean(false));
    assert_eq!(value("true or 1/0 == 1"), Value::boolean(true));
    assert_eq!(value("0.1 + 0.2 == 0.3"), Value::boolean(true));
    assert_eq!(value("0.1 + 0.2 <= 0.3"), Value::boolean(true));
    assert_eq!(value("0.1 + 0.2 > 0.3"), Value::boolean(false));
    assert_eq!(value("1 == 1.001"), Value::boolean(false));
    let loose = Options {
        equality_rel: 0.01,
        ..Options::default()
    };
    let expr = parse("1 == 1.001", &loose).unwrap();
    let got = mf_expr::evaluate_with(&expr, &|_| None, &loose).unwrap();
    assert_eq!(got, Value::boolean(true));
}

#[test]
fn assignment_checks() {
    let o = Options::default();
    let error = ParamType::Length
        .accept("Length", value("30deg"), &o)
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Length expects a length, the formula gives an angle"
    );
    assert!(ParamType::Length.accept("L", value("5"), &o).is_err());
    assert!(ParamType::Integer.accept("N", value("5 / 2"), &o).is_err());
    assert!(ParamType::Integer.accept("N", value("5mm"), &o).is_err());
    let n = ParamType::Integer
        .accept("N", value("0.1 * 30"), &o)
        .unwrap();
    assert_eq!(n, Value::integer(3));
    let n = ParamType::Integer.accept("N", value("round(5 / 2)"), &o);
    assert_eq!(n.unwrap(), Value::integer(3));
    assert!(ParamType::Boolean.accept("B", value("1"), &o).is_err());
    assert!(ParamType::String.accept("S", value("\"x\""), &o).is_ok());
    let mass = ParamType::Quantity(Dimension::MASS);
    assert!(mass.accept("M", value("2kg"), &o).is_ok());
}

#[test]
fn formatting() {
    let o = Options::default();
    let mut d = DisplayUnits::default();
    let show = |text: &str, d: &DisplayUnits| value(text).format(d, &o.units).unwrap();
    assert_eq!(show("1in", &d), "25.400 mm");
    assert_eq!(show("pi * 1rad", &d), "180.000 deg");
    assert_eq!(show("-0.0000001mm", &d), "0.000 mm");
    assert_eq!(show("7", &d), "7");
    assert_eq!(show("7.5", &d), "7.500");
    assert_eq!(show("1 > 0", &d), "true");
    assert_eq!(show("2kg/m3", &d), "0.000 kg/mm^3");
    d.length = "m".into();
    d.decimals = 1;
    assert_eq!(show("2kg/m3", &d), "2.0 kg/m^3");
    assert_eq!(show("3 / 1s", &d), "3.0 s^-1");
    // What is shown can be typed back.
    let again = evaluate(&parse("2.0 kg/m^3", &o).unwrap(), &|_| None).unwrap();
    assert_eq!(again.dimension, Dimension([-3, 0, 1, 0]));
    d.length = "nope".into();
    assert!(value("1mm").format(&d, &o.units).is_err());
}
