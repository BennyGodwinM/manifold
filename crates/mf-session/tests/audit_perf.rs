//! Stage 2 audit timings and budgets. Run with
//! `cargo test --release -p mf-session --test audit_perf -- --ignored --nocapture --test-threads=1`.
//! Each budgeted time is the median of three; budgets are asserted in release
//! builds only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod audit_common;

use std::time::{Duration, Instant};

use audit_common::{defects, rect_sketch, run};
use mf_session::Session;
use serde_json::{Value, json};

fn timed(s: &mut Session, id: &str, args: Value) -> (Duration, mf_session::Report) {
    let start = Instant::now();
    let report = run(s, id, args);
    (start.elapsed(), report)
}

fn median(mut took: [Duration; 3]) -> Duration {
    took.sort_unstable();
    took[1]
}

/// Prints a measurement against its budget.
fn budget(what: &str, took: Duration, limit_ms: u64) {
    println!("BUDGET | {what} | {limit_ms} ms | {took:.1?}");
    if !cfg!(debug_assertions) {
        assert!(
            took <= Duration::from_millis(limit_ms),
            "{what}: {took:?} is over {limit_ms} ms"
        );
    }
}

fn memory_mb() -> String {
    let pid = format!("PID eq {}", std::process::id());
    std::process::Command::new("tasklist")
        .args(["/FI", &pid, "/FO", "CSV", "/NH"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split("\",\"")
                .last()
                .unwrap_or("")
                .trim()
                .to_owned()
        })
        .unwrap_or_default()
}

fn part() -> Session {
    let mut s = Session::default();
    run(&mut s, "doc.new_part", json!({}));
    s
}

fn sketch(s: &mut Session, support: Value) -> u64 {
    run(s, "sketch.create", json!({"support": support}))
        .node
        .unwrap()
        .0
}

fn circle(s: &mut Session, x: f64, y: f64, r: f64) -> u64 {
    let node = sketch(s, json!(2));
    run(
        s,
        "sketch.edit",
        json!({"node": node, "ops": [
        {"op":"add_point","at":[x,y]}, {"op":"add_circle","center":0,"radius":r}]}),
    );
    node
}

fn insert(s: &mut Session, kind: &str, params: Value) -> u64 {
    let r = run(s, "feature.insert", json!({"kind": kind, "params": params}));
    assert!(r.errors.is_empty(), "{kind}: {:?}", r.errors);
    r.node.unwrap().0
}

