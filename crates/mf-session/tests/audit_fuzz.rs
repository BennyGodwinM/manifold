//! Stage 2 audit: hostile arguments to the new commands never panic, hang or
//! leave an invalid body.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod audit_common;

use audit_common::{Findings, any_json, draw, number, padded, rect_sketch, run, runner, script};
use mf_session::{Session, command_table};
use proptest::prelude::*;
use proptest::strategy::Union;
use serde_json::{Map, Value, json};

const SIDES: [&str; 4] = ["left", "right", "inward", "outward"];

fn op() -> impl Strategy<Value = Value> {
    let id = || prop_oneof![8 => 0u64..14, 1 => 14u64..60, 1 => Just(u64::MAX)];
    let ids = move || proptest::collection::vec(id(), 0..6);
    let xy = || (number(), number()).prop_map(|(a, b)| json!([a, b]));
    let entities = ids;
    let kind = (
        proptest::sample::select(vec![
            "Coincident",
            "Horizontal",
            "Vertical",
            "Parallel",
            "Perpendicular",
            "Collinear",
            "EqualLength",
            "Angle",
            "Tangent",
            "Concentric",
            "EqualRadius",
            "Symmetric",
            "Midpoint",
            "Fix",
            "Distance",
            "HorizontalDistance",
            "VerticalDistance",
            "PointLineDistance",
            "Length",
            "Radius",
            "Diameter",
            "SemiAxis",
        ]),
        id(),
        id(),
        id(),
        number(),
        proptest::collection::vec(number(), 0..6),
    )
        .prop_map(|(k, a, b, c, v, values)| {
            let body = match k {
                "Horizontal" | "Vertical" => json!({"line": a}),
                "Symmetric" => json!({"a": a, "b": b, "line": c}),
                "Midpoint" => json!({"point": a, "line": b}),
                "Fix" => json!({"entity": a, "values": values}),
                "Distance" | "HorizontalDistance" | "VerticalDistance" | "Angle" => {
                    json!({"a": a, "b": b, "value": v})
                }
                "PointLineDistance" => json!({"point": a, "line": b, "value": v}),
                "Length" => json!({"line": a, "value": v}),
                "Radius" | "Diameter" => json!({"curve": a, "value": v}),
                "SemiAxis" => json!({"curve": a, "major": true, "value": v}),
                _ => json!({"a": a, "b": b}),
            };
            let mut outer = Map::new();
            outer.insert(k.to_owned(), body);
            json!({"op": "add_constraint", "kind": Value::Object(outer)})
        });
    Union::new(vec![
        kind.boxed(),
        xy().prop_map(|p| json!({"op":"add_point","at":p})).boxed(),
        (id(), id()).prop_map(|(a, b)| json!({"op":"add_line","start":a,"end":b})).boxed(),
        (id(), number()).prop_map(|(c, r)| json!({"op":"add_circle","center":c,"radius":r})).boxed(),
        (id(), id(), id(), any::<bool>())
            .prop_map(|(c, a, b, w)| json!({"op":"add_arc","center":c,"start":a,"end":b,"ccw":w}))
            .boxed(),
        (id(), number(), number(), number())
            .prop_map(|(c, a, b, g)| json!({"op":"add_ellipse","center":c,"radius_x":a,"radius_y":b,"angle":g}))
            .boxed(),
        ids().prop_map(|p| json!({"op":"add_spline","points":p})).boxed(),
        (id(), number()).prop_map(|(c, v)| json!({"op":"set_value","constraint":c,"value":v})).boxed(),
        (id(), any::<bool>()).prop_map(|(c, v)| json!({"op":"set_driving","constraint":c,"driving":v})).boxed(),
        (id(), any::<bool>()).prop_map(|(c, v)| json!({"op":"set_construction","entity":c,"on":v})).boxed(),
        id().prop_map(|c| json!({"op":"remove","entity":c})).boxed(),
        (id(), xy()).prop_map(|(c, p)| json!({"op":"trim","entity":c,"pick":p})).boxed(),
        (id(), any::<bool>())
            .prop_map(|(c, e)| json!({"op":"extend","entity":c,"end": if e {"start"} else {"end"}}))
            .boxed(),
        (id(), xy()).prop_map(|(c, p)| json!({"op":"break","entity":c,"at":p})).boxed(),
        (id(), id(), number()).prop_map(|(a, b, r)| json!({"op":"fillet","a":a,"b":b,"radius":r})).boxed(),
        (id(), id(), number(), number())
            .prop_map(|(a, b, c, d)| json!({"op":"chamfer","a":a,"b":b,"d1":c,"d2":d}))
            .boxed(),
        (id(), xy(), id(), xy(), any::<bool>())
            .prop_map(|(a, p, b, q, k)| json!({"op":"trim_corner","a":a,"pick_a":p,"b":b,"pick_b":q,"both":k}))
            .boxed(),
        (id(), xy()).prop_map(|(c, p)| json!({"op":"break_piece","entity":c,"pick":p})).boxed(),
        (entities(), xy()).prop_map(|(e, v)| json!({"op":"translate","entities":e,"by":v})).boxed(),
        (entities(), xy(), number())
            .prop_map(|(e, c, a)| json!({"op":"rotate","entities":e,"center":c,"angle":a}))
            .boxed(),
        (entities(), xy(), number())
            .prop_map(|(e, c, a)| json!({"op":"scale","entities":e,"center":c,"factor":a}))
            .boxed(),
        (entities(), id()).prop_map(|(e, a)| json!({"op":"mirror_move","entities":e,"axis":a})).boxed(),
        id().prop_map(|c| json!({"op":"close_arc","entity":c})).boxed(),
        id().prop_map(|c| json!({"op":"complement_arc","entity":c})).boxed(),
        (entities(), number(), 0usize..4, any::<bool>())
            .prop_map(|(e, d, s, j)| json!({"op":"offset","entities":e,"distance":d,
                "side": SIDES[s],"join": if j {"arc"} else {"extend"}}))
            .boxed(),
        (entities(), id(), any::<bool>())
            .prop_map(|(e, a, k)| json!({"op":"mirror","entities":e,"axis":a,"keep_symmetry":k}))
            .boxed(),
        (entities(), xy()).prop_map(|(e, v)| json!({"op":"translate_copy","entities":e,"by":v})).boxed(),
        (entities(), xy(), prop_oneof![0u64..6, Just(u64::MAX), Just(1_000_000)], number())
            .prop_map(|(e, c, n, a)| json!({"op":"rotate_copy","entities":e,"center":c,"count":n,"angle":a}))
            .boxed(),
        (entities(), xy(), number())
            .prop_map(|(e, c, a)| json!({"op":"scale_copy","entities":e,"center":c,"factor":a}))
            .boxed(),
        (id(), xy()).prop_map(|(p, to)| json!({"op":"drag","point":p,"to":to})).boxed(),
    ])
}

