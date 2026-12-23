//! The operation tools: each leaves the expected geometry in one step.

use egui::{Key, Modifiers};
use mf_math::DVec2;
use mf_sketch::{ConstraintKind as K, EntityId, Geometry, Sketch};
use serde_json::{Value, json};
use std::f64::consts::{FRAC_PI_2, PI};

use super::{Harness, arcs, at, current, has, line_ids, lines, node, sketching, tool, undo};

fn make(h: &mut Harness, ops: Value) {
    h.run("sketch.edit", json!({"node": node(h), "ops": ops}));
}

fn revision(h: &Harness) -> u64 {
    h.app.state.session.active().unwrap().document().revision()
}

fn op(h: &mut Harness, id: &str) {
    h.run(&format!("sketch.op.{id}"), json!({}));
}

fn click(h: &mut Harness, x: f64, y: f64) {
    h.run("sketch.click", json!({"h": x, "v": y}));
}

fn set(h: &mut Harness, id: &str, value: mf_cmd::SettingValue) {
    h.app.state.config.settings.set(id, value).unwrap();
}

/// An L of two lines sharing the corner at the origin.
fn corner(h: &mut Harness) {
    make(
        h,
        json!([
            {"op": "add_point", "at": [0.0, 0.0]},
            {"op": "add_point", "at": [30.0, 0.0]},
            {"op": "add_point", "at": [0.0, 20.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_line", "start": 0, "end": 2},
        ]),
    );
}

/// The ends of every line, each line and the whole list sorted.
fn segments(s: &Sketch) -> Vec<[(i64, i64); 2]> {
    let key = |id: EntityId| {
        let p = s.point(id).unwrap();
        ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64)
    };
    let mut out: Vec<[(i64, i64); 2]> = line_ids(s)
        .into_iter()
        .map(|id| {
            let Geometry::Line { start, end } = s.entity(id).unwrap().geometry else {
                unreachable!()
            };
            let mut ends = [key(start), key(end)];
            ends.sort_unstable();
            ends
        })
        .collect();
    out.sort_unstable();
    out
}

fn seg(a: (f64, f64), b: (f64, f64)) -> [(i64, i64); 2] {
    let k = |p: (f64, f64)| ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64);
    let mut ends = [k(a), k(b)];
    ends.sort_unstable();
    ends
}

fn sorted(mut v: Vec<[(i64, i64); 2]>) -> Vec<[(i64, i64); 2]> {
    v.sort_unstable();
    v
}

/// The one arc: centre, radius and swept angle.
fn arc(s: &Sketch) -> (DVec2, f64, f64) {
    let (center, start, end, ccw) = s
        .entities()
        .find_map(|(_, e)| match e.geometry {
            Geometry::Arc {
                center,
                start,
                end,
                ccw,
            } => Some((center, start, end, ccw)),
            _ => None,
        })
        .expect("an arc");
    let c = s.point(center).unwrap();
    let (a, b) = (s.point(start).unwrap() - c, s.point(end).unwrap() - c);
    let mut sweep = a.angle_to(b).rem_euclid(2.0 * PI);
    if !ccw {
        sweep = 2.0 * PI - sweep;
    }
    (c, a.length(), sweep)
}

#[test]
fn a_typed_corner_radius_gives_a_tangent_quarter_arc() {
    let mut h = sketching();
    corner(&mut h);
    op(&mut h, "corner");
    at(&mut h, 0.0, 0.0);
    let before = revision(&h);
    h.run("sketch.hover", json!({"h": 6.0, "v": 6.0}));
    h.retype("Radius", "5");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(revision(&h), before + 1);
    let s = current(&h);
    let (c, r, sweep) = arc(&s);
    assert!(c.distance(DVec2::new(5.0, 5.0)) < 1e-9, "{c}");
    assert!((r - 5.0).abs() < 1e-9);
    assert!((r * sweep - 2.5 * PI).abs() < 1e-9, "{}", r * sweep);
    assert_eq!(
        segments(&s),
        sorted(vec![
            seg((5.0, 0.0), (30.0, 0.0)),
            seg((0.0, 5.0), (0.0, 20.0))
        ])
    );
    let tangents = s
        .constraints()
        .filter(|c| matches!(c.1.kind, K::Tangent { .. }))
        .count();
    assert_eq!(tangents, 2);
}