#[test]
#[ignore = "AUDIT timing"]
fn sketches_of_500_and_2000_entities() {
    for n in [500usize, 2000] {
        let mut s = part();
        let node = sketch(&mut s, json!(2));
        // Lines of their own points, every other one horizontal with a length.
        let mut ops = Vec::new();
        for i in 0..n / 3 {
            let (x, y) = ((i % 25) as f64 * 14.0, (i / 25) as f64 * 6.0);
            let p = i * 3;
            ops.push(json!({"op":"add_point","at":[x,y]}));
            ops.push(json!({"op":"add_point","at":[x+10.0, y]}));
            ops.push(json!({"op":"add_line","start":p,"end":p+1}));
            ops.push(json!({"op":"add_constraint","kind":{"Horizontal":{"line":p+2}}}));
            ops.push(json!({"op":"add_constraint","kind":{"Length":{"line":p+2,"value":10}}}));
        }
        let (build, _) = timed(&mut s, "sketch.edit", json!({"node": node, "ops": ops}));
        let (drag, _) = timed(
            &mut s,
            "sketch.edit",
            json!({"node": node, "ops":[{"op":"drag","point":1,"to":[13,2]}]}),
        );
        let (value, _) = timed(
            &mut s,
            "sketch.edit",
            json!({"node": node, "ops":[{"op":"set_value","constraint":1,"value":11}]}),
        );
        let (measure, _) = timed(&mut s, "sketch.measure", json!({"node": node}));
        println!(
            "loose lines, {n} entities: build {build:?}, drag commit {drag:?}, change dimension {value:?}, measure {measure:?}"
        );

        // One connected chain: every step meets the last (one solver cluster).
        let mut s = part();
        let node = sketch(&mut s, json!(2));
        let points = n / 2;
        let mut ops: Vec<Value> = (0..points)
            .map(|i| json!({"op":"add_point","at":[(i / 2 + i % 2) as f64 * 5.0, (i / 2) as f64 * 5.0]}))
            .collect();
        for i in 0..points - 1 {
            ops.push(json!({"op":"add_line","start":i,"end":i+1}));
        }
        for i in 0..points - 1 {
            let kind = if i % 2 == 0 { "Horizontal" } else { "Vertical" };
            ops.push(json!({"op":"add_constraint","kind":{kind:{"line":points+i}}}));
        }
        let (build, _) = timed(&mut s, "sketch.edit", json!({"node": node, "ops": ops}));
        let (drag, r) = {
            let start = Instant::now();
            let r = s.execute_json(
                "sketch.edit",
                &json!({"node": node, "ops":[{"op":"drag","point":1,"to":[7,2]}]}),
            );
            (
                start.elapsed(),
                r.map(|_| "solved").map_err(|e| e.to_string()),
            )
        };
        let (measure, _) = timed(&mut s, "sketch.measure", json!({"node": node}));
        println!(
            "staircase chain, {n} entities: build {build:?}, drag commit {drag:?} ({r:?}), measure {measure:?}"
        );
    }
}

/// A plate and 199 sketch-based features, each added by its own commands.
/// Returns the session, the solid features, the time taken and samples of the
/// time per added feature.
fn two_hundred() -> (Session, Vec<u64>, Duration, Vec<(u32, Duration)>) {
    let mut s = part();
    let base = sketch(&mut s, json!(2));
    run(
        &mut s,
        "sketch.edit",
        rect_sketch(base, 0.0, 0.0, 300.0, 300.0),
    );
    let start = Instant::now();
    let mut features = vec![insert(
        &mut s,
        "part.pad",
        json!({"profile": base, "length": 10}),
    )];
    let mut marks = Vec::new();
    for i in 0..199u32 {
        let t = Instant::now();
        let c = circle(
            &mut s,
            f64::from(i % 14) * 20.0 + 15.0,
            f64::from(i / 14) * 18.0 + 15.0,
            4.0,
        );
        let kind = if i % 2 == 0 {
            "part.pad"
        } else {
            "part.pocket"
        };
        let params = if i % 2 == 0 {
            json!({"profile": c, "length": 14})
        } else {
            json!({"profile": c, "length": 3, "reverse": true})
        };
        features.push(insert(&mut s, kind, params));
        if i % 40 == 39 {
            marks.push((i + 2, t.elapsed()));
        }
    }
    (s, features, start.elapsed(), marks)
}