/// Rectangle (0..7), a circle (8,9) and an arc (10..13).
fn start_sketch() -> (Session, u64) {
    let (mut s, sketch, _) = padded();
    run(
        &mut s,
        "sketch.edit",
        json!({"node": sketch, "ops": [
            {"op":"add_point","at":[10,10]}, {"op":"add_circle","center":8,"radius":4},
            {"op":"add_point","at":[25,10]}, {"op":"add_point","at":[30,10]},
            {"op":"add_point","at":[25,15]}, {"op":"add_arc","center":10,"start":11,"end":12},
        ]}),
    );
    (s, sketch)
}

#[test]
fn random_sketch_ops_never_panic() {
    let mut found = Findings::default();
    let mut r = runner(1);
    let ops = proptest::collection::vec(op(), 1..6);
    for round in 0..60 {
        let (mut s, sketch) = start_sketch();
        for _ in 0..60 {
            let ops = draw(&mut r, &ops);
            found.try_command(&mut s, "sketch.edit", &json!({"node": sketch, "ops": ops}));
        }
        // Whatever was accepted still measures and survives save and reopen.
        found.try_command(&mut s, "sketch.measure", &json!({"node": sketch}));
        if round % 10 == 0 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.mfd");
            run(&mut s, "doc.save_as", json!({"path": path}));
            let mut again = Session::default();
            found.try_command(&mut again, "doc.open", &json!({"path": path}));
        }
    }
    found.finish("sketch.edit random ops");
}

