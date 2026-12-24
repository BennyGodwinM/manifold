//! Shared driver of the stage 2 acceptance parts.
//!
//! A part is a script in this folder. The driver plays it through the session
//! and, after every solid feature (once its formulas are in), checks: no
//! errors and no warnings on any step, the body passes `Body::check`, and the
//! volume equals the hand value to 1e-9 relative. Every sketch must report
//! zero degrees of freedom. The hand values come from the caller.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mf_feat::FeatureOutput;
use mf_math::Tol;
use mf_session::{NodeId, Report, Session, SessionOptions};
use mf_topo::{NameIndex, SubShapeName};
use serde_json::{Value, json};

/// The body of a new part.
const BODY: NodeId = NodeId(5);
/// Longest a rebuild may take.
const BUDGET: Duration = Duration::from_secs(2);

/// A played script.
pub struct Built {
    pub s: Session,
    /// The solid features in the order they were made.
    pub made: Vec<u64>,
    pub name: String,
}

/// A folder for this run's files, under `target/tmp`.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("acceptance")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn session(name: &str) -> Session {
    Session::new(SessionOptions {
        recovery_dir: scratch(name).join("recovery"),
        ..SessionOptions::default()
    })
}

/// The lines of a script of this folder as `(command, arguments)`.
pub fn script(file: &str) -> Vec<(String, Value)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/acceptance")
        .join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            let id = v["id"].as_str().unwrap().to_owned();
            (id, v["args"].clone())
        })
        .collect()
}

/// Runs a command that must succeed without errors or warnings.
#[track_caller]
pub fn good(s: &mut Session, id: &str, args: Value) -> Report {
    let r = s
        .execute_json(id, &args)
        .unwrap_or_else(|e| panic!("{id} {args}: {e}"));
    assert!(r.errors.is_empty(), "{id} {args}: {:?}", r.errors);
    assert!(r.warnings.is_empty(), "{id} {args}: {:?}", r.warnings);
    r
}

#[track_caller]
pub fn close(got: f64, want: f64, what: &str) {
    assert!(
        (got - want).abs() <= 1e-9 * want.abs(),
        "{what}: volume {got:.9}, hand value {want:.9}, off by {:e}",
        (got - want) / want
    );
}

/// The body's volume is `want` and its shape, made by `node`, is valid.
#[track_caller]
pub fn check(s: &mut Session, node: u64, want: f64, what: &str) {
    let got = s.mass_of(BODY).unwrap().volume;
    close(got, want, what);
    let doc = s.active().unwrap().document();
    let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(NodeId(node)) else {
        panic!("{what}: node {node} has no solid");
    };
    let defects = body.check(&Tol::default());
    assert!(defects.is_empty(), "{what}: {defects:?}");
}

/// A session with the saved part open and built.
fn opened(name: &str, path: &Path) -> Session {
    let mut s = session(name);
    good(&mut s, "doc.open", json!({ "path": path }));
    good(&mut s, "doc.design_mode", json!({}));
    s
}

/// Prints the median and worst of the samples; the median is within budget.
#[track_caller]
fn within_budget(what: &str, mut spent: Vec<Duration>) {
    spent.sort();
    let (median, worst) = (spent[spent.len() / 2], spent[spent.len() - 1]);
    let n = spent.len();
    println!("TIME {what}: median {median:?}, worst {worst:?} of {n}");
    assert!(median < BUDGET, "{what}: median {median:?} of {spent:?}");
}

/// Plays `<name>.jsonl`; `hand` holds the volume after each solid feature.
#[track_caller]
pub fn build(name: &str, hand: &[f64]) -> Built {
    let mut s = session(name);
    let mut made = Vec::new();
    let mut pending: Option<u64> = None;
    let (mut total, mut slowest) = (Duration::ZERO, (Duration::ZERO, String::new()));
    for (line, (id, args)) in script(&format!("{name}.jsonl")).into_iter().enumerate() {
        let creates = [
            "sketch.create",
            "hole.create",
            "feature.insert",
            "measure.mass_properties",
        ]
        .contains(&id.as_str());
        if creates && let Some(node) = pending.take() {
            let k = made.len();
            assert!(k < hand.len(), "more solid features than hand values");
            let what = format!("{name}, solid feature {k} (node {node})");
            check(&mut s, node, hand[k], &what);
            println!("{what}: {:.9} mm3", hand[k]);
            made.push(node);
        }
        let start = Instant::now();
        let r = good(&mut s, &id, args.clone());
        let spent = start.elapsed();
        total += spent;
        if spent > slowest.0 {
            slowest = (spent, format!("line {} {id}", line + 1));
        }
        match id.as_str() {
            "hole.create" => pending = r.node.map(|n| n.0),
            "feature.insert" if args["kind"].as_str().unwrap().starts_with("part.") => {
                pending = r.node.map(|n| n.0);
            }
            "sketch.edit" => {
                let data = good(&mut s, "sketch.measure", json!({ "node": args["node"] })).data;
                assert_eq!(data["degrees_of_freedom"], 0, "{name} line {}", line + 1);
            }
            _ => {}
        }
    }
    assert_eq!(made.len(), hand.len(), "solid features of {name}");
    println!(
        "TIME {name}: script {total:?}, slowest step {:?} ({})",
        slowest.0, slowest.1
    );
    Built {
        s,
        made,
        name: name.to_owned(),
    }
}