#[test]
fn a_corner_may_trim_the_first_line_or_neither() {
    for (choice, expected) in [
        (
            "first",
            [seg((5.0, 0.0), (30.0, 0.0)), seg((0.0, 0.0), (0.0, 20.0))],
        ),
        (
            "none",
            [seg((0.0, 0.0), (30.0, 0.0)), seg((0.0, 0.0), (0.0, 20.0))],
        ),
    ] {
        let mut h = sketching();
        corner(&mut h);
        set(
            &mut h,
            "sketch.corner.trim",
            mf_cmd::SettingValue::Choice(choice.into()),
        );
        op(&mut h, "corner");
        click(&mut h, 15.0, 0.0);
        click(&mut h, 0.0, 10.0);
        h.run("sketch.hover", json!({"h": 6.0, "v": 6.0}));
        h.retype("Radius", "5");
        h.key(Key::Enter, Modifiers::NONE);
        let s = current(&h);
        assert_eq!(arcs(&s), 1, "{choice}");
        assert_eq!(segments(&s), sorted(expected.to_vec()), "{choice}");
    }
}

#[test]
fn a_chamfer_by_length_and_angle_or_two_lengths() {
    for (mode, second, expected) in [
        ("length_angle", None, (6.0, 6.0)),
        ("two_lengths", Some("9"), (6.0, 9.0)),
    ] {
        let mut h = sketching();
        corner(&mut h);
        set(
            &mut h,
            "sketch.chamfer.mode",
            mf_cmd::SettingValue::Choice(mode.into()),
        );
        op(&mut h, "chamfer");
        click(&mut h, 15.0, 0.0);
        click(&mut h, 0.0, 10.0);
        h.run("sketch.hover", json!({"h": 3.0, "v": 3.0}));
        h.retype("Length", "6");
        if let Some(text) = second {
            h.retype("Length 2", text);
        }
        h.key(Key::Enter, Modifiers::NONE);
        let s = current(&h);
        let (a, b) = expected;
        assert_eq!(
            segments(&s),
            sorted(vec![
                seg((a, 0.0), (30.0, 0.0)),
                seg((0.0, b), (0.0, 20.0)),
                seg((a, 0.0), (0.0, b)),
            ]),
            "{mode}"
        );
    }
}

