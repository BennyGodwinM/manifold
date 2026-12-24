//! Stage 2 audit: files, autosave, corruption, undo and redo on parts that use
//! every stage 2 feature.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod audit_common;

/// One change to a saved tree.
type Damage = Box<dyn Fn(&mut Value)>;

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use audit_common::{defects, draw, rect_sketch, run, runner};
use mf_doc::container::{Codec, Container, Section};
use mf_session::{Session, SessionOptions, TreeNode};
use proptest::prelude::*;
use serde_json::{Value, json};

/// Acceptance scripts, then one more part with what they leave out.
fn parts() -> Vec<(String, Vec<(String, Value)>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/acceptance");
    let mut out: Vec<(String, Vec<(String, Value)>)> = [
        "bracket",
        "enclosure",
        "enclosure_feet",
        "flange",
        "heat_sink",
        "lever",
        "stepped_shaft",
    ]
    .iter()
    .map(|name| {
        let text = std::fs::read_to_string(folder.join(format!("{name}.jsonl"))).unwrap();
        let steps = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                (v["id"].as_str().unwrap().to_owned(), v["args"].clone())
            })
            .collect();
        ((*name).to_owned(), steps)
    })
    .collect();
    let extra = vec![
        ("doc.new_part", json!({"name": "Extra"})),
        ("sketch.create", json!({"support": 2})),
        ("sketch.edit", rect_sketch(6, 0.0, 0.0, 40.0, 30.0)),
        (
            "sketch.edit",
            json!({"node":6,"ops":[{"op":"add_constraint","kind":{"Length":{"line":4,"value":40}}}]}),
        ),
        (
            "feature.insert",
            json!({"kind":"part.pad","params":{"profile":6,"length":5}}),
        ),
        (
            "param.create",
            json!({"name":"H","type":"length","value":10,"min":1,"max":100,"comment":"c"}),
        ),
        (
            "sketch.set_formula",
            json!({"node":6,"constraint":0,"formula":"H * 4"}),
        ),
        (
            "sketch.name_dimension",
            json!({"node":6,"constraint":0,"name":"Width"}),
        ),
        (
            "feature.set_formula",
            json!({"node":7,"param":"length","formula":"H"}),
        ),
        (
            "feature.insert",
            json!({"kind":"part.thickness","params":{
            "faces":[{"node":7,"face":{"role":"end_cap","element":0}}],"thickness":2}}),
        ),
        ("feature.rename", json!({"node":9,"name":"Thick"})),
        ("feature.suppress", json!({"node":9,"suppressed":true})),
        ("feature.suppress", json!({"node":9,"suppressed":false})),
        ("part.define_in_work", json!({"node":7})),
        (
            "feature.insert",
            json!({"kind":"part.mirror","params":{"plane":2}}),
        ),
        ("feature.reorder", json!({"node":10,"index":2})),
        ("node.set_visible", json!({"node":6,"visible":false})),
        ("param.rename", json!({"name":"H","to":"Height"})),
        ("param.set", json!({"name":"Height","value":12})),
        ("feature.clear_formula", json!({"node":7,"param":"length"})),
        (
            "feature.set_param",
            json!({"node":7,"name":"length","value":9}),
        ),
        (
            "feature.set_params",
            json!({"node":9,"params":{"thickness":1}}),
        ),
        (
            "param.create",
            json!({"name":"Tmp","type":"real","value":2}),
        ),
        ("param.delete", json!({"name":"Tmp"})),
        ("feature.delete", json!({"node":9})),
    ];
    out.push((
        "extra".to_owned(),
        extra.into_iter().map(|(a, b)| (a.to_owned(), b)).collect(),
    ));
    out
}

fn labels(tree: &TreeNode, depth: usize, out: &mut Vec<String>) {
    out.push(format!(
        "{}{} {:?}",
        "  ".repeat(depth),
        tree.label,
        tree.state
    ));
    for child in &tree.children {
        labels(child, depth + 1, out);
    }
}

/// Tree and the mass of every node that has one.
fn summary(s: &mut Session) -> (Vec<String>, Vec<String>) {
    let mut tree = Vec::new();
    labels(&s.tree().unwrap(), 0, &mut tree);
    s.execute_json("doc.design_mode", &json!({})).unwrap();
    let ids: Vec<_> = s
        .active()
        .unwrap()
        .document()
        .nodes()
        .map(|n| n.id)
        .collect();
    let mass = ids
        .into_iter()
        .filter_map(|id| {
            s.mass_of(id)
                .ok()
                .map(|m| format!("{id} {:?} {:?}", m.volume, m.area))
        })
        .collect();
    (tree, mass)
}

