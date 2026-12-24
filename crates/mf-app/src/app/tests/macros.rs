//! For any panel interaction, replaying the recorded macro on the starting
//! document gives the same document.
//!
//! Every kind in the feature registry that the panel can edit is put through
//! typed values, check boxes, choices and formulas (set, changed, typed over
//! and cleared), then the macro recorded from the empty program onwards is
//! replayed into a second one and the two documents are compared.

use mf_feat::{SKETCH, UnitKind, ValueType};
use serde_json::{Value as Json, json};

use super::*;
use crate::panel::{self, FeaturePanel, Field};
use crate::script::{self, Macro};

/// A program with nothing open that records from its first command.
fn recording() -> Harness {
    let mut h = Harness::empty();
    h.app.state.recording = Some(Macro::default());
    h
}

/// Every node of the active document, without the derived state.
fn image(h: &Harness) -> Vec<Json> {
    let open = h.app.state.session.active().expect("a document");
    let nodes = open.document().nodes();
    nodes
        .map(|n| {
            let mut json = serde_json::to_value(n).expect("a node as JSON");
            json.as_object_mut().expect("an object").remove("state");
            json
        })
        .collect()
}

/// Replays what `h` recorded into a new program and compares the documents.
fn replays(h: &Harness, case: &str) {
    let text = h.app.state.recording.as_ref().expect("recording").text();
    let mut other = Harness::empty();
    for (line, step) in script::parse(&text).expect("a readable macro") {
        let done = other.app.state.session.execute(&step.id, &step.args);
        if let Err(e) = done {
            panic!(
                "{case}: line {line} '{}' does not replay: {e}\n{text}",
                step.id
            );
        }
    }
    let (kept, replayed) = (image(h), image(&other));
    assert_eq!(kept.len(), replayed.len(), "{case}\n{text}");
    for (a, b) in kept.iter().zip(&replayed) {
        assert_eq!(a, b, "{case}\n{text}");
    }
}

const RECT: [[f64; 2]; 4] = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];

pub(super) fn polygon(points: &[[f64; 2]]) -> Vec<Json> {
    let mut ops: Vec<Json> = points
        .iter()
        .map(|p| json!({"op": "add_point", "at": p}))
        .collect();
    let n = points.len();
    ops.extend((0..n).map(|i| json!({"op": "add_line", "start": i, "end": (i + 1) % n})));
    ops
}

pub(super) fn sketch(h: &mut Harness, support: Json, ops: Vec<Json>) -> u64 {
    h.run("sketch.create", json!({ "support": support }));
    let node = newest(h);
    h.run("sketch.edit", json!({"node": node, "ops": ops}));
    node
}

fn newest(h: &Harness) -> u64 {
    let open = h.app.state.session.active().expect("a document");
    open.document().nodes().map(|n| n.id.0).max().unwrap_or(0)
}

fn face(node: u64, role: &str) -> Json {
    json!({"node": node, "face": {"role": role}})
}

fn corner(node: u64, a: u64, b: u64) -> Json {
    json!({"node": node, "edge": {"faces":
        [{"role": "side", "element": a}, {"role": "side", "element": b}]}})
}

/// A 60 x 40 x 20 pad; the sketch's lines are 4 to 7.
pub(super) fn padded(h: &mut Harness) -> u64 {
    let profile = sketch(h, json!(2), polygon(&RECT));
    h.run(
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": profile, "length": 20}}),
    );
    newest(h)
}

/// A square off the axis of the yz plane, and the axis as line 10.
fn turned(h: &mut Harness, square: [[f64; 2]; 4]) -> u64 {
    let mut ops = polygon(&square);
    ops.push(json!({"op": "add_point", "at": [0, 0]}));
    ops.push(json!({"op": "add_point", "at": [30, 0]}));
    ops.push(json!({"op": "add_line", "start": 8, "end": 9}));
    ops.push(json!({"op": "set_construction", "entity": 10, "on": true}));
    sketch(h, json!(4), ops)
}

/// A pad with a hole in it, the object of the patterns.
fn drilled(h: &mut Harness) -> u64 {
    let pad = padded(h);
    h.run(
        "hole.create",
        json!({"support": face(pad, "end_cap"), "at": [10, 10], "diameter": 6}),
    );
    newest(h)
}