impl Built {
    /// The volume now.
    #[track_caller]
    pub fn expect(&mut self, want: f64, what: &str) {
        // A suppressed last feature has no solid of its own.
        let doc = self.s.active().unwrap().document();
        let has_solid = |&n: &u64| {
            let out = doc.output_as::<FeatureOutput>(NodeId(n));
            matches!(out, Some(FeatureOutput::Solid(_)))
        };
        let last = self
            .made
            .iter()
            .rev()
            .copied()
            .find(|n| has_solid(n))
            .unwrap();
        let what = format!("{}, {what}", self.name);
        check(&mut self.s, last, want, &what);
    }

    #[track_caller]
    pub fn run(&mut self, id: &str, args: Value) -> Report {
        good(&mut self.s, id, args)
    }

    /// Changes a user parameter. The change is timed three times, here and in
    /// two new sessions on a copy saved just before; the median is held to the
    /// budget, so that one stall of a busy machine does not fail the test.
    #[track_caller]
    pub fn set(&mut self, name: &str, value: Value) {
        let path = scratch(&self.name).join("before-set.mfd");
        self.run("doc.save_as", json!({ "path": path }));
        let args = json!({ "name": name, "value": value });
        let start = Instant::now();
        self.run("param.set", args.clone());
        let mut spent = vec![start.elapsed()];
        for _ in 1..3 {
            let mut other = opened(&self.name, &path);
            let start = Instant::now();
            good(&mut other, "param.set", args.clone());
            spent.push(start.elapsed());
        }
        within_budget(&format!("{}: set {name}", self.name), spent);
    }

    /// Suppresses the `k`th solid feature, expects `without`, restores it and
    /// expects `whole`.
    #[track_caller]
    pub fn suppress(&mut self, k: usize, without: f64, whole: f64) {
        let node = self.made[k];
        self.run("feature.suppress", json!({ "node": node }));
        self.expect(without, &format!("solid feature {k} suppressed"));
        self.run(
            "feature.suppress",
            json!({ "node": node, "suppressed": false }),
        );
        self.expect(whole, &format!("solid feature {k} restored"));
    }

    /// Adds a feature by hand: no errors, and the volume becomes `want`.
    #[track_caller]
    pub fn feature(&mut self, kind: &str, params: Value, want: f64) -> u64 {
        let start = Instant::now();
        let r = self.run("feature.insert", json!({ "kind": kind, "params": params }));
        let spent = start.elapsed();
        let node = r.node.unwrap().0;
        self.made.push(node);
        println!("TIME {}: add {kind} {spent:?}", self.name);
        self.expect(want, &format!("with {kind} added"));
        node
    }

    /// References to the edges of the solid whose two end points pass `pick`,
    /// as clicking each of them would make them.
    pub fn edges(&self, pick: impl Fn([f64; 3], [f64; 3]) -> bool) -> Vec<Value> {
        let node = *self.made.last().unwrap();
        let doc = self.s.active().unwrap().document();
        let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(NodeId(node)) else {
            panic!("node {node} has no solid");
        };
        let names = NameIndex::new(body, &Tol::default());
        let at = |v| body.vertex(v).unwrap().point.to_array();
        body.edge_ids()
            .filter(|&e| {
                let edge = body.edge(e).unwrap();
                pick(at(edge.start), at(edge.end))
            })
            .map(|e| {
                let name = SubShapeName::Edge(names.name_of_edge(e).unwrap().clone());
                json!({ "node": node, "name": name })
            })
            .collect()
    }

    /// Undoes every step, then redoes them all.
    #[track_caller]
    pub fn undo_redo(&mut self, want: f64) {
        let before = self.s.active().unwrap().document().clone();
        let volume = self.s.mass_of(BODY).unwrap().volume;
        let walk = |s: &mut Session, id: &str| {
            let mut steps = 0;
            loop {
                let r = s.execute_json(id, &json!({})).unwrap();
                if r.data["step"].is_null() {
                    return steps;
                }
                steps += 1;
                assert!(steps < 10_000);
            }
        };
        let undone = walk(&mut self.s, "edit.undo");
        assert!(self.s.mass_of(BODY).is_err(), "a solid is left after undo");
        let start = Instant::now();
        let redone = walk(&mut self.s, "edit.redo");
        println!(
            "TIME {}: {redone} redo steps {:?}",
            self.name,
            start.elapsed()
        );
        assert_eq!(undone, redone);
        self.expect(want, "after undo all and redo all");
        assert_eq!(self.s.mass_of(BODY).unwrap().volume, volume);
        assert!(
            *self.s.active().unwrap().document() == before,
            "{}: redo did not give the same document",
            self.name
        );
    }

    /// Saves, opens in a new session, compares the volume and the tree, and
    /// times the rebuild of the whole part.
    #[track_caller]
    pub fn save_reopen(&mut self, want: f64) {
        let path = scratch(&self.name).join(format!("{}.mfd", self.name));
        let volume = self.s.mass_of(BODY).unwrap().volume;
        self.run("doc.save_as", json!({ "path": path }));
        let tree = self.s.tree().unwrap();
        let samples = std::env::var("ACCEPTANCE_SAMPLES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3);
        let mut spent = Vec::new();
        let mut again = session(&self.name);
        for _ in 0..samples {
            again = session(&self.name);
            good(&mut again, "doc.open", json!({ "path": path }));
            let start = Instant::now();
            good(&mut again, "doc.design_mode", json!({}));
            spent.push(start.elapsed());
        }
        within_budget(&format!("{}: whole-part rebuild", self.name), spent);
        let last = *self.made.last().unwrap();
        check(&mut again, last, want, &format!("{} reopened", self.name));
        assert_eq!(again.mass_of(BODY).unwrap().volume, volume);
        assert_eq!(again.tree().unwrap(), tree);
    }
}