#[test]
fn malformed_sketch_ops_are_refused() {
    let mut found = Findings::default();
    let mut r = runner(2);
    let (mut s, sketch) = start_sketch();
    let names = proptest::sample::select(vec![
        "add_point",
        "add_line",
        "trim",
        "offset",
        "fillet",
        "drag",
        "rotate_copy",
        "nope",
        "",
    ]);
    let fields = proptest::collection::vec(
        (
            proptest::sample::select(vec![
                "at", "start", "end", "center", "radius", "points", "kind", "entity", "entities",
                "pick", "a", "b", "distance", "side", "count", "to", "point", "axis", "extra",
            ]),
            any_json(),
        ),
        0..5,
    );
    for _ in 0..4000 {
        let mut o: Map<String, Value> = draw(&mut r, &fields)
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        o.insert("op".to_owned(), json!(draw(&mut r, &names)));
        found.try_command(&mut s, "sketch.edit", &json!({"node": sketch, "ops": [o]}));
    }
    // Non-finite numbers cannot be written in JSON; NaN arrives as null.
    for bad in [
        json!([f64::NAN, 0.0]),
        json!([f64::INFINITY, 0.0]),
        json!([1e300, 0.0]),
    ] {
        let ops = json!({"node": sketch, "ops": [{"op":"add_point","at": bad}]});
        assert!(s.execute_json("sketch.edit", &ops).is_err(), "{ops}");
    }
    found.finish("sketch.edit malformed");
}

#[test]
fn thousands_of_entities_in_one_edit() {
    let (mut s, sketch) = start_sketch();
    let mut found = Findings::default();
    let many: Vec<Value> = (0..9_000)
        .map(|i| json!({"op":"add_point","at":[f64::from(i % 100), f64::from(i / 100)]}))
        .collect();
    found.try_command(&mut s, "sketch.edit", &json!({"node": sketch, "ops": many}));
    let too_many: Vec<Value> = vec![json!({"op":"add_point","at":[0,0]}); 10_001];
    assert!(
        s.execute_json("sketch.edit", &json!({"node": sketch, "ops": too_many}))
            .is_err()
    );
    found.finish("sketch.edit thousands");
}

const KINDS: [&str; 24] = [
    "part.pad",
    "part.pocket",
    "part.shaft",
    "part.groove",
    "part.hole",
    "part.fillet",
    "part.chamfer",
    "part.draft",
    "part.shell",
    "part.thickness",
    "part.rect_pattern",
    "part.circ_pattern",
    "part.mirror",
    "ref.plane",
    "ref.axis_system",
    "sketch.sketch",
    "part.body",
    "prim.block",
    "prim.cylinder",
    "prim.cone",
    "prim.sphere",
    "prim.torus",
    "prim.prism",
    "asm.group",
];

/// Values that look like what a parameter wants.
fn plausible(sketch: u64, pad: u64) -> impl Strategy<Value = Value> {
    let element = 0u64..10;
    let role = || proptest::sample::select(vec!["side", "start_cap", "end_cap", "nope"]);
    let face = (role(), element.clone())
        .prop_map(move |(r, e)| json!({"node": pad, "face": {"role": r, "element": e}}));
    let edge = (role(), element.clone(), role(), element).prop_map(move |(r, e, q, f)| {
        json!({"node": pad, "edge": {"faces": [{"role": r, "element": e}, {"role": q, "element": f}]}})
    });
    prop_oneof![
        4 => number().prop_map(|v| json!(v)),
        2 => (0u64..12).prop_map(Value::from),
        1 => Just(json!(sketch)),
        1 => Just(json!(pad)),
        1 => any::<bool>().prop_map(Value::from),
        1 => proptest::sample::select(vec![
            "dimension", "through_all", "up_to_next", "up_to_last", "up_to_plane", "simple",
            "counterbored", "countersunk", "flat", "pointed", "inward", "outward", "both",
            "distance_angle", "two_distances", "instances_spacing", "instances_length",
            "spacing_length", "complete_crown", "tangent", "minimal",
        ]).prop_map(Value::from),
        2 => (number(), number(), number()).prop_map(|(a, b, c)| json!([a, b, c])),
        2 => face.clone(),
        2 => proptest::collection::vec(face.clone(), 0..5).prop_map(Value::from),
        2 => proptest::collection::vec(edge, 0..5).prop_map(Value::from),
        1 => proptest::collection::vec(face, 1..3)
            .prop_flat_map(|f| number().prop_map(move |t| json!([{"faces": f, "thickness": t}]))),
        1 => proptest::collection::vec(0u64..12, 0..4).prop_map(|v| json!(v)),
        1 => proptest::collection::vec((0i64..5, 0i64..5), 0..4).prop_map(|v| json!(v)),
        1 => any_json(),
    ]
}