fn session_in(dir: &Path) -> Session {
    Session::new(SessionOptions {
        recovery_dir: dir.join("recovery"),
        ..SessionOptions::default()
    })
}

#[test]
fn every_stage_2_part_reopens_identically_and_recovers_from_a_crash() {
    let mut kinds = BTreeSet::new();
    for (name, steps) in parts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.mfd");
        let mut s = session_in(dir.path());
        for (i, (id, args)) in steps.iter().enumerate() {
            run(&mut s, id, args.clone());
            if i == 0 {
                run(&mut s, "doc.save_as", json!({"path": path}));
            }
        }
        assert!(defects(&s).is_empty(), "{name}");
        kinds.extend(
            s.active()
                .unwrap()
                .document()
                .nodes()
                .map(|n| n.kind.clone()),
        );
        // Crash before saving: the journal alone holds the work.
        let lost = s.active().unwrap().document().clone();
        let report = s.autosave_tick(Instant::now(), Duration::ZERO);
        let want = summary(&mut s);
        drop(s);
        let mut s = session_in(dir.path());
        run(&mut s, "doc.recover", json!({"path": path}));
        assert_eq!(*s.active().unwrap().document(), lost, "{name}: {report:?}");
        assert_eq!(summary(&mut s), want, "{name}: recovered");
        run(&mut s, "doc.save", json!({}));
        let first = std::fs::read(&path).unwrap();
        let saved = s.active().unwrap().document().clone();
        let mut again = session_in(dir.path());
        run(&mut again, "doc.open", json!({"path": path}));
        assert_eq!(
            *again.active().unwrap().document(),
            saved,
            "{name}: reopened"
        );
        assert_eq!(summary(&mut again), want, "{name}: rebuilt");
        assert!(defects(&again).is_empty(), "{name}");
        run(&mut again, "doc.save", json!({}));
        let tree = |b: &[u8]| {
            let c = Container::from_bytes(b).unwrap();
            c.sections
                .iter()
                .find(|x| &x.tag() == b"TREE")
                .unwrap()
                .data()
                .unwrap()
        };
        assert!(
            tree(&first) == tree(&std::fs::read(&path).unwrap()),
            "{name}: TREE changed"
        );
        println!("{name}: ok, {} bytes, autosave {report:?}", first.len());
    }
    println!("kinds covered: {kinds:?}");
}

/// Undo everything gives the empty part; redo everything gives the final one.
#[test]
fn every_stage_2_command_undoes_and_redoes() {
    for (name, steps) in parts() {
        let mut s = Session::default();
        let mut states = Vec::new();
        for (id, args) in &steps {
            run(&mut s, id, args.clone());
            let doc = s.active().unwrap().document().clone();
            if states.last() != Some(&doc) {
                states.push(doc);
            }
        }
        for want in states.iter().rev().skip(1) {
            run(&mut s, "edit.undo", json!({}));
            let got = s.active().unwrap().document();
            assert_eq!(got, want, "{name}: undo");
        }
        for want in states.iter().skip(1) {
            run(&mut s, "edit.redo", json!({}));
            assert_eq!(s.active().unwrap().document(), want, "{name}: redo");
        }
        assert!(defects(&s).is_empty(), "{name}");
        println!("{name}: {} undo steps", states.len() - 1);
    }
}