/// What a panel of `kind` needs before it can be accepted: the model it is
/// inserted into and the values of its reference fields. `None` for a kind
/// without an entry here, which then has to work with its defaults.
pub(super) fn fixture(h: &mut Harness, kind: &str) -> Option<Vec<(&'static str, Json)>> {
    h.run("doc.new_part", json!({"name": "Part"}));
    let fields = match kind {
        "part.pad" => vec![("profile", json!(sketch(h, json!(2), polygon(&RECT))))],
        "part.pocket" => {
            let pad = padded(h);
            let ops = vec![
                json!({"op": "add_point", "at": [30, 20]}),
                json!({"op": "add_circle", "center": 0, "radius": 5}),
            ];
            vec![("profile", json!(sketch(h, face(pad, "end_cap"), ops)))]
        }
        "part.shaft" => {
            let profile = turned(h, [[0.0, 10.0], [0.0, 25.0], [30.0, 25.0], [30.0, 10.0]]);
            vec![("profile", json!(profile)), ("axis", json!(10))]
        }
        "part.groove" => {
            let first = turned(h, [[0.0, 10.0], [0.0, 25.0], [30.0, 25.0], [30.0, 10.0]]);
            h.run(
                "feature.insert",
                json!({"kind": "part.shaft", "params": {"profile": first, "axis": 10}}),
            );
            let cut = turned(h, [[12.0, 20.0], [12.0, 30.0], [18.0, 30.0], [18.0, 20.0]]);
            vec![("profile", json!(cut)), ("axis", json!(10))]
        }
        "part.hole" => {
            let pad = padded(h);
            vec![("support", face(pad, "end_cap"))]
        }
        "part.fillet" | "part.chamfer" => {
            let pad = padded(h);
            vec![("edges", json!([corner(pad, 4, 5)]))]
        }
        "part.draft" => {
            let pad = padded(h);
            let side = json!({"node": pad, "face": {"role": "side", "element": 4}});
            vec![("faces", json!([side])), ("neutral", json!(2))]
        }
        "part.shell" => {
            let pad = padded(h);
            vec![("faces_to_remove", json!([face(pad, "end_cap")]))]
        }
        "part.thickness" => {
            let pad = padded(h);
            vec![("faces", json!([face(pad, "start_cap")]))]
        }
        "part.rect_pattern" => {
            let hole = drilled(h);
            vec![("object", json!([hole])), ("direction_1", json!(3))]
        }
        "part.circ_pattern" => {
            let hole = drilled(h);
            vec![("object", json!([hole])), ("axis", json!(2))]
        }
        "part.mirror" => {
            let pad = padded(h);
            vec![("object", json!([pad])), ("plane", json!(3))]
        }
        _ => return None,
    };
    Some(fields)
}

fn open_panel(h: &mut Harness) -> &mut FeaturePanel {
    h.app.state.panel.as_mut().expect("a panel")
}

fn numeric_fields(h: &mut Harness) -> Vec<usize> {
    let panel = open_panel(h);
    let fields = &panel.fields;
    (0..fields.len())
        .filter(|&i| fields[i].numeric() && fields[i].applies(fields))
        .collect()
}

/// The field's present value written as a formula.
fn as_formula(field: &Field) -> String {
    let unit = match field.spec.unit {
        UnitKind::Length => "mm",
        UnitKind::Angle => "deg",
        _ => "",
    };
    format!("{}{unit}", field.texts[0])
}

fn set_formula(h: &mut Harness, at: usize, times_one: bool) {
    let field = &mut open_panel(h).fields[at];
    let formula = match &field.formula {
        Some(old) if times_one => format!("({old}) * 1"),
        _ => as_formula(field),
    };
    field.type_in(format!("={formula}"));
}

/// Types the field's present value over it, which drops its formula.
fn type_over(h: &mut Harness, at: usize) {
    let field = &mut open_panel(h).fields[at];
    let text = field.texts[0].clone();
    field.type_in(text);
}

/// OK; a panel that refuses the values is cancelled. True if it was kept.
fn accept(h: &mut Harness) -> bool {
    panel::ok(&mut h.app.state);
    let kept = h.app.state.panel.is_none();
    panel::cancel(&mut h.app.state);
    h.settle();
    kept
}

