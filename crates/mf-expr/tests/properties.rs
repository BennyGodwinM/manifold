#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_expr::{
    BinaryOp, Constant, Dimension, Expr, Function, Options, ParameterSet, Unit, evaluate, parse,
};
use proptest::prelude::*;

fn literal() -> impl Strategy<Value = f64> {
    prop_oneof![
        (0u32..1000).prop_map(f64::from),
        any::<f64>()
            .prop_map(f64::abs)
            .prop_filter("finite", |v| v.is_finite()),
    ]
}

fn unit() -> impl Strategy<Value = Unit> {
    let options = Options::default();
    let symbols: Vec<String> = options
        .units
        .units()
        .iter()
        .map(|u| u.symbol.clone())
        .collect();
    let power = prop_oneof![-3i8..0, 1i8..4];
    proptest::collection::vec((proptest::sample::select(symbols), power), 1..4)
        .prop_filter_map("in range", move |parts| {
            Unit::resolve(parts, &options.units)
        })
}

fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-zA-Z_][a-zA-Z0-9_]{0,6}",
        r"[A-Z][a-z]{0,3}\.[0-9]\\[A-Z][a-z]{0,4}",
        "[^`\\p{Cc}]{1,8}",
        Just("mm".to_owned()),
        Just("pi".to_owned()),
        Just("not".to_owned()),
    ]
}

fn tree() -> impl Strategy<Value = Expr> {
    let leaf = prop_oneof![
        literal().prop_map(Expr::Number),
        (0.0..1e6f64, unit()).prop_map(|(v, u)| Expr::Quantity(v, Box::new(u))),
        any::<bool>().prop_map(Expr::Bool),
        any::<String>().prop_map(Expr::Text),
        prop_oneof![Just(Constant::Pi), Just(Constant::E)].prop_map(Expr::Constant),
        name().prop_map(Expr::Name),
    ];
    leaf.prop_recursive(6, 60, 4, |inner| {
        let function = proptest::sample::select(Function::ALL.to_vec());
        prop_oneof![
            inner.clone().prop_map(|a| Expr::Neg(Box::new(a))),
            inner.clone().prop_map(|a| Expr::Not(Box::new(a))),
            (
                proptest::sample::select(BinaryOp::ALL.to_vec()),
                inner.clone(),
                inner.clone()
            )
                .prop_map(|(op, a, b)| Expr::binary(op, a, b)),
            (function, proptest::collection::vec(inner, 4)).prop_map(|(f, mut args)| {
                let (least, most) = f.arity();
                args.truncate(most.min(least.max(2)));
                Expr::Call(f, args)
            }),
        ]
    })
}

/// Dimensionless expressions with the value computed directly in Rust.
fn sum() -> impl Strategy<Value = (Expr, f64)> {
    let leaf = (-100i32..100, 1u32..8).prop_map(|(n, d)| {
        let v = f64::from(n.unsigned_abs()) / f64::from(d);
        let e = Expr::Number(v);
        if n < 0 {
            (Expr::Neg(Box::new(e)), -v)
        } else {
            (e, v)
        }
    });
    leaf.prop_recursive(6, 64, 2, |inner| {
        let two = (inner.clone(), inner.clone());
        prop_oneof![
            (0..7usize, two).prop_map(|(k, ((a, x), (b, y)))| {
                let (a, b) = (Box::new(a), Box::new(b));
                let pair = |a: Box<Expr>, b: Box<Expr>| vec![*a, *b];
                match k {
                    0 => (Expr::binary(BinaryOp::Add, *a, *b), x + y),
                    1 => (Expr::binary(BinaryOp::Sub, *a, *b), x - y),
                    2 => (Expr::binary(BinaryOp::Mul, *a, *b), x * y),
                    3 => (Expr::binary(BinaryOp::Div, *a, *b), x / y),
                    4 => (Expr::Call(Function::Min, pair(a, b)), x.min(y)),
                    5 => (Expr::Call(Function::Max, pair(a, b)), x.max(y)),
                    _ => (Expr::Call(Function::Hypot, pair(a, b)), x.hypot(y)),
                }
            }),
            inner
                .clone()
                .prop_map(|(a, x)| (Expr::Neg(Box::new(a)), -x)),
            inner
                .clone()
                .prop_map(|(a, x)| (Expr::Call(Function::Abs, vec![a]), x.abs())),
            (inner.clone(), inner.clone(), inner).prop_map(|((c, k), (a, x), (b, y))| {
                let test = Expr::binary(BinaryOp::Gt, c, Expr::Number(0.0));
                // The same tolerance as the evaluator.
                let taken = if k > 1e-12 { x } else { y };
                (Expr::Call(Function::If, vec![test, a, b]), taken)
            }),
        ]
    })
}

fn use_everything(text: &str) {
    let options = Options::default();
    match parse(text, &options) {
        Ok(expr) => {
            let _ = evaluate(&expr, &|_| None);
            let _ = expr.references();
            let _ = parse(&expr.to_string(), &options);
        }
        Err(error) => {
            assert!(error.offset <= text.len());
            let _ = error.to_string();
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn print_then_parse_is_identity(expr in tree()) {
        let text = expr.to_string();
        let back = parse(&text, &Options::default());
        prop_assert_eq!(back.as_ref(), Ok(&expr), "{}", text);
    }

    #[test]
    fn evaluation_matches_rust((expr, expected) in sum()) {
        match evaluate(&expr, &|_| None) {
            Ok(v) => {
                prop_assert_eq!(v.dimension, Dimension::NONE);
                prop_assert_eq!(v.number, expected, "{}", expr);
            }
            // Only a division by zero can stop these.
            Err(e) => prop_assert!(e.to_string().contains("division by zero"), "{}: {}", expr, e),
        }
    }

    #[test]
    fn arbitrary_strings_never_panic(text in any::<String>()) {
        use_everything(&text);
    }

    #[test]
    fn formula_like_strings_never_panic(
        text in "([0-9]|\\.|e|mm|kg|m|s|\\^|-|\\+|\\*|/|\\(|\\)|,| |\"|`|\\\\|<|=|not |if|min|sqrt|a|µ){0,80}"
    ) {
        use_everything(&text);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..300)) {
        use_everything(&String::from_utf8_lossy(&bytes));
        let _ = serde_json::from_slice::<ParameterSet>(&bytes);
    }
}

#[test]
fn ten_thousand_parentheses() {
    let text = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
    let error = parse(&text, &Options::default()).unwrap_err();
    assert!(error.message.contains("nested too deeply"), "{error}");
}