#[test]
fn random_command_sequences_undo_and_redo() {
    let mut r = runner(21);
    for round in 0..80 {
        let mut s = Session::default();
        run(&mut s, "doc.new_part", json!({}));
        run(&mut s, "sketch.create", json!({"support": 2}));
        run(&mut s, "sketch.edit", rect_sketch(6, 0.0, 0.0, 40.0, 30.0));
        run(
            &mut s,
            "feature.insert",
            json!({"kind":"part.pad","params":{"profile":6,"length":10}}),
        );
        run(
            &mut s,
            "param.create",
            json!({"name":"P","type":"length","value":2}),
        );
        let base = s.active().unwrap().document().clone();
        let mut states = vec![base];
        for step in 0..40 {
            let pick = draw(&mut r, &(0usize..24));
            let node = draw(&mut r, &(5u64..16));
            let v = draw(&mut r, &(1u32..6));
            let c = draw(&mut r, &(0u64..3));
            let (id, args): (&str, Value) = match pick {
                0 => (
                    "feature.insert",
                    json!({"kind":"part.fillet","params":{"edges":[{"node":7,"edge":{"faces":[{"role":"side","element":4},{"role":"side","element":5}]}}],"radius":v}}),
                ),
                1 => (
                    "feature.insert",
                    json!({"kind":"part.mirror","params":{"plane":2}}),
                ),
                2 => (
                    "feature.insert",
                    json!({"kind":"part.rect_pattern","params":{"direction_1":[1,0,0],"instances_1":2,"spacing_1":v*20}}),
                ),
                3 => (
                    "feature.set_param",
                    json!({"node":node,"name":"length","value":v*3}),
                ),
                4 => (
                    "feature.set_formula",
                    json!({"node":node,"param":"length","formula":"P * 4"}),
                ),
                5 => (
                    "feature.clear_formula",
                    json!({"node":node,"param":"length"}),
                ),
                6 => (
                    "feature.rename",
                    json!({"node":node,"name":format!("N{v}")}),
                ),
                7 => ("feature.delete", json!({"node":node})),
                8 => ("feature.suppress", json!({"node":node,"suppressed":v%2==0})),
                9 => ("feature.reorder", json!({"node":node,"index":v})),
                10 => ("part.define_in_work", json!({"node":node})),
                11 => ("node.set_visible", json!({"node":node,"visible":v%2==0})),
                12 => ("param.set", json!({"name":"P","value":v})),
                13 => (
                    "param.create",
                    json!({"name":format!("Q{v}"),"type":"length","formula":"P + 1mm"}),
                ),
                14 => ("param.delete", json!({"name":format!("Q{v}")})),
                15 => ("param.rename", json!({"name":"P","to":format!("Q{v}")})),
                16 => (
                    "sketch.edit",
                    json!({"node":6,"ops":[{"op":"add_constraint","kind":{"Length":{"line":4,"value":40+v}}}]}),
                ),
                17 => (
                    "sketch.set_formula",
                    json!({"node":6,"constraint":c,"formula":"P * 20"}),
                ),
                18 => (
                    "sketch.name_dimension",
                    json!({"node":6,"constraint":c,"name":format!("D{v}")}),
                ),
                19 => (
                    "sketch.edit_dimensions",
                    json!({"node":6,"ops":[{"op":"set_value","constraint":c,"value":30+v}],"clear_formulas":[c]}),
                ),
                20 => ("sketch.reference", json!({"node":6,"constraint":c})),
                21 => (
                    "hole.create",
                    json!({"support":{"node":7,"face":{"role":"end_cap","element":0}},"at":[v*5,v*4],"diameter":v}),
                ),
                22 => (
                    "sketch.create",
                    json!({"support":{"node":7,"face":{"role":"end_cap","element":0}}}),
                ),
                _ => ("feature.delete_many", json!({"nodes":[node, node+1]})),
            };
            if s.execute_json(id, &args).is_ok() {
                let doc = s.active().unwrap().document().clone();
                if states.last() != Some(&doc) {
                    states.push(doc);
                }
            }
            let _ = step;
        }
        for (i, want) in states.iter().enumerate().rev().skip(1) {
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(
                s.active().unwrap().document(),
                want,
                "round {round} undo to {i}"
            );
        }
        for (i, want) in states.iter().enumerate().skip(1) {
            run(&mut s, "edit.redo", json!({}));
            assert_eq!(
                s.active().unwrap().document(),
                want,
                "round {round} redo to {i}"
            );
        }
    }
}

fn sample(name: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.mfd");
    let mut s = Session::default();
    for (id, args) in &parts().into_iter().find(|p| p.0 == name).unwrap().1 {
        run(&mut s, id, args.clone());
    }
    run(&mut s, "doc.save_as", json!({"path": path}));
    std::fs::read(path).unwrap()
}

fn open(dir: &Path, bytes: &[u8]) -> Result<Session, String> {
    let path = dir.join("m.mfd");
    std::fs::write(&path, bytes).unwrap();
    let mut s = Session::default();
    s.execute_json("doc.open", &json!({"path": path}))
        .map_err(|e| e.to_string())?;
    s.scene().map_err(|e| e.to_string())?;
    s.tree().map_err(|e| e.to_string())?;
    Ok(s)
}

