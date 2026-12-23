//! Formula solving at the size of a large product, one command at a time.
//! Run with `--nocapture` to see the timings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use common::*;
use mf_session::Session;
use serde_json::{Value, json};

const COUNT: usize = 10_000;

/// Held by each test, so that one does not slow the other's clock.
fn alone() -> MutexGuard<'static, ()> {
    static CLOCK: Mutex<()> = Mutex::new(());
    CLOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Creates `p0..p{COUNT-1}`; returns the time for each half.
fn build(s: &mut Session, args: impl Fn(usize) -> Value) -> (Duration, Duration) {
    run(s, "doc.new_part", json!({"name": "Scale"}));
    let mut half = |from: usize| {
        let start = Instant::now();
        for i in from..from + COUNT / 2 {
            run(s, "param.create", args(i));
        }
        start.elapsed()
    };
    (half(0), half(COUNT / 2))
}

/// The shortest of a few changes of `p0`, which shuts out other load.
fn change(s: &mut Session) -> Duration {
    (0..5)
        .map(|i| {
            let start = Instant::now();
            run(s, "param.set", json!({"name": "p0", "value": 2 + i}));
            start.elapsed()
        })
        .min()
        .unwrap()
}

fn evaluations(s: &Session) -> u64 {
    s.active().unwrap().document().formula_evaluations()
}

fn last(s: &mut Session) -> f64 {
    let data = run(s, "param.list", json!({})).data;
    data[COUNT - 1]["value"].as_f64().unwrap()
}

#[test]
fn independent_parameters() {
    let _clock = alone();
    let mut s = session();
    let (first, second) = build(
        &mut s,
        |i| json!({"name": format!("p{i}"), "type": "length", "value": 1}),
    );
    // One formula, so that the name table exists.
    run(
        &mut s,
        "param.create",
        json!({"name": "q", "type": "length", "formula": "p1 + 1mm"}),
    );
    let before = evaluations(&s);
    let one = change(&mut s);
    println!("independent: first 5000 {first:?}, second 5000 {second:?}, change one {one:?}");
    assert_eq!(evaluations(&s), before);
    // Generous bounds: the evaluation counts above are the real guard; these
    // only catch a return to quadratic behaviour, on any machine.
    assert!(second < first * 5, "{first:?} then {second:?}");
    assert!(one < Duration::from_millis(100), "{one:?}");
}

#[test]
fn a_chain() {
    let _clock = alone();
    let mut s = session();
    let (first, second) = build(&mut s, |i| match i {
        0 => json!({"name": "p0", "type": "length", "value": 1}),
        _ => {
            let formula = format!("p{} + 1mm", i - 1);
            json!({"name": format!("p{i}"), "type": "length", "formula": formula})
        }
    });
    assert_eq!(evaluations(&s), COUNT as u64 - 1);
    let before = evaluations(&s);
    let one = change(&mut s);
    println!("chain: first 5000 {first:?}, second 5000 {second:?}, change the first {one:?}");
    assert_eq!(evaluations(&s) - before, 5 * (COUNT as u64 - 1));
    assert_eq!(last(&mut s), 6.0 + (COUNT - 1) as f64);
    // Generous bounds: the evaluation counts above are the real guard; these
    // only catch a return to quadratic behaviour, on any machine.
    assert!(second < first * 5, "{first:?} then {second:?}");
    assert!(one < Duration::from_secs(2), "{one:?}");
}