fn insert_fuzz(kinds: &[&str], seed: u8, cases: usize) {
    let mut found = Findings::default();
    let mut r = runner(seed);
    let (mut s, sketch, pad) = padded();
    // A circle inside the pad for the sketch-based features, and an axis line.
    let circle = run(&mut s, "sketch.create", json!({"support": 2}))
        .node
        .unwrap()
        .0;
    run(
        &mut s,
        "sketch.edit",
        json!({"node": circle, "ops": [
            {"op":"add_point","at":[10,10]}, {"op":"add_circle","center":0,"radius":3},
            {"op":"add_point","at":[0,0]}, {"op":"add_point","at":[0,30]},
            {"op":"add_line","start":2,"end":3}, {"op":"set_construction","entity":4,"on":true},
        ]}),
    );
    let value = plausible(circle, pad);
    let _ = sketch;
    for kind in kinds {
        let Some(schema) = s.features().schema(kind).cloned() else {
            panic!("no kind {kind}");
        };
        let names: Vec<String> = schema.params.iter().map(|p| p.name.clone()).collect();
        for case in 0..cases {
            let mut params = Map::new();
            // Half the cases start from the valid references.
            if case % 2 == 0 {
                for p in &schema.params {
                    let given = match format!("{:?}", p.ty).as_str() {
                        "SketchRef" => json!(circle),
                        "Support" => json!(2),
                        "Edges" => json!([{"node": pad, "edge": {"faces": [
                            {"role":"side","element":4},{"role":"side","element":5}]}}]),
                        "Faces" => json!([{"node": pad, "face": {"role":"end_cap","element":0}}]),
                        "Direction" => json!([0, 0, 1]),
                        "Axis" => json!(4),
                        _ => continue,
                    };
                    params.insert(p.name.clone(), given);
                }
            }
            if !names.is_empty() {
                let n = draw(&mut r, &(1usize..4));
                for _ in 0..n {
                    let i = draw(&mut r, &(0..names.len()));
                    params.insert(names[i].clone(), draw(&mut r, &value));
                }
            }
            let args = json!({"kind": kind, "params": params});
            if found.try_command(&mut s, "feature.insert", &args).is_some() {
                found.try_command(&mut s, "edit.undo", &json!({}));
            }
        }
        println!("  {kind}: {} accepted so far", found.accepted);
    }
    found.finish("feature.insert");
}

#[test]
fn random_sketch_based_features_never_panic() {
    insert_fuzz(&KINDS[..5], 3, 500);
}

#[test]
fn random_dress_up_features_never_panic() {
    insert_fuzz(&KINDS[5..10], 4, 500);
}

#[test]
fn random_patterns_never_panic() {
    insert_fuzz(&KINDS[10..13], 5, 400);
}

#[test]
fn random_references_and_primitives_never_panic() {
    insert_fuzz(&KINDS[13..], 6, 250);
}