/// Every single-bit flip is either refused or changes nothing that matters.
#[test]
#[ignore = "AUDIT: slow in debug (passes); run with --ignored"]
fn bit_flips_are_detected_and_truncations_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = sample("extra");
    let good = open(dir.path(), &file).unwrap();
    let want = good.active().unwrap().document().clone();
    let mut harmless = Vec::new();
    for at in 0..file.len() {
        let mut bytes = file.clone();
        bytes[at] ^= 1 << (at % 8);
        if let Ok(s) = open(dir.path(), &bytes) {
            assert_eq!(
                *s.active().unwrap().document(),
                want,
                "silent change at byte {at}"
            );
            harmless.push(at);
        }
    }
    println!(
        "{} bytes, flips accepted with the same document: {harmless:?}",
        file.len()
    );
    for n in 0..file.len() {
        assert!(
            open(dir.path(), &file[..n]).is_err(),
            "truncated to {n} opened"
        );
    }
}

fn with_tree(file: &[u8], tree: &[u8]) -> Vec<u8> {
    let mut c = Container::from_bytes(file).unwrap();
    for section in &mut c.sections {
        if &section.tag() == b"TREE" {
            *section = Section::new(*b"TREE", Codec::Lz4, tree);
        }
    }
    c.to_bytes().unwrap()
}

/// All paths to numbers and strings of a JSON value.
fn leaves(v: &Value, path: String, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, v)| leaves(v, format!("{path}/{i}"), out)),
        Value::Object(o) => o.iter().for_each(|(k, v)| {
            leaves(
                v,
                format!("{path}/{}", k.replace('~', "~0").replace('/', "~1")),
                out,
            );
        }),
        _ => out.push(path),
    }
}

/// Well-formed JSON with absurd values, checksums correct: open and rebuild.
#[test]
fn absurd_values_in_a_stage_2_tree_never_panic_or_hang() {
    let dir = tempfile::tempdir().unwrap();
    let mut problems = std::collections::BTreeMap::new();
    let mut r = runner(22);
    let absurd = [
        json!(u64::MAX),
        json!(1u64 << 40),
        json!(100_000),
        json!(-1),
        json!(0),
        json!(1e300),
        json!(1e9),
        json!(null),
        json!(""),
        json!("x".repeat(100_000)),
        json!([]),
        json!({}),
        json!(true),
    ];
    let mut opened = 0;
    let mut slowest = (Duration::ZERO, String::new());
    for name in ["extra", "enclosure", "flange", "stepped_shaft"] {
        let file = sample(name);
        let c = Container::from_bytes(&file).unwrap();
        let tree: Value = serde_json::from_slice(
            &c.sections
                .iter()
                .find(|x| &x.tag() == b"TREE")
                .unwrap()
                .data()
                .unwrap(),
        )
        .unwrap();
        let mut paths = Vec::new();
        leaves(&tree, String::new(), &mut paths);
        for _ in 0..900 {
            let at = &paths[draw(&mut r, &(0..paths.len()))];
            let with = &absurd[draw(&mut r, &(0..absurd.len()))];
            let mut t = tree.clone();
            *t.pointer_mut(at).unwrap() = with.clone();
            let bytes = with_tree(&file, &serde_json::to_vec(&t).unwrap());
            let what: String = format!("{name} {at} = {with}").chars().take(300).collect();
            let start = Instant::now();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Ok(mut s) = open(dir.path(), &bytes) {
                    let _ = s.execute_json("doc.design_mode", &json!({}));
                    let _ = s.scene();
                    let _ = s.execute_json("relations.list", &json!({}));
                    let _ = s.execute_json("param.list", &json!({}));
                    let _ = s.execute_json("sketch.measure", &json!({"node": 6}));
                    let _ = s.execute_json("doc.save", &json!({}));
                    Some(defects(&s))
                } else {
                    None
                }
            }));
            let took = start.elapsed();
            if took > slowest.0 {
                slowest = (took, what.clone());
            }
            match result {
                Err(p) => {
                    let m = p.downcast_ref::<String>().cloned().unwrap_or_default();
                    problems.entry(format!("PANIC {m}")).or_insert(what);
                }
                Ok(Some(d)) => {
                    opened += 1;
                    if !d.is_empty() {
                        problems.entry(format!("INVALID {}", d[0])).or_insert(what);
                    }
                }
                Ok(None) => {}
            }
        }
    }
    println!("{opened} of 3600 opened, slowest {slowest:?}");
    for (k, v) in &problems {
        println!("  {k}\n    {v}");
    }
    assert!(problems.is_empty());
}