#[test]
#[ignore = "AUDIT timing"]
fn a_part_of_200_features() {
    let mut builds = [Duration::ZERO; 3];
    for took in &mut builds[..2] {
        *took = two_hundred().2;
    }
    let (mut s, features, took, marks) = two_hundred();
    builds[2] = took;
    println!(
        "200 features built one by one in {took:?}; time per added feature at count: {marks:?}; memory {}",
        memory_mb()
    );
    budget("200 features: built one by one", median(builds), 3000);
    // Measured once each: a change invalidates what the next would reuse.
    for (where_, at, v, limit_ms) in [
        ("first", 0, 11, Some(1000)),
        ("middle", 100, 13, Some(600)),
        ("last", 199, 13, None),
        ("middle again", 100, 15, None),
    ] {
        let before = s.features().evaluation_count();
        let (took, r) = timed(
            &mut s,
            "feature.set_param",
            json!({"node": features[at], "name": "length", "value": v}),
        );
        println!(
            "change {where_} feature: {took:?}, {} evaluations, {} errors",
            s.features().evaluation_count() - before,
            r.errors.len()
        );
        if let Some(limit_ms) = limit_ms {
            budget(&format!("200 features: change {where_}"), took, limit_ms);
        }
    }
    let evaluated = s.features().evaluation_count();
    let mut undo = [Duration::ZERO; 3];
    let mut redo = [Duration::ZERO; 3];
    for i in 0..3 {
        undo[i] = timed(&mut s, "edit.undo", json!({})).0;
        redo[i] = timed(&mut s, "edit.redo", json!({})).0;
    }
    assert_eq!(s.features().evaluation_count(), evaluated);
    budget("200 features: undo", median(undo), 50);
    budget("200 features: redo", median(redo), 50);
    let mut back = [Duration::ZERO; 3];
    for (i, took) in back.iter_mut().enumerate() {
        let v = if i % 2 == 0 { 13 } else { 15 };
        *took = timed(
            &mut s,
            "feature.set_param",
            json!({"node": features[100], "name": "length", "value": v}),
        )
        .0;
    }
    assert_eq!(s.features().evaluation_count(), evaluated);
    budget("200 features: value set back (middle)", median(back), 50);
    let mut last = [Duration::ZERO; 3];
    for (i, took) in last.iter_mut().enumerate() {
        let before = s.features().evaluation_count();
        *took = timed(
            &mut s,
            "feature.set_param",
            json!({"node": features[199], "name": "length", "value": 20 + i}),
        )
        .0;
        assert_eq!(s.features().evaluation_count() - before, 1);
    }
    budget("200 features: change last", median(last), 30);
    let mut added = [Duration::ZERO; 3];
    for (i, took) in added.iter_mut().enumerate() {
        let c = circle(&mut s, 290.0, 40.0 + 20.0 * i as f64, 4.0);
        let before = s.features().evaluation_count();
        let start = Instant::now();
        insert(&mut s, "part.pad", json!({"profile": c, "length": 14}));
        *took = start.elapsed();
        assert_eq!(s.features().evaluation_count() - before, 1);
    }
    budget(
        "200 features: insert one more sketch-based",
        median(added),
        30,
    );
    let (undo, _) = timed(&mut s, "edit.undo", json!({}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let (save, _) = timed(&mut s, "doc.save_as", json!({"path": path}));
    let mut again = Session::default();
    let (open, _) = timed(&mut again, "doc.open", json!({"path": path}));
    let (design, _) = timed(&mut again, "doc.design_mode", json!({}));
    println!(
        "undo {undo:?}, save {save:?}, open {open:?}, full rebuild (design mode) {design:?}, file {} bytes, memory {}",
        std::fs::metadata(&path).unwrap().len(),
        memory_mb()
    );
    assert!(defects(&s).is_empty());
}

/// A 310 mm plate with one hole: the session, the pad and the pocket.
fn plate_with_a_hole() -> (Session, u64, u64) {
    let mut s = part();
    let base = sketch(&mut s, json!(2));
    run(
        &mut s,
        "sketch.edit",
        rect_sketch(base, 0.0, 0.0, 310.0, 310.0),
    );
    let pad = insert(&mut s, "part.pad", json!({"profile": base, "length": 5}));
    let c = circle(&mut s, 10.0, 10.0, 3.0);
    let pocket = insert(
        &mut s,
        "part.pocket",
        json!({"profile": c, "length": 5, "reverse": true}),
    );
    (s, pad, pocket)
}

fn pattern(s: &mut Session, pocket: u64, n: u32) -> (Duration, Result<mf_session::Report, String>) {
    let start = Instant::now();
    let r = s.execute_json(
        "feature.insert",
        &json!({"kind":"part.rect_pattern","params":{
        "object": pocket, "direction_1":[1,0,0], "instances_1": n, "spacing_1": 10,
        "direction_2":[0,1,0], "instances_2": n, "spacing_2": 10}}),
    );
    (start.elapsed(), r.map_err(|e| e.to_string()))
}

#[test]
#[ignore = "AUDIT timing"]
fn a_30_by_30_hole_pattern_within_budget() {
    let mut took = [[Duration::ZERO; 3]; 3];
    for run_at in 0..3 {
        let (mut s, pad, pocket) = plate_with_a_hole();
        let (create, r) = pattern(&mut s, pocket, 30);
        assert!(r.unwrap().errors.is_empty());
        let (mass, _) = timed(&mut s, "measure.mass_properties", json!({"node": 5}));
        let (change, r) = timed(
            &mut s,
            "feature.set_param",
            json!({"node": pad, "name":"length","value":6}),
        );
        assert!(r.errors.is_empty());
        took[0][run_at] = create;
        took[1][run_at] = change;
        took[2][run_at] = mass;
    }
    // One boolean operation that cuts 900 loops into a single face costs
    // about a second; the two budgets below leave headroom over that.
    budget("30x30 holes: change the pad", median(took[1]), 1500);
    budget("30x30 holes: mass properties", median(took[2]), 50);
    // Last: most of this one is the boolean operation of the kernel.
    budget("30x30 holes: create", median(took[0]), 2000);
}

#[test]
#[ignore = "AUDIT timing"]
fn a_30_by_30_hole_pattern() {
    let (mut s, pad, pocket) = plate_with_a_hole();
    for n in [10, 20, 30] {
        let (took, r) = pattern(&mut s, pocket, n);
        match r {
            Ok(r) => {
                println!(
                    "{n}x{n} holes: {took:?}, errors {:?}, memory {}",
                    r.errors,
                    memory_mb()
                );
                if r.errors.is_empty() {
                    let (m, v) = timed(&mut s, "measure.mass_properties", json!({"node": 5}));
                    let want =
                        310.0 * 310.0 * 5.0 - f64::from(n * n) * std::f64::consts::PI * 9.0 * 5.0;
                    println!("   mass {m:?} {} (hand {want})", v.data);
                    let (d, _) = timed(
                        &mut s,
                        "feature.set_param",
                        json!({"node": pad, "name":"length","value":5}),
                    );
                    let (e, _) = timed(
                        &mut s,
                        "feature.set_param",
                        json!({"node": pad, "name":"length","value":6}),
                    );
                    println!("   same value {d:?}, change the pad {e:?}");
                    run(&mut s, "edit.undo", json!({}));
                    let t = Instant::now();
                    assert!(defects(&s).is_empty());
                    println!("   check {:?}", t.elapsed());
                }
                run(&mut s, "edit.undo", json!({}));
            }
            Err(e) => println!("{n}x{n} holes: {took:?}, refused: {e}"),
        }
    }
}

#[test]
#[ignore = "AUDIT timing"]
fn a_product_of_10000_instances_of_a_stage_2_part() {
    let mut s = Session::default();
    run(&mut s, "doc.new_product", json!({}));
    let definitions = s
        .active()
        .unwrap()
        .document()
        .nodes()
        .find(|n| n.name == "Definitions")
        .unwrap()
        .id
        .0;
    let body = run(
        &mut s,
        "feature.insert",
        json!({"kind":"part.body","parent": definitions}),
    )
    .node
    .unwrap()
    .0;
    let plane = run(
        &mut s,
        "feature.insert",
        json!({"kind":"ref.plane","parent": definitions}),
    )
    .node
    .unwrap()
    .0;
    let base = run(
        &mut s,
        "sketch.create",
        json!({"support": plane, "parent": body}),
    )
    .node
    .unwrap()
    .0;
    run(&mut s, "sketch.edit", rect_sketch(base, 0.0, 0.0, 8.0, 8.0));
    run(
        &mut s,
        "feature.insert",
        json!({"kind":"part.pad","parent": body,"params":{"profile": base,"length": 4}}),
    );
    let c = run(
        &mut s,
        "sketch.create",
        json!({"support": plane, "parent": body}),
    )
    .node
    .unwrap()
    .0;
    run(
        &mut s,
        "sketch.edit",
        json!({"node": c, "ops":[{"op":"add_point","at":[4,4]},{"op":"add_circle","center":0,"radius":2}]}),
    );
    let r = run(
        &mut s,
        "feature.insert",
        json!({"kind":"part.pocket","parent": body,"params":{"profile": c,"length": 4,"reverse": true}}),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let start = Instant::now();
    let mut batch = start;
    for i in 0..10_000u32 {
        let mut m = audit_identity();
        m[12] = f64::from(i % 100) * 12.0;
        m[13] = f64::from(i / 100) * 12.0;
        run(
            &mut s,
            "product.insert_instance",
            json!({"definition": body, "placement": m.to_vec()}),
        );
        if i % 1000 == 999 {
            println!(
                "  instances {}: last 1000 in {:?}, memory {}",
                i + 1,
                batch.elapsed(),
                memory_mb()
            );
            batch = Instant::now();
        }
        if start.elapsed() > Duration::from_secs(240) {
            println!(
                "  stopped after {} instances in {:?}",
                i + 1,
                start.elapsed()
            );
            break;
        }
    }
    println!("instances inserted in {:?}", start.elapsed());
    budget(
        "10,000 instances inserted one by one",
        start.elapsed(),
        6_000,
    );
    s.scene().unwrap();
    let mut one = [Duration::ZERO; 3];
    for (i, took) in one.iter_mut().enumerate() {
        let mut m = audit_identity();
        m[14] = 20.0 * (i + 1) as f64;
        *took = timed(
            &mut s,
            "product.insert_instance",
            json!({"definition": body, "placement": m.to_vec()}),
        )
        .0;
    }
    budget("one more instance on 10,000", median(one), 5);
    let (one, _) = timed(
        &mut s,
        "node.set_visible",
        json!({"node": body, "visible": true}),
    );
    let t = Instant::now();
    let n = s.scene().unwrap().instances.len();
    println!(
        "scene snapshot of {n} instances {:?}, a small edit {one:?}",
        t.elapsed()
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let (save, _) = timed(&mut s, "doc.save_as", json!({"path": path}));
    drop(s);
    let mut s = Session::default();
    let (open, _) = timed(&mut s, "doc.open", json!({"path": path}));
    let t = Instant::now();
    let n = s.scene().unwrap().instances.len();
    println!(
        "save {save:?}, open {open:?}, scene of {n} {:?}, memory {}",
        t.elapsed(),
        memory_mb()
    );
    let keep = std::env::temp_dir().join("audit-10k.mfd");
    std::fs::copy(&path, &keep).unwrap();
    println!("copy at {}", keep.display());
}

#[test]
#[ignore = "AUDIT timing"]
fn ten_thousand_parameters() {
    let mut s = part();
    let start = Instant::now();
    let create = |s: &mut Session, i: u32| {
        timed(
            s,
            "param.create",
            json!({"name": format!("P{i}"), "type": "length", "value": i}),
        )
        .0
    };
    for i in 0..10_000u32 {
        create(&mut s, i);
        if start.elapsed() > Duration::from_secs(240) {
            println!("  stopped after {i} parameters");
            break;
        }
        if i % 2000 == 1999 {
            println!("  parameters {}: {:?} so far", i + 1, start.elapsed());
        }
    }
    budget(
        "10,000 parameters created one by one",
        start.elapsed(),
        2_000,
    );
    let one = median([
        create(&mut s, 10_001),
        create(&mut s, 10_002),
        create(&mut s, 10_003),
    ]);
    budget("one more parameter on 10,000", one, 20);
}

fn audit_identity() -> [f64; 16] {
    let mut m = [0.0; 16];
    for i in 0..4 {
        m[i * 5] = 1.0;
    }
    m
}