#[test]
fn random_command_arguments_never_panic() {
    let mut found = Findings::default();
    let mut r = runner(7);
    let dir = tempfile::tempdir().unwrap();
    let commands: Vec<String> = command_table()
        .into_iter()
        .map(|c| c.meta.id)
        .filter(|id| {
            !matches!(
                id.as_str(),
                "doc.open"
                    | "doc.save"
                    | "doc.save_as"
                    | "doc.recover"
                    | "doc.close"
                    | "debug.stress_product"
            )
        })
        .collect();
    let keys = proptest::sample::select(vec![
        "node",
        "nodes",
        "name",
        "to",
        "type",
        "value",
        "formula",
        "min",
        "max",
        "comment",
        "param",
        "constraint",
        "ops",
        "place",
        "clear_formulas",
        "support",
        "at",
        "point",
        "parent",
        "params",
        "kind",
        "index",
        "visible",
        "suppressed",
        "part",
        "origin",
        "direction",
        "definition",
        "path",
        "placement",
        "doc",
        "diameter",
    ]);
    let fields = proptest::collection::vec((keys, any_json()), 0..5);
    let _ = &dir;
    for id in &commands {
        let (mut s, sketch, pad) = padded();
        run(
            &mut s,
            "param.create",
            json!({"name": "L", "type": "length", "value": 5}),
        );
        for case in 0..400 {
            let mut args: Map<String, Value> = draw(&mut r, &fields)
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect();
            if case % 2 == 0 {
                args.insert("node".to_owned(), json!([sketch, pad, 1, 2][case / 2 % 4]));
            }
            if case % 4 == 0 {
                args.insert("name".to_owned(), json!(["L", "length", "x"][case / 4 % 3]));
            }
            found.try_command(&mut s, id, &Value::Object(args));
        }
    }
    found.finish("random command arguments");
}

#[test]
fn formulas_through_commands_never_panic() {
    let mut found = Findings::default();
    let mut s = Session::default();
    script(
        &mut s,
        r#"{"id":"doc.new_part","args":{}}
{"id":"param.create","args":{"name":"A","type":"length","value":"5mm"}}
{"id":"param.create","args":{"name":"B","type":"length","formula":"A * 2"}}"#,
    );
    let mut texts: Vec<String> = [
        "B",
        "B + 1mm",
        "A / 0",
        "1mm / 0",
        "0/0",
        "1e308 * 10",
        "-1e308 * 10",
        "1e999",
        "sqrt(-1)",
        "ln(0)",
        "asin(2)",
        "5mm + 30deg",
        "A ^ A",
        "A ^ 1e9",
        "2 ^ 2 ^ 2 ^ 2 ^ 30",
        "floor(1e300)",
        "int(1e300)",
        "round(1e300)",
        "mod(1, 0)",
        "min()",
        "max(1)",
        "\"a\" + \"b\"",
        "if(1, 2, 3)",
        "`A`",
        "`",
        "\"",
        "((((",
        "))))",
        "1..2",
        "1mm mm",
        "5 kg/m3",
        "mm^99",
        "mm^-9 * mm^9",
        "A\\B\\C",
        "",
        "   ",
        "\u{0}",
        "é * 2",
        "💥",
    ]
    .iter()
    .map(|t| (*t).to_owned())
    .collect();
    for n in [100usize, 1_000, 100_000] {
        texts.push("(".repeat(n) + "1" + &")".repeat(n));
        texts.push("-".repeat(n) + "1");
        texts.push("1".to_owned() + &" + 1".repeat(n));
        texts.push("not ".repeat(n) + "true");
        texts.push("abs(".repeat(n) + "1" + &")".repeat(n));
        texts.push("1".to_owned() + &"^1".repeat(n));
        texts.push("9".repeat(n));
        texts.push("x".repeat(n));
    }
    let mut r = runner(8);
    let random = "([A-B]|[0-9]{1,3}|mm|deg|kg|[-+*/^()<>=!,.`\"\\\\ ]|sin|if|pi|e){0,30}";
    for _ in 0..5000 {
        texts.push(draw(&mut r, &random));
    }
    for t in &texts {
        for name in ["A", "B"] {
            found.try_command(&mut s, "param.set", &json!({"name": name, "formula": t}));
            found.try_command(&mut s, "param.set", &json!({"name": name, "value": t}));
        }
    }
    found.try_command(&mut s, "param.list", &json!({}));
    found.try_command(&mut s, "relations.list", &json!({}));
    found.finish("formulas through commands");
}

#[test]
fn rect_helper_is_used() {
    assert!(rect_sketch(1, 0.0, 0.0, 1.0, 1.0)["ops"].is_array());
}

