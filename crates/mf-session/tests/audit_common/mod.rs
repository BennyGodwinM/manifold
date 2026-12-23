//! Shared helpers of the stage 2 audit tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use mf_feat::FeatureOutput;
use mf_math::Tol;
use mf_session::{Report, Session};
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use serde_json::{Value, json};

pub fn run(s: &mut Session, id: &str, args: Value) -> Report {
    match s.execute_json(id, &args) {
        Ok(r) => r,
        Err(e) => panic!("{id} {args}: {e}"),
    }
}

/// Runs the lines of a command script.
pub fn script(s: &mut Session, text: &str) {
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let step: Value = serde_json::from_str(line).unwrap();
        run(s, step["id"].as_str().unwrap(), step["args"].clone());
    }
}

/// A repeatable stream of values of a proptest strategy.
pub fn runner(seed: u8) -> TestRunner {
    TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &[seed; 32]),
    )
}

pub fn draw<S: Strategy>(r: &mut TestRunner, s: &S) -> S::Value {
    s.new_tree(r).unwrap().current()
}

/// Defects of every solid the active document holds.
pub fn defects(s: &Session) -> Vec<String> {
    let Some(open) = s.active() else {
        return Vec::new();
    };
    let t = open.document().tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let mut out = Vec::new();
    for node in open.document().nodes() {
        let Some(result) = open.document().output_as::<FeatureOutput>(node.id) else {
            continue;
        };
        for body in result.solids() {
            let found = body.check(&tol);
            if !found.is_empty() {
                out.push(format!("{} ({}): {:?}", node.name, node.kind, found[0]));
            }
        }
    }
    out
}

/// What went wrong over many cases, one example per distinct problem.
#[derive(Default)]
pub struct Findings {
    pub found: BTreeMap<String, String>,
    pub ran: usize,
    pub accepted: usize,
    pub slowest: (Duration, String),
}

impl Findings {
    /// Executes one command, recording panics, slow calls and invalid bodies.
    pub fn try_command(&mut self, s: &mut Session, id: &str, args: &Value) -> Option<Report> {
        let shown: String = format!("{id} {args}").chars().take(600).collect();
        self.ran += 1;
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| s.execute_json(id, args)));
        let took = start.elapsed();
        if took > self.slowest.0 {
            self.slowest = (took, shown.clone());
        }
        if took > Duration::from_secs(10) {
            self.found
                .entry(format!("HANG {id}"))
                .or_insert(format!("{took:?}: {shown}"));
        }
        match result {
            Err(panic) => {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|m| (*m).to_owned()))
                    .unwrap_or_default();
                self.found
                    .entry(format!("PANIC {message}"))
                    .or_insert(shown);
                None
            }
            Ok(Err(_)) => None,
            Ok(Ok(report)) => {
                self.accepted += 1;
                for d in defects(s) {
                    let key = format!("INVALID BODY {}", d.chars().take(60).collect::<String>());
                    self.found
                        .entry(key)
                        .or_insert(format!("{d} after {shown}"));
                }
                Some(report)
            }
        }
    }

    pub fn finish(&self, label: &str) {
        println!(
            "{label}: {} run, {} accepted, slowest {:?}: {}",
            self.ran, self.accepted, self.slowest.0, self.slowest.1
        );
        for (k, v) in &self.found {
            println!("  {k}\n    {v}");
        }
        assert!(
            self.found.is_empty(),
            "{label}: {} problems",
            self.found.len()
        );
    }
}

pub fn rect_sketch(node: u64, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "node": node, "ops": [
        {"op":"add_point","at":[x,y]}, {"op":"add_point","at":[x+w,y]},
        {"op":"add_point","at":[x+w,y+h]}, {"op":"add_point","at":[x,y+h]},
        {"op":"add_line","start":0,"end":1}, {"op":"add_line","start":1,"end":2},
        {"op":"add_line","start":2,"end":3}, {"op":"add_line","start":3,"end":0},
    ]})
}

/// A part with a rectangle sketch padded to 40 x 30 x 10. Returns the session,
/// the sketch node and the pad node.
pub fn padded() -> (Session, u64, u64) {
    let mut s = Session::default();
    run(&mut s, "doc.new_part", json!({"name": "A"}));
    let sketch = run(&mut s, "sketch.create", json!({"support": 2}))
        .node
        .unwrap()
        .0;
    run(
        &mut s,
        "sketch.edit",
        rect_sketch(sketch, 0.0, 0.0, 40.0, 30.0),
    );
    let pad = run(
        &mut s,
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": sketch, "length": 10}}),
    )
    .node
    .unwrap()
    .0;
    (s, sketch, pad)
}

/// Numbers worth trying anywhere.
pub fn number() -> impl Strategy<Value = f64> {
    use proptest::prelude::*;
    prop_oneof![
        4 => -50.0..50.0f64,
        2 => proptest::sample::select(vec![
            0.0, -0.0, 1.0, -1.0, 10.0, 30.0, 40.0, 1e-9, 1e-6, 1e-5, 2e-5, 1e-3, 1e6, 1e9,
            -1e9, 1.0000001e9, 1e300, -1e300, f64::MAX, f64::MIN_POSITIVE,
            std::f64::consts::PI, std::f64::consts::TAU, std::f64::consts::FRAC_PI_2,
        ]),
    ]
}

/// Any JSON value, a few levels deep.
pub fn any_json() -> impl Strategy<Value = Value> {
    use proptest::prelude::*;
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        number().prop_map(|v| json!(v)),
        (0u64..30).prop_map(Value::from),
        Just(json!(u64::MAX)),
        Just(json!(i64::MIN)),
        "[ -~]{0,12}".prop_map(Value::from),
        any::<String>().prop_map(Value::from),
    ];
    leaf.prop_recursive(3, 24, 6, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..6).prop_map(Value::from),
            proptest::collection::vec(("[a-z_]{1,8}", inner), 0..5)
                .prop_map(|v| Value::Object(v.into_iter().collect())),
        ]
    })
}
