//! Formulas in the document model: order, cycles, scale and hostile text.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Instant;

use mf_doc::{DocKind, Document, NodeId, NodeSpec, PARAMETERS_KIND, Param, Value};
use proptest::prelude::*;

fn with_parameters() -> (Document, NodeId) {
    let mut doc = Document::new(DocKind::Part, "p");
    let root = doc.root();
    let set = doc
        .transact("set", |tx| {
            tx.add(root, NodeSpec::new(PARAMETERS_KIND, "Parameters"))
        })
        .unwrap();
    (doc, set)
}

fn number(doc: &Document, set: NodeId, name: &str) -> f64 {
    let value = doc.node(set).unwrap().params.value(name).unwrap();
    value.as_number().unwrap()
}

fn driven(text: impl Into<String>) -> Param {
    Param::new(Value::Length(0.0)).with_expr(text)
}

/// `p0` and `count` more, each one more than the last; added last first.
fn chain(count: usize) -> (Document, NodeId) {
    let (mut doc, set) = with_parameters();
    doc.transact("chain", |tx| {
        for i in (1..=count).rev() {
            tx.set_param(set, format!("p{i}"), driven(format!("p{} + 1mm", i - 1)))?;
        }
        tx.set_param(set, "p0", Value::Length(1.0))
    })
    .unwrap();
    (doc, set)
}

#[test]
fn ten_thousand_parameters_in_a_chain() {
    const COUNT: usize = 10_000;
    let start = Instant::now();
    let (mut doc, set) = chain(COUNT);
    let built = start.elapsed();
    assert_eq!(number(&doc, set, "p10000"), 10_001.0);
    let start = Instant::now();
    doc.transact("head", |tx| tx.set_param(set, "p0", Value::Length(2.0)))
        .unwrap();
    let changed = start.elapsed();
    assert_eq!(number(&doc, set, "p10000"), 10_002.0);
    let start = Instant::now();
    assert!(doc.undo().is_some());
    let undone = start.elapsed();
    assert_eq!(number(&doc, set, "p10000"), 10_001.0);
    // Closing the chain into a ring is an error on every link, not a crash.
    let start = Instant::now();
    doc.transact("ring", |tx| tx.set_param(set, "p0", driven("p10000")))
        .unwrap();
    let ring = start.elapsed();
    let why = doc.formula_error(set, "p5000").unwrap();
    assert!(why.contains("circular definition"), "{why}");
    assert_eq!(number(&doc, set, "p5000"), 5_001.0);
    println!(
        "10000 chain: built {built:?}, head changed {changed:?}, undo {undone:?}, ring {ring:?}"
    );
}

#[test]
fn a_thousand_character_names_and_deep_paths() {
    let (mut doc, set) = with_parameters();
    let long = "n".repeat(60_000);
    doc.transact("long", |tx| {
        tx.set_param(set, long.as_str(), Value::Length(1.0))?;
        tx.set_param(set, "q", driven(format!("`{long}` * 2")))
    })
    .unwrap();
    assert_eq!(number(&doc, set, "q"), 2.0);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn any_text_is_a_value_or_an_error(
        a in "[a-c0-9 +*/^()\\\\`\"<>=.,-]{0,40}",
        b in "\\PC{0,40}",
    ) {
        let (mut doc, set) = with_parameters();
        doc.transact("any", |tx| {
            tx.set_param(set, "a", driven(a.clone()))?;
            tx.set_param(set, "b", driven(b.clone()))?;
            tx.set_param(set, "c", driven("a + b"))
        })
        .unwrap();
        // Whatever happened, a rename leaves the document usable.
        let _ = doc.transact("rename", |tx| tx.rename_param(set, "a", "z"));
        doc.undo();
    }
}