/// Single ops, so that most of the valid ones are kept and pile up; then the
/// sketch is padded and the solid checked.
#[test]
fn random_sketch_edits_then_pad() {
    let mut found = Findings::default();
    let mut r = runner(11);
    let one = op();
    let mut bodies = 0;
    for _ in 0..150 {
        let mut s = Session::default();
        run(&mut s, "doc.new_part", json!({}));
        let sketch = run(&mut s, "sketch.create", json!({"support": 2}))
            .node
            .unwrap()
            .0;
        run(
            &mut s,
            "sketch.edit",
            rect_sketch(sketch, 0.0, 0.0, 40.0, 30.0),
        );
        for _ in 0..40 {
            let o = draw(&mut r, &one);
            found.try_command(&mut s, "sketch.edit", &json!({"node": sketch, "ops": [o]}));
        }
        found.try_command(&mut s, "sketch.measure", &json!({"node": sketch}));
        let pad = json!({"kind": "part.pad", "params": {"profile": sketch, "length": 5}});
        if let Some(report) = found.try_command(&mut s, "feature.insert", &pad)
            && report.errors.is_empty()
        {
            bodies += 1;
        }
    }
    println!("{bodies} random sketches padded");
    found.finish("random sketch edits then pad");
}

/// Accepted features stay, so later ones act on dressed and patterned solids.
#[test]
fn random_feature_chains() {
    let mut found = Findings::default();
    let mut r = runner(12);
    for chain in 0..40 {
        let (mut s, _, pad) = padded();
        let circle = run(&mut s, "sketch.create", json!({"support": 2}))
            .node
            .unwrap()
            .0;
        let x = 5.0 + f64::from(chain % 6) * 5.0;
        run(
            &mut s,
            "sketch.edit",
            json!({"node": circle, "ops": [
                {"op":"add_point","at":[x,10]}, {"op":"add_circle","center":0,"radius":3},
            ]}),
        );
        for _ in 0..40 {
            let pick = draw(&mut r, &(0usize..12));
            let e = draw(&mut r, &(4u64..8));
            let f = draw(&mut r, &(4u64..8));
            let v = draw(
                &mut r,
                &prop_oneof![0.01..3.0f64, Just(5.0), Just(10.0), Just(1e-6), Just(3.0)],
            );
            let n = draw(&mut r, &(2i64..4));
            let edge = json!([{"node": pad, "edge": {"faces": [
                {"role":"side","element":e},{"role":"side","element":f}]}}]);
            let rim = json!([{"node": pad, "edge": {"faces": [
                {"role":"end_cap","element":0},{"role":"side","element":e}]}}]);
            let face = json!([{"node": pad, "face": {"role":"side","element":e}}]);
            let top = json!([{"node": pad, "face": {"role":"end_cap","element":0}}]);
            let (kind, params) = match pick {
                0 => ("part.fillet", json!({"edges": edge, "radius": v})),
                1 => ("part.fillet", json!({"edges": rim, "radius": v})),
                2 => ("part.chamfer", json!({"edges": edge, "distance": v})),
                3 => ("part.chamfer", json!({"edges": rim, "distance": v})),
                4 => (
                    "part.draft",
                    json!({"faces": face, "neutral": 2, "angle": v / 20.0}),
                ),
                5 => ("part.shell", json!({"faces": top, "thickness": v})),
                6 => ("part.thickness", json!({"faces": face, "thickness": v})),
                7 => (
                    "part.pocket",
                    json!({"profile": circle, "length": v * 3.0, "reverse": true}),
                ),
                8 => ("part.pad", json!({"profile": circle, "length": v * 5.0})),
                9 => (
                    "part.rect_pattern",
                    json!({"direction_1":[1,0,0],"instances_1": n, "spacing_1": v * 2.0}),
                ),
                10 => (
                    "part.circ_pattern",
                    json!({"axis": [0,0,1], "instances": n}),
                ),
                _ => ("part.mirror", json!({"plane": 2})),
            };
            found.try_command(
                &mut s,
                "feature.insert",
                &json!({"kind": kind, "params": params}),
            );
        }
    }
    found.finish("random feature chains");
}
