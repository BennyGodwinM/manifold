#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{close, value};
use mf_expr::{Dimension, Expr, Function, Options, UnitDef, evaluate, parse};
use std::f64::consts::{E, FRAC_PI_2, PI};

fn printed(text: &str) -> String {
    let o = Options::default();
    let expr = parse(text, &o).unwrap_or_else(|e| panic!("{text}: {e}"));
    let out = expr.to_string();
    assert_eq!(parse(&out, &o).unwrap(), expr, "{text} -> {out}");
    out
}

#[test]
fn precedence_and_associativity() {
    let table = [
        ("2^3^2", 512.0),
        ("-2^2", -4.0),
        ("(-2)^2", 4.0),
        ("2^-1", 0.5),
        ("2*3+4*5", 26.0),
        ("2+3*4", 14.0),
        ("(2+3)*4", 20.0),
        ("10-4-3", 3.0),
        ("24/4/2", 3.0),
        ("10-(4-3)", 9.0),
        ("2*-3", -6.0),
        ("- -2", 2.0),
        ("-2*3+1", -5.0),
        ("1e3+1.5E-1+.5", 1000.65),
    ];
    for (text, expected) in table {
        close(text, expected, Dimension::NONE);
        printed(text);
    }
    let logic = [
        ("1 + 1 == 2", true),
        ("2 < 3 and 4 >= 4", true),
        ("false and false or true", true),
        ("true or false and false", true),
        ("not false and false", false),
        ("not 1 == 2", true),
        ("(not true) == false", true),
        ("not not true", true),
        ("1 <= 0 or 1 != 1 or 2 > 1", true),
        (r#""a b" == "a b" and "a" != "b""#, true),
    ];
    for (text, expected) in logic {
        assert_eq!(value(text).number != 0.0, expected, "{text}");
        printed(text);
    }
}

#[test]
fn every_function_and_constant() {
    let n = Dimension::NONE;
    let cases = [
        ("if(1 < 2, 3, 4)", 3.0, n),
        ("sqrt(16)", 4.0, n),
        ("abs(-3mm)", 3.0, Dimension::LENGTH),
        ("min(3, 1, 2)", 1.0, n),
        ("max(3mm, 1cm)", 10.0, Dimension::LENGTH),
        ("sin(90deg)", 1.0, n),
        ("cos(0rad)", 1.0, n),
        ("tan(45deg)", 1.0, n),
        ("asin(1)", FRAC_PI_2, Dimension::ANGLE),
        ("acos(0)", FRAC_PI_2, Dimension::ANGLE),
        ("atan(1)", PI / 4.0, Dimension::ANGLE),
        ("atan2(1, 0)", FRAC_PI_2, Dimension::ANGLE),
        ("exp(1)", E, n),
        ("ln(e)", 1.0, n),
        ("log10(1000)", 3.0, n),
        ("floor(-2.5)", -3.0, n),
        ("ceil(-2.5)", -2.0, n),
        ("round(2.5)", 3.0, n),
        ("round(12.34mm, 0.5mm)", 12.5, Dimension::LENGTH),
        ("floor(0.3 / 0.1)", 3.0, n),
        ("mod(7, 3)", 1.0, n),
        ("mod(-30deg, 360deg)", 330.0 * PI / 180.0, Dimension::ANGLE),
        ("hypot(3mm, 4mm)", 5.0, Dimension::LENGTH),
        ("pi", PI, n),
        ("e", E, n),
    ];
    for (text, expected, dimension) in cases {
        close(text, expected, dimension);
        printed(text);
    }
    for f in Function::ALL {
        assert!(
            cases
                .iter()
                .any(|c| c.0.starts_with(&format!("{}(", f.name()))),
            "{} untested",
            f.name()
        );
    }
}

#[test]
fn every_unit() {
    let o = Options::default();
    for unit in o.units.units() {
        let text = format!("2 {}", unit.symbol);
        close(&text, 2.0 * unit.factor, unit.dimension);
        printed(&text);
    }
    assert_eq!(o.units.units().len(), 18);
    close("2.5 in", 63.5, Dimension::LENGTH);
    close("1turn", 2.0 * PI, Dimension::ANGLE);
    close("200grad", PI, Dimension::ANGLE);
    close("1lb", 0.453_592_37, Dimension::MASS);
    close("5mm^2", 5.0, Dimension([2, 0, 0, 0]));
    close("5mm2", 5.0, Dimension([2, 0, 0, 0]));
    close("(5mm)^2", 25.0, Dimension([2, 0, 0, 0]));
    close("3 kg/m3", 3e-9, Dimension([-3, 0, 1, 0]));
    close("2kg*m/s^2", 2000.0, Dimension([1, 0, 1, -2]));
    close("4s^-1", 4.0, Dimension([0, 0, 0, -1]));
    for text in ["3kg/m^3", "2kg*m/s^2", "4s^-1", "(5mm)^2", "5mm^2^2"] {
        printed(text);
    }
    assert_eq!(printed("3 kg/m3"), "3kg/m^3");
}

#[test]
fn caller_can_add_units() {
    let mut o = Options::default();
    let thou = UnitDef {
        symbol: "thou".into(),
        factor: 0.0254,
        dimension: Dimension::LENGTH,
    };
    assert!(o.units.define(thou.clone()));
    for bad in ["and", "e", "m2", ""] {
        let def = UnitDef {
            symbol: bad.into(),
            ..thou.clone()
        };
        assert!(!o.units.define(def), "{bad}");
    }
    let expr = parse("1000 thou", &o).unwrap();
    assert!((evaluate(&expr, &|_| None).unwrap().number - 25.4).abs() < 1e-12);
}

#[test]
fn paths_quoted_names_and_adjacency() {
    let o = Options::default();
    let refs = |text: &str| parse(text, &o).unwrap().references();
    assert_eq!(refs(r"2 * Pad.1\Length + Wall"), [r"Pad.1\Length", "Wall"]);
    assert_eq!(
        refs("`Wall thickness` + `Wall thickness`"),
        ["Wall thickness"]
    );
    assert_eq!(refs(r"`My Pad`\Length"), [r"My Pad\Length"]);
    assert_eq!(refs("`if` + `pi` + mm + min"), ["if", "pi", "mm", "min"]);
    // Spaces around '/' mean arithmetic, not a compound unit.
    assert_eq!(refs("5kg / m3"), ["m3"]);
    assert!(refs("5kg/m3").is_empty());
    assert_eq!(refs("5mm*Wall"), ["Wall"]);
    assert_eq!(refs("5mm*min(a, b)"), ["a", "b"]);
    assert_eq!(printed(r"Pad.1\Length=="[..12].trim()), r"Pad.1\Length");
    assert_eq!(printed("`Wall thickness`*2"), "`Wall thickness` * 2");
    assert_eq!(printed("`e`"), "`e`");
    assert_eq!(printed(r#""q\"\\\n""#), r#""q\"\\\n""#);
    assert_eq!(printed("((1+2))*3"), "(1 + 2) * 3");
    assert_eq!(printed("1-(2-3)"), "1 - (2 - 3)");
    assert_eq!(printed("1e300"), "1e300");
    assert_eq!(printed("2^Wall"), "2^Wall");
    assert!(matches!(
        parse("2 * Wall + 5mm", &o).unwrap(),
        Expr::Chain(..)
    ));
}

#[test]
fn malformed_inputs() {
    let cases: &[(&str, usize, &str)] = &[
        ("", 0, "the formula ends where a value is expected"),
        ("1 +", 3, "the formula ends where a value is expected"),
        ("(1 + 2", 6, "expected ')' to close '(' at column 1"),
        ("2 * (1 + 2", 10, "expected ')' to close '(' at column 5"),
        ("1 + 2)", 5, "unmatched ')'"),
        ("()", 1, "expected a value before ')'"),
        ("1 2", 2, "expected an operator or the end of the formula"),
        (
            "1,5",
            1,
            "unexpected ','; write decimals with '.', as in 1.5",
        ),
        ("1.", 2, "expected a digit after the decimal point"),
        (".", 1, "expected a digit after the decimal point"),
        ("1.2.3", 3, "a number can have only one decimal point"),
        ("1e999", 0, "this number is too large"),
        ("1e308 m", 0, "this quantity is too large"),
        ("a = 1", 2, "use '==' to compare"),
        ("a && b", 2, "use 'and'"),
        ("a || b", 2, "use 'or'"),
        ("!a", 0, "use 'not'"),
        ("2 $", 2, "unexpected character '$'"),
        ("+2", 0, "a value cannot start with '+'"),
        ("2 * * 3", 4, "expected a value before '*'"),
        (
            "1 < 2 < 3",
            6,
            "comparisons cannot be chained; join them with 'and'",
        ),
        ("1 + not true", 4, "put 'not ...' in parentheses here"),
        ("and 1", 0, "expected a value before 'and'"),
        (
            "5 mn",
            2,
            "'mn' is not a unit; write '*' to multiply by a parameter",
        ),
        ("5mm^0", 2, "'mm' is not a unit"),
        ("foo(1)", 0, "unknown function 'foo'"),
        ("sqrt(1, 2)", 0, "sqrt takes 1 argument, not 2"),
        ("1 + min(1)", 4, "min takes at least 2 arguments, not 1"),
        ("if(true, 1)", 0, "if takes 3 arguments, not 2"),
        ("round()", 0, "round takes 1 or 2 arguments, not 0"),
        (
            "max(1, 2",
            8,
            "expected ',' or ')' to close '(' at column 4",
        ),
        ("if + 1", 3, "expected '(' after 'if'"),
        ("\"abc", 0, "expected '\"' to end the text"),
        (r#""a\q""#, 2, "unknown escape"),
        ("`abc", 0, "expected '`' to end the quoted name"),
        ("``", 0, "a quoted name cannot be empty"),
        ("`a\nb`", 2, "a quoted name cannot contain line breaks"),
        (r"Pad\ + 1", 4, r"expected a name after '\'"),
        ("x.", 2, "expected a digit after the decimal point"),
        ("2 ^", 3, "the formula ends where a value is expected"),
    ];
    assert!(cases.len() >= 25);
    let o = Options::default();
    for &(text, offset, message) in cases {
        // A zero unit power has its own message and position.
        let (offset, message) = if text == "5mm^0" {
            (1, "a unit power must be from -9 to 9 and not 0")
        } else {
            (offset, message)
        };
        let error = parse(text, &o).expect_err(text);
        assert!(error.message.contains(message), "{text:?}: {error}");
        assert_eq!(error.offset, offset, "{text:?}: {error}");
    }
    let error = parse("1 +\n  (2", &o).unwrap_err();
    assert_eq!((error.line, error.column), (2, 5));
    assert_eq!(
        error.to_string(),
        "line 2, column 5: expected ')' to close '(' at line 2, column 3"
    );
}

#[test]
fn limits() {
    let o = Options::default();
    let parens = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
    let negations = format!("{}1", "-".repeat(10_000));
    let nots = format!("{}true", "not ".repeat(3_000));
    let powers = "2^".repeat(5_000) + "2";
    let chain = "1^".repeat(5_000) + "1";
    let calls = "abs(".repeat(3_000) + "1";
    for text in [parens, negations, nots, powers, chain, calls] {
        let error = parse(&text, &o).unwrap_err();
        assert!(error.message.contains("nested too deeply"), "{error}");
    }
    let long = "1".repeat(70_000);
    assert!(
        parse(&long, &o)
            .unwrap_err()
            .message
            .contains("longer than")
    );
}

#[test]
fn deepest_allowed_trees_work_on_a_test_thread() {
    // Even a caller asking for unbounded depth is held to the ceiling.
    let o = Options {
        max_depth: usize::MAX,
        max_len: 1 << 20,
        ..Options::default()
    };
    let n = mf_expr::DEPTH_CEILING;
    for text in [
        format!("{}1{}", "(".repeat(2 * n), ")".repeat(2 * n)),
        format!("{}1", "-".repeat(n - 1)),
        "2^".repeat(n - 1) + "1",
        "1+".repeat(5 * n) + "1",
        format!("{}1{}", "abs(".repeat(n - 1), ")".repeat(n - 1)),
        format!("{}1{}", "1+(".repeat(n - 1), ")".repeat(n - 1)),
    ] {
        let expr = parse(&text, &o).unwrap();
        let again = parse(&expr.to_string(), &o).unwrap();
        assert_eq!(expr.clone(), again);
        let _ = mf_expr::evaluate_with(&expr, &|_| None, &o);
        let _ = expr.references();
    }
    assert!(parse(&("2^".repeat(n) + "1"), &o).is_err());
}

#[test]
fn hostile_nesting_fits_a_one_megabyte_stack() {
    let run = || {
        let o = Options {
            max_depth: usize::MAX,
            max_len: 1 << 20,
            ..Options::default()
        };
        // Climbs every precedence level before each parenthesis.
        for unit in [
            "true or true and 1 == 1 + 1 * (",
            "not (",
            "-(",
            "2^-(",
            "min(1, ",
            "(",
        ] {
            let text = unit.repeat(5_000) + "1";
            let error = parse(&text, &o).unwrap_err();
            assert!(
                error.message.contains("nested too deeply"),
                "{unit}: {error}"
            );
        }
        let n = mf_expr::DEPTH_CEILING - 1;
        for unit in ["1+(", "not (", "2^-(", "abs("] {
            let levels = if unit == "2^-(" { n / 2 } else { n };
            let text = format!("{}1{}", unit.repeat(levels), ")".repeat(levels));
            let expr = parse(&text, &o).unwrap();
            assert_eq!(parse(&expr.to_string(), &o).unwrap(), expr);
            let _ = mf_expr::evaluate_with(&expr, &|_| None, &o);
        }
    };
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}