/// Opens the panel of `node`, does `change` and accepts.
fn edit(h: &mut Harness, node: u64, change: impl FnOnce(&mut Harness)) -> bool {
    panel::open_edit(&mut h.app.state, mf_doc::NodeId(node)).expect("the panel opens");
    change(h);
    accept(h)
}

/// The interactions with an existing feature.
fn edits(h: &mut Harness, node: u64, case: &str) {
    let mut kept = 0;
    kept += usize::from(edit(h, node, |_| {}));
    panel::open_edit(&mut h.app.state, mf_doc::NodeId(node)).expect("the panel opens");
    let numbers = numeric_fields(h);
    panel::cancel(&mut h.app.state);
    for &at in &numbers {
        // Set, change, type a value over it, set again, clear.
        kept += usize::from(edit(h, node, |h| set_formula(h, at, false)));
        kept += usize::from(edit(h, node, |h| set_formula(h, at, true)));
        kept += usize::from(edit(h, node, |h| type_over(h, at)));
        kept += usize::from(edit(h, node, |h| set_formula(h, at, false)));
        kept += usize::from(edit(h, node, |h| open_panel(h).fields[at].formula = None));
    }
    // Every number at once: formulas, then values over all of them.
    let all = numbers.clone();
    kept += usize::from(edit(h, node, move |h| {
        all.iter().for_each(|&at| set_formula(h, at, false));
    }));
    let all = numbers.clone();
    kept += usize::from(edit(h, node, move |h| {
        all.iter().for_each(|&at| type_over(h, at));
    }));
    // Check boxes and lists, each there and back.
    panel::open_edit(&mut h.app.state, mf_doc::NodeId(node)).expect("the panel opens");
    let switches: Vec<(usize, Vec<String>)> = open_panel(h)
        .fields
        .iter()
        .enumerate()
        .filter_map(|(at, f)| match f.spec.ty {
            ValueType::Bool => Some((at, vec!["true".to_owned(), "false".to_owned()])),
            _ if !f.spec.choices.is_empty() => Some((at, f.spec.choices.clone())),
            _ => None,
        })
        .collect();
    panel::cancel(&mut h.app.state);
    for (at, words) in switches {
        for word in words {
            kept += usize::from(edit(h, node, |h| {
                open_panel(h).fields[at].texts = vec![word];
            }));
        }
    }
    // A cancelled edit leaves nothing in the macro.
    panel::open_edit(&mut h.app.state, mf_doc::NodeId(node)).expect("the panel opens");
    if let Some(&at) = numbers.first() {
        set_formula(h, at, false);
        panel::apply(&mut h.app.state);
    }
    panel::cancel(&mut h.app.state);
    assert!(kept > 0, "{case}: no edit was accepted");
}

#[test]
fn every_feature_panel_records_a_macro_that_replays() {
    let kinds: Vec<(String, bool)> = {
        let h = Harness::empty();
        let features = h.app.state.session.features();
        features
            .schemas()
            // A sketch is edited in the Sketcher, and a kind without
            // parameters has no panel.
            .filter(|s| s.kind != SKETCH && !s.params.is_empty())
            // An instance is placed by `product.insert_instance`; below.
            .filter(|s| s.kind != mf_doc::product::INSTANCE_KIND)
            .map(|s| (s.kind.clone(), s.produces == mf_feat::Produces::Solid))
            .collect()
    };
    assert!(kinds.len() >= 20, "{kinds:?}");
    for (kind, _) in &kinds {
        let mut h = recording();
        let fixture = fixture(&mut h, kind).unwrap_or_default();
        panel::open_insert(&mut h.app.state, kind).expect("the panel opens");
        for (name, value) in &fixture {
            let panel = open_panel(&mut h);
            let field = panel.fields.iter_mut().find(|f| f.spec.name == *name);
            field.expect("a field of that name").set_value(value);
        }
        // Inserted with a formula on the first number.
        if let Some(&at) = numeric_fields(&mut h).first() {
            set_formula(&mut h, at, false);
        }
        panel::apply(&mut h.app.state);
        let error = open_panel(&mut h).error.clone();
        assert!(accept(&mut h), "{kind}: not inserted: {error:?}");
        let node = newest_of(&h, kind);
        replays(&h, &format!("{kind}, inserted"));
        edits(&mut h, node, kind);
        replays(&h, kind);
        println!(
            "macro replay: {kind}: {} lines",
            h.app.state.recording.as_ref().map_or(0, Macro::len)
        );
    }
}