/// What happens to fields this build does not know, at the current schema.
#[test]
fn unknown_fields_and_newer_schema() {
    let dir = tempfile::tempdir().unwrap();
    let file = sample("extra");
    let c = Container::from_bytes(&file).unwrap();
    let section = |tag: &[u8; 4]| -> Value {
        serde_json::from_slice(
            &c.sections
                .iter()
                .find(|x| &x.tag() == tag)
                .unwrap()
                .data()
                .unwrap(),
        )
        .unwrap()
    };
    let tree = section(b"TREE");
    let cases: [(&str, Damage); 5] = [
        ("tree", Box::new(|t| t["future_tree"] = json!(1))),
        (
            "node",
            Box::new(|t| t["nodes"][5]["future_node"] = json!(1)),
        ),
        (
            "param object",
            Box::new(|t| t["nodes"][6]["params"][0][1]["future_field"] = json!(1)),
        ),
        (
            "param",
            Box::new(|t| {
                let p = t["nodes"][6]["params"].as_array_mut().unwrap();
                let mut extra = p[0].clone();
                extra[0] = json!("future_param");
                p.push(extra);
            }),
        ),
        (
            "sketch data",
            Box::new(|t| {
                fn walk(v: &mut Value) {
                    if let Some(o) = v.as_object_mut() {
                        if o.contains_key("next_entity") {
                            o.insert("future_sketch".into(), json!(1));
                        }
                        o.values_mut().for_each(walk);
                    } else if let Some(a) = v.as_array_mut() {
                        a.iter_mut().for_each(walk);
                    }
                }
                walk(t);
            }),
        ),
    ];
    for (what, edit) in cases {
        let mut t = tree.clone();
        edit(&mut t);
        let bytes = with_tree(&file, &serde_json::to_vec(&t).unwrap());
        match open(dir.path(), &bytes) {
            Err(e) => {
                println!("unknown {what} field: refused: {e}");
                assert!(e.contains("future_") && e.contains("newer"), "{what}: {e}");
            }
            Ok(mut s) => {
                assert!(
                    !["tree", "node", "param object"].contains(&what),
                    "{what}: opened"
                );
                let report = s.execute_json("doc.design_mode", &json!({}));
                let errors = report.map(|r| r.errors).unwrap_or_default();
                s.execute_json("doc.save", &json!({})).unwrap();
                let saved = std::fs::read(dir.path().join("m.mfd")).unwrap();
                let c = Container::from_bytes(&saved).unwrap();
                let text = c
                    .sections
                    .iter()
                    .find(|x| &x.tag() == b"TREE")
                    .unwrap()
                    .data()
                    .unwrap();
                let kept = String::from_utf8_lossy(&text).contains("future_");
                println!("unknown {what} field: opened, kept on save: {kept}, errors {errors:?}");
            }
        }
    }
    // A newer schema is refused by name.
    let mut c = Container::from_bytes(&file).unwrap();
    for s in &mut c.sections {
        if &s.tag() == b"MANI" {
            let mut m: Value = serde_json::from_slice(&s.data().unwrap()).unwrap();
            m["schema_version"] = json!(4);
            *s = Section::new(*b"MANI", Codec::Raw, &serde_json::to_vec(&m).unwrap());
        }
    }
    let refused = open(dir.path(), &c.to_bytes().unwrap()).err().unwrap();
    println!("schema 4: {refused}");
    assert!(refused.contains("newer"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn several_damaged_bytes_never_panic(edits in proptest::collection::vec(
        (any::<prop::sample::Index>(), any::<u8>()), 1..12)) {
        static FILE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let mut bytes = FILE.get_or_init(|| sample("extra")).clone();
        for (i, b) in edits {
            let at = i.index(bytes.len());
            bytes[at] = b;
        }
        let dir = tempfile::tempdir().unwrap();
        let _ = open(dir.path(), &bytes);
    }
}

/// One thread and eight give the same saved tree and display cache.
#[test]
fn stage_2_parts_are_the_same_on_any_thread_count() {
    let pool = |n| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap()
    };
    for (name, _) in parts() {
        let sections = |bytes: &[u8]| -> Vec<(Vec<u8>, Vec<u8>)> {
            let c = Container::from_bytes(bytes).unwrap();
            c.sections
                .iter()
                .filter(|s| &s.tag() == b"TREE" || &s.tag() == b"DISP")
                .map(|s| (s.tag().to_vec(), s.data().unwrap()))
                .collect()
        };
        let one = pool(1).install(|| sections(&sample(&name)));
        let eight = pool(8).install(|| sections(&sample(&name)));
        assert!(one == eight, "{name} differs between 1 and 8 threads");
    }
}