/// Two lines crossing at (10, 10).
fn cross(h: &mut Harness) {
    make(
        h,
        json!([
            {"op": "add_point", "at": [0.0, 10.0]},
            {"op": "add_point", "at": [30.0, 10.0]},
            {"op": "add_point", "at": [10.0, 0.0]},
            {"op": "add_point", "at": [10.0, 25.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_line", "start": 2, "end": 3},
        ]),
    );
}

#[test]
fn quick_trim_removes_the_piece_clicked_or_keeps_it_broken() {
    let mut h = sketching();
    cross(&mut h);
    op(&mut h, "quick_trim");
    let before = revision(&h);
    at(&mut h, 22.0, 10.0);
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        segments(&current(&h)),
        sorted(vec![
            seg((0.0, 10.0), (10.0, 10.0)),
            seg((10.0, 0.0), (10.0, 25.0))
        ])
    );
    undo(&mut h);
    set(
        &mut h,
        "sketch.quick_trim.keep",
        mf_cmd::SettingValue::Bool(true),
    );
    op(&mut h, "quick_trim");
    at(&mut h, 22.0, 10.0);
    assert_eq!(
        segments(&current(&h)),
        sorted(vec![
            seg((0.0, 10.0), (10.0, 10.0)),
            seg((10.0, 10.0), (30.0, 10.0)),
            seg((10.0, 0.0), (10.0, 25.0)),
        ])
    );
}

#[test]
fn trim_break_and_extend() {
    let mut h = sketching();
    cross(&mut h);
    // Keeping the left of one and the top of the other.
    op(&mut h, "trim");
    click(&mut h, 4.0, 10.0);
    let before = revision(&h);
    click(&mut h, 10.0, 20.0);
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        segments(&current(&h)),
        sorted(vec![
            seg((0.0, 10.0), (10.0, 10.0)),
            seg((10.0, 10.0), (10.0, 25.0))
        ])
    );
    assert_eq!(super::points(&current(&h)), 3, "the corner is shared");
    undo(&mut h);
    op(&mut h, "break");
    click(&mut h, 22.0, 10.0);
    assert_eq!(lines(&current(&h)), 3);
    assert!(segments(&current(&h)).contains(&seg((22.0, 10.0), (30.0, 10.0))));
    undo(&mut h);
    make(
        &mut h,
        json!([
            {"op": "add_point", "at": [40.0, 0.0]},
            {"op": "add_point", "at": [40.0, 25.0]},
            {"op": "add_line", "start": 6, "end": 7},
        ]),
    );
    op(&mut h, "extend");
    click(&mut h, 28.0, 10.0);
    assert!(segments(&current(&h)).contains(&seg((0.0, 10.0), (40.0, 10.0))));
}

fn rectangle(h: &mut Harness) {
    tool(h, "rectangle");
    at(h, 0.0, 0.0);
    at(h, 40.0, 20.0);
}

#[test]
fn an_offset_of_a_rectangle_outwards_is_six_larger() {
    let mut h = sketching();
    rectangle(&mut h);
    let before_segments = segments(&current(&h));
    op(&mut h, "offset");
    click(&mut h, 20.0, 0.0);
    h.run("sketch.hover", json!({"h": 20.0, "v": -8.0}));
    h.retype("Distance", "3");
    let before = revision(&h);
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(revision(&h), before + 1, "{}", h.app.state.prompt);
    let mut expected = before_segments.clone();
    expected.extend([
        seg((-3.0, -3.0), (43.0, -3.0)),
        seg((43.0, -3.0), (43.0, 23.0)),
        seg((-3.0, 23.0), (43.0, 23.0)),
        seg((-3.0, -3.0), (-3.0, 23.0)),
    ]);
    assert_eq!(segments(&current(&h)), sorted(expected));

    // Both sides, two instances, by the pointer's distance.
    undo(&mut h);
    set(
        &mut h,
        "sketch.offset.both",
        mf_cmd::SettingValue::Bool(true),
    );
    op(&mut h, "offset");
    click(&mut h, 20.0, 0.0);
    h.run("sketch.hover", json!({"h": 20.0, "v": -2.0}));
    h.retype("Copies", "2");
    h.retype("Distance", "2");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(lines(&current(&h)), 20);
}

