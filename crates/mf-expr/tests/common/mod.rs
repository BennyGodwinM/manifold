#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_expr::{Dimension, Options, Value, evaluate, parse};

pub fn value(text: &str) -> Value {
    let expr = parse(text, &Options::default()).unwrap_or_else(|e| panic!("{text}: {e}"));
    evaluate(&expr, &|_| None).unwrap_or_else(|e| panic!("{text}: {e}"))
}

pub fn failure(text: &str) -> String {
    let expr = parse(text, &Options::default()).unwrap_or_else(|e| panic!("{text}: {e}"));
    match evaluate(&expr, &|_| None) {
        Ok(v) => panic!("{text} gave {v:?}"),
        Err(e) => e.to_string(),
    }
}

pub fn close(text: &str, number: f64, dimension: Dimension) {
    let v = value(text);
    assert_eq!(v.dimension, dimension, "{text}");
    assert!(
        (v.number - number).abs() <= 1e-12 * number.abs().max(1.0),
        "{text} = {} not {number}",
        v.number
    );
}