fn newest_of(h: &Harness, kind: &str) -> u64 {
    let open = h.app.state.session.active().expect("a document");
    let found = open.document().nodes().filter(|n| n.kind == kind);
    found.map(|n| n.id.0).max().expect("the new feature")
}

#[test]
fn a_formula_replaced_by_a_value_replays() {
    let mut h = recording();
    h.run("doc.new_part", json!({"name": "Part"}));
    let pad = padded(&mut h);
    h.run(
        "feature.set_formula",
        json!({"node": pad, "name": "length", "formula": "2mm * 4"}),
    );
    assert!(edit(&mut h, pad, |h| {
        let panel = open_panel(h);
        let field = panel.fields.iter_mut().find(|f| f.spec.name == "length");
        field.expect("a length").type_in("25".to_owned());
    }));
    let text = h
        .app
        .state
        .recording
        .as_ref()
        .map(Macro::text)
        .unwrap_or_default();
    let clear = text.find("feature.clear_formula").expect("cleared");
    let set = text.find("feature.set_params").expect("set");
    assert!(clear < set, "{text}");
    replays(&h, "formula to value");
}

#[test]
fn a_profile_sketched_from_the_panel_and_a_placed_instance_replay() {
    let mut h = recording();
    h.run("doc.new_part", json!({"name": "Part"}));
    // New sketch from the pad panel: the panel is set aside and comes back.
    panel::open_insert(&mut h.app.state, "part.pad").expect("the panel opens");
    panel::new_sketch(&mut h.app.state, 0).expect("a sketch starts");
    h.settle();
    h.click_on("xy plane");
    h.wait();
    let node = h.app.state.sketch.as_ref().expect("in the sketch").node.0;
    h.run("sketch.edit", json!({"node": node, "ops": polygon(&RECT)}));
    h.run("sketch.exit", json!({}));
    h.wait();
    assert!(accept(&mut h), "the pad is not kept");
    replays(&h, "new sketch from a panel");

    // A placement edited in the panel, with a part placed from a file.
    let mut h = recording();
    h.run("doc.new_part", json!({"name": "Brick"}));
    h.run(
        "feature.insert",
        json!({"kind": "prim.block", "params": {}}),
    );
    let file = h.dir.path().join("brick.mfd").display().to_string();
    h.run("doc.save_as", json!({ "path": file }));
    h.run("doc.new_product", json!({"name": "Wall"}));
    let product = h.dir.path().join("wall.mfd").display().to_string();
    h.run("doc.save_as", json!({ "path": product }));
    h.run("product.insert_instance", json!({"path": "brick.mfd"}));
    let instance = newest_of(&h, mf_doc::product::INSTANCE_KIND);
    let opens = panel::open_edit(&mut h.app.state, mf_doc::NodeId(instance)).is_ok();
    if opens {
        let panel = open_panel(&mut h);
        if let Some(text) = panel.fields.first_mut().and_then(|f| f.texts.first_mut()) {
            *text = "25".to_owned();
        }
        assert!(accept(&mut h), "the placement is not kept");
    }
    replays(&h, "instance");
}

#[test]
fn the_parameter_window_records_a_macro_that_replays() {
    let mut h = recording();
    h.run("doc.new_part", json!({"name": "Part"}));
    let window = |h: &mut Harness, name: &str, text: &str| {
        h.retype("Name", name);
        h.retype("Value or formula", text);
        h.run("knowledge.ok", json!({}));
    };
    for (name, text) in [("Width", "60"), ("Depth", "=Width / 2")] {
        h.run("knowledge.new", json!({}));
        window(&mut h, name, text);
    }
    // Renamed with a new formula, then a value over the formula.
    h.run("knowledge.edit", json!({"name": "Depth"}));
    window(&mut h, "Deep", "=Width / 3");
    h.run("knowledge.edit", json!({"name": "Deep"}));
    window(&mut h, "Deep", "12");
    // Refused after the rename: neither line may be recorded.
    h.run("knowledge.edit", json!({"name": "Deep"}));
    window(&mut h, "Other", "=Nothing + 1");
    h.run("knowledge.cancel", json!({}));
    replays(&h, "parameter window");
}