#[test]
fn mirror_copies_with_symmetry_and_symmetry_moves() {
    let mut h = sketching();
    make(
        &mut h,
        json!([
            {"op": "add_point", "at": [5.0, 0.0]},
            {"op": "add_point", "at": [15.0, 10.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_point", "at": [0.0, -5.0]},
            {"op": "add_point", "at": [0.0, 20.0]},
            {"op": "add_line", "start": 3, "end": 4},
            {"op": "set_construction", "entity": 5, "on": true},
        ]),
    );
    h.run("sketch.select", json!({"ids": [2]}));
    op(&mut h, "mirror");
    let before = revision(&h);
    click(&mut h, 0.0, 12.0);
    assert_eq!(revision(&h), before + 1);
    let s = current(&h);
    assert!(segments(&s).contains(&seg((-5.0, 0.0), (-15.0, 10.0))));
    assert_eq!(lines(&s), 3);
    let symmetric = s
        .constraints()
        .filter(|c| matches!(c.1.kind, K::Symmetric { .. }))
        .count();
    assert_eq!(symmetric, 2);
    undo(&mut h);
    h.run("sketch.select", json!({"ids": [2]}));
    op(&mut h, "symmetry");
    click(&mut h, 0.0, 12.0);
    let s = current(&h);
    assert_eq!(lines(&s), 2);
    assert!(segments(&s).contains(&seg((-5.0, 0.0), (-15.0, 10.0))));
}

#[test]
fn translate_rotate_and_scale_move_or_duplicate() {
    let mut h = sketching();
    make(
        &mut h,
        json!([
            {"op": "add_point", "at": [10.0, 0.0]},
            {"op": "add_point", "at": [20.0, 0.0]},
            {"op": "add_line", "start": 0, "end": 1},
        ]),
    );
    let start = |h: &mut Harness, id: &str| {
        h.run("sketch.select", json!({"ids": [2]}));
        op(h, id);
    };
    start(&mut h, "translate");
    click(&mut h, 10.0, 0.0);
    click(&mut h, 10.0, 7.0);
    assert_eq!(segments(&current(&h)), [seg((10.0, 7.0), (20.0, 7.0))]);
    undo(&mut h);

    start(&mut h, "rotate");
    click(&mut h, 0.0, 0.0);
    h.run("sketch.hover", json!({"h": 3.0, "v": 3.0}));
    h.retype("Angle", "90");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(segments(&current(&h)), [seg((0.0, 10.0), (0.0, 20.0))]);
    undo(&mut h);

    set(
        &mut h,
        "sketch.transform.duplicate",
        mf_cmd::SettingValue::Bool(true),
    );
    start(&mut h, "scale");
    click(&mut h, 0.0, 0.0);
    h.run("sketch.hover", json!({"h": 3.0, "v": 3.0}));
    h.retype("Factor", "2");
    h.retype("Copies", "2");
    let before = revision(&h);
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        segments(&current(&h)),
        sorted(vec![
            seg((10.0, 0.0), (20.0, 0.0)),
            seg((20.0, 0.0), (40.0, 0.0)),
            seg((40.0, 0.0), (80.0, 0.0)),
        ])
    );
}

#[test]
fn an_arc_is_complemented_and_closed() {
    let mut h = sketching();
    make(
        &mut h,
        json!([
            {"op": "add_point", "at": [0.0, 0.0]},
            {"op": "add_point", "at": [10.0, 0.0]},
            {"op": "add_point", "at": [0.0, 10.0]},
            {"op": "add_arc", "center": 0, "start": 1, "end": 2},
        ]),
    );
    h.run("sketch.select", json!({"ids": [3]}));
    h.run("sketch.complement_arc", json!({}));
    let (_, _, sweep) = arc(&current(&h));
    assert!((sweep - 3.0 * FRAC_PI_2).abs() < 1e-9);
    h.run("sketch.select", json!({"ids": [3]}));
    h.run("sketch.close_arc", json!({}));
    let s = current(&h);
    assert_eq!((super::circles(&s), arcs(&s), super::points(&s)), (1, 0, 1));
}

#[test]
fn a_construction_line_is_symmetry_axis_for_two_points() {
    let mut h = sketching();
    make(
        &mut h,
        json!([
            {"op": "add_point", "at": [-7.0, 3.0]},
            {"op": "add_point", "at": [9.0, 4.0]},
            {"op": "add_point", "at": [0.0, -5.0]},
            {"op": "add_point", "at": [0.0, 20.0]},
            {"op": "add_line", "start": 2, "end": 3},
        ]),
    );
    h.run("sketch.select", json!({"ids": [0, 1, 4]}));
    h.run("sketch.constrain", json!({"kinds": ["symmetry"]}));
    assert!(has(&current(&h), |k| matches!(k, K::Symmetric { .. })));
}
