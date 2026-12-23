//! Constraining and dimensioning through the interface.

use egui::{Key, Modifiers};
use mf_math::DVec2;
use mf_sketch::{ConstraintKind as K, EntityId, Geometry, Sketch};
use serde_json::{Value, json};

use super::{
    Harness, Pos2, at, click_with, current, has, line_ids, lines, node, point_at, points, screen,
    sketching, tool, undo,
};
use crate::sketcher::testing::{dimension_text, model_state, tied_geometry};

/// Adds geometry and returns the sketch.
fn make(h: &mut Harness, ops: Value) -> Sketch {
    h.run("sketch.edit", json!({"node": node(h), "ops": ops}));
    current(h)
}

fn line(a: [f64; 2], b: [f64; 2], first: u64) -> [Value; 3] {
    [
        json!({"op": "add_point", "at": a}),
        json!({"op": "add_point", "at": b}),
        json!({"op": "add_line", "start": first, "end": first + 1}),
    ]
}

fn revision(h: &Harness) -> u64 {
    h.app.state.session.active().unwrap().document().revision()
}

fn dof(h: &Harness) -> usize {
    h.app.state.sketch.as_ref().unwrap().model.dof
}

/// The only dimension that `pred` accepts.
fn dimension(s: &Sketch, pred: impl Fn(&K) -> bool) -> (u64, f64, bool) {
    let found: Vec<_> = s.constraints().filter(|(_, c)| pred(&c.kind)).collect();
    assert_eq!(found.len(), 1, "{:?}", s.constraints().collect::<Vec<_>>());
    let (id, c) = found[0];
    (id.0, c.kind.value().unwrap(), c.driving)
}

/// Where the value of a dimension is drawn.
fn label(h: &Harness, id: u64) -> Pos2 {
    let k = h.app.state.sketch.as_ref().unwrap();
    let hit = k.extra.hits.iter().find(|x| x.id.0 == id && x.dimension);
    hit.expect("the dimension is drawn").rect.center()
}

fn edit(h: &mut Harness, id: u64, text: &str) {
    let p = label(h, id);
    h.double_click(p);
    h.retype("Dimension value or formula", text);
    h.key(Key::Enter, Modifiers::NONE);
}

fn editor_error(h: &Harness) -> Option<String> {
    let k = h.app.state.sketch.as_ref().unwrap();
    k.extra.editor.as_ref().and_then(|e| e.error.clone())
}

/// Selects with the pointer: the first alone, the others added.
fn pick(h: &mut Harness, places: &[(f64, f64)]) {
    for (i, &(x, y)) in places.iter().enumerate() {
        let p = screen(h, x, y);
        if i == 0 {
            h.time += 1.0;
            h.click(p);
        } else {
            click_with(h, p, Modifiers::COMMAND);
        }
    }
}

fn mid(s: &Sketch, line: EntityId, share: f64) -> (f64, f64) {
    let Geometry::Line { start, end } = s.entity(line).unwrap().geometry else {
        panic!("not a line");
    };
    let p = s.point(start).unwrap().lerp(s.point(end).unwrap(), share);
    (p.x, p.y)
}

/// One action: exactly one more revision.
#[track_caller]
fn once(h: &mut Harness, action: impl FnOnce(&mut Harness)) {
    let before = revision(h);
    action(h);
    let from = std::panic::Location::caller();
    let notes: Vec<&str> = h
        .app
        .state
        .notices
        .iter()
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(revision(h), before + 1, "{from} {notes:?}");
}

/// The finished rectangle of the first criterion, made by interface actions.
pub(super) fn rectangle(h: &mut Harness) {
    h.click_on("Profile");
    for (x, y) in [
        (5.0, 4.0),
        (52.0, 12.0),
        (41.0, 40.0),
        (9.0, 31.0),
        (5.0, 4.0),
    ] {
        at(h, x, y);
    }
    let s = current(h);
    assert_eq!((lines(&s), points(&s)), (4, 4), "{:?}", s);
    assert_eq!(s.constraints().count(), 0, "{s:?}");
    let l = line_ids(&s);
    for (ids, name) in [([l[0], l[2]], "Horizontal"), ([l[1], l[3]], "Vertical")] {
        let s = current(h);
        pick(h, &[mid(&s, ids[0], 0.5), mid(&s, ids[1], 0.5)]);
        h.click_on("Constraints Defined in Dialog Box");
        h.click_on(name);
        once(h, |h| h.click_on("OK"));
    }
    // The two lengths, placed below and to the left, then given their values.
    for (line, towards, value) in [
        (l[0], DVec2::new(0.0, -10.0), "60"),
        (l[3], DVec2::new(-10.0, 0.0), "40"),
    ] {
        let s = current(h);
        let (x, y) = mid(&s, line, 0.5);
        // Nothing selected: the tool starts with its own picks.
        at(h, x + 25.0, y - 25.0);
        h.click_on("Constraint");
        at(h, x, y);
        once(h, |h| at(h, x + towards.x, y + towards.y));
        let s = current(h);
        let (id, ..) = dimension(&s, |k| matches!(k, K::Length { line: l, .. } if *l == line));
        once(h, |h| edit(h, id, value));
    }
    // A corner on the origin.
    let s = current(h);
    let Geometry::Line { start, .. } = s.entity(l[0]).unwrap().geometry else {
        panic!("not a line");
    };
    let corner = s.point(start).unwrap();
    pick(h, &[(corner.x, corner.y), (0.0, 0.0)]);
    h.click_on("Constraints Defined in Dialog Box");
    h.click_on("Coincidence");
    once(h, |h| h.click_on("OK"));
}

#[test]
fn a_rough_quadrilateral_becomes_an_exact_rectangle_and_a_solid() {
    let mut h = sketching();
    rectangle(&mut h);
    let s = current(&h);
    assert_eq!(dof(&h), 0, "{:?}", s);
    assert!(h.find("Sketch.1 \u{b7} 0 DOF").is_some());
    let k = h.app.state.sketch.as_ref().unwrap();
    for (id, _) in s.entities() {
        assert_eq!(k.model.state(id), model_state::FIXED, "{id:?}");
    }
    for (x, y) in [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)] {
        let target = DVec2::new(x, y);
        let exact = s
            .entities()
            .filter_map(|(id, _)| s.point(id).ok())
            .any(|p| p.distance(target) < 1e-9);
        assert!(exact, "no corner at {target}: {s:?}");
    }
    let sketch = node(&h);
    h.run("sketch.exit", json!({}));
    h.wait();
    h.run(
        "feature.insert",
        json!({"kind": "part.pad", "params": {"profile": sketch, "length": 10}}),
    );
    let args = serde_json::from_value(json!({"node": h.id_of("Pad.1")})).unwrap();
    let session = &mut h.app.state.session;
    let report = session.execute("measure.mass_properties", &args).unwrap();
    let volume = report.data["volume"].as_f64().unwrap();
    assert!((volume - 24_000.0).abs() < 1e-6, "{volume}");
}

#[test]
fn a_dimension_takes_a_number_a_formula_and_refuses_nonsense() {
    let mut h = sketching();
    rectangle(&mut h);
    let s = current(&h);
    let base = line_ids(&s)[0];
    let width = |s: &Sketch| dimension(s, |k| matches!(k, K::Length { line, .. } if *line == base));
    let id = width(&s).0;

    once(&mut h, |h| edit(h, id, "75"));
    assert_eq!(width(&current(&h)).1, 75.0);

    h.run(
        "param.create",
        json!({"name": "Width", "type": "length", "value": 50}),
    );
    once(&mut h, |h| edit(h, id, "=Width/2"));
    assert!((width(&current(&h)).1 - 25.0).abs() < 1e-9);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert_eq!(k.model.notes.formulas.len(), 1);
    h.run("param.set", json!({"name": "Width", "value": 90}));
    assert!((width(&current(&h)).1 - 45.0).abs() < 1e-9);
    // The formula is shown while editing.
    let p = label(&h, id);
    h.double_click(p);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert_eq!(k.extra.editor.as_ref().unwrap().text, "=Width/2");
    h.key(Key::Escape, Modifiers::NONE);

    for bad in ["banana(", "=Nowhere*2", "12 parsecs", "=", "-5"] {
        let before = (revision(&h), current(&h));
        edit(&mut h, id, bad);
        assert_eq!((revision(&h), current(&h)), before, "{bad}");
        assert!(editor_error(&h).is_some(), "{bad}");
        h.key(Key::Escape, Modifiers::NONE);
        h.run("sketch.select", json!({"ids": []}));
    }

    // A number replaces the formula.
    once(&mut h, |h| edit(h, id, "60"));
    assert_eq!(width(&current(&h)).1, 60.0);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert!(k.model.notes.formulas.is_empty());
    h.run("param.set", json!({"name": "Width", "value": 10}));
    assert_eq!(width(&current(&h)).1, 60.0);
}

/// The diagonal of the finished rectangle, dimensioned once more.
fn third_length(h: &mut Harness) {
    let s = current(h);
    let top = line_ids(&s)[2];
    let (x, y) = mid(&s, top, 0.5);
    // Nothing selected: the tool starts with its own picks.
    at(h, x + 8.0, y - 17.0);
    tool(h, "constraint");
    at(h, x, y);
    at(h, x, y + 12.0);
}

#[test]
fn a_dimension_too_many_is_offered_as_a_reference() {
    let mut h = sketching();
    rectangle(&mut h);
    let count = current(&h).constraints().count();
    let before = revision(&h);
    third_length(&mut h);
    assert_eq!(revision(&h), before, "asked first");
    assert!(h.find("Add as Reference").is_some());
    once(&mut h, |h| h.click_on("Add as Reference"));
    let s = current(&h);
    let top = line_ids(&s)[2];
    let (id, value, driving) =
        dimension(&s, |k| matches!(k, K::Length { line, .. } if *line == top));
    assert_eq!((value, driving), (60.0, false));
    assert_eq!(s.constraints().count(), count + 1);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert!(k.model.responsible.is_empty());
    let shown = dimension_text(&h.app.state, id);
    assert_eq!(shown.as_deref(), Some("(60)"));

    undo(&mut h);
    third_length(&mut h);
    once(&mut h, |h| h.click_on("Add Anyway"));
    let s = current(&h);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert!(!k.model.responsible.is_empty());
    assert_eq!(k.model.state(top), model_state::OVER, "{s:?}");
    assert!(
        h.nodes.iter().any(|n| n.0.contains("conflicting")),
        "the status says so"
    );
    h.click_on("Constraint");
    h.run("sketch.analysis", json!({}));
    let row = h
        .nodes
        .iter()
        .find(|n| n.0.starts_with("Over-constraining: length"))
        .map(|n| n.1)
        .expect("listed in Sketch Analysis");
    h.click(row);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert_eq!(k.extra.chosen.len(), 1);
}

#[test]
fn the_setting_decides_whether_to_ask() {
    for (setting, driving) in [("always", false), ("never", true)] {
        let mut h = sketching();
        make(&mut h, json!(line([0.0, 0.0], [30.0, 0.0], 0)));
        h.app
            .state
            .config
            .settings
            .set(
                "sketch.offer_reference",
                mf_cmd::SettingValue::Choice(setting.into()),
            )
            .unwrap();
        for y in [8.0, 16.0] {
            tool(&mut h, "constraint");
            at(&mut h, 15.0, 0.0);
            at(&mut h, 15.0, y);
        }
        assert!(h.find("Add as Reference").is_none());
        let s = current(&h);
        let flags: Vec<bool> = s.constraints().map(|c| c.1.driving).collect();
        assert_eq!(flags, [true, driving], "{setting}");
    }
}

/// Runs the Constraint tool on clicks at sketch coordinates.
fn constrain(h: &mut Harness, clicks: &[(f64, f64)], options: &[&str]) -> Sketch {
    tool(h, "constraint");
    let (last, picks) = clicks.split_last().unwrap();
    for &(x, y) in picks {
        h.run("sketch.click", json!({"h": x, "v": y}));
    }
    for option in options {
        h.run(&format!("sketch.dim.{option}"), json!({}));
    }
    h.run("sketch.click", json!({"h": last.0, "v": last.1}));
    current(h)
}

#[test]
fn the_dimension_follows_the_selection() {
    let mut h = sketching();
    // Two parallel lines, one slanted from the first, a circle, an arc, an
    // ellipse and a point.
    let mut ops = Vec::new();
    ops.extend(line([0.0, 0.0], [30.0, 0.0], 0));
    ops.extend(line([0.0, 20.0], [30.0, 20.0], 3));
    ops.extend(line([0.0, 0.0], [20.0, 20.0 * 3f64.sqrt()], 6));
    ops.push(json!({"op": "add_point", "at": [60.0, 0.0]}));
    ops.push(json!({"op": "add_circle", "center": 9, "radius": 8.0}));
    ops.push(json!({"op": "add_point", "at": [60.0, 40.0]}));
    ops.push(json!({"op": "add_point", "at": [70.0, 40.0]}));
    ops.push(json!({"op": "add_point", "at": [60.0, 50.0]}));
    ops.push(json!({"op": "add_arc", "center": 11, "start": 12, "end": 13}));
    ops.push(json!({"op": "add_point", "at": [-40.0, 0.0]}));
    ops.push(json!({"op": "add_ellipse", "center": 15, "radius_x": 15.0, "radius_y": 7.0}));
    ops.push(json!({"op": "add_point", "at": [45.0, 25.0]}));
    make(&mut h, json!(ops));
    let done = |h: &mut Harness| undo(h);
    let only = |s: &Sketch, name: &str| {
        let all: Vec<String> = s.constraints().map(|c| format!("{:?}", c.1.kind)).collect();
        let found = all.iter().find(|k| k.starts_with(name));
        assert!(found.is_some(), "{name}: {all:?}");
        s.constraints()
            .find(|c| format!("{:?}", c.1.kind).starts_with(name))
            .and_then(|c| c.1.kind.value())
            .unwrap_or_default()
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} {b}");

    // A line: its length, or a measure along an axis.
    near(
        only(
            &constrain(&mut h, &[(22.0, 0.0), (15.0, -8.0)], &[]),
            "Length",
        ),
        30.0,
    );
    done(&mut h);
    let s = constrain(&mut h, &[(10.0, 17.320508), (-6.0, 20.0)], &["vertical"]);
    near(only(&s, "VerticalDistance"), 20.0 * 3f64.sqrt());
    done(&mut h);
    let s = constrain(&mut h, &[(10.0, 17.320508), (10.0, 45.0)], &["horizontal"]);
    near(only(&s, "HorizontalDistance"), 20.0);
    done(&mut h);
    // Two points, then a point and a line.
    let s = constrain(&mut h, &[(30.0, 0.0), (45.0, 25.0), (50.0, 10.0)], &[]);
    near(only(&s, "Distance"), (15.0f64 * 15.0 + 625.0).sqrt());
    done(&mut h);
    let s = constrain(&mut h, &[(45.0, 25.0), (15.0, 20.0), (50.0, 22.0)], &[]);
    near(only(&s, "PointLineDistance"), 5.0);
    done(&mut h);
    // Parallel lines: the distance between them.
    let s = constrain(&mut h, &[(25.0, 0.0), (25.0, 20.0), (34.0, 10.0)], &[]);
    near(only(&s, "PointLineDistance"), 20.0);
    only(&s, "Parallel");
    done(&mut h);
    // Lines at sixty degrees: the sector clicked gives the angle.
    for (place, degrees) in [
        ((9.0, 4.0), 60.0),
        ((-7.0, 6.0), 120.0),
        ((-8.0, -5.0), 60.0),
        ((8.0, -6.0), 120.0),
    ] {
        let s = constrain(&mut h, &[(25.0, 0.0), (10.0, 17.320508), place], &[]);
        near(only(&s, "Angle"), 60f64.to_radians());
        let (id, ..) = dimension(&s, |k| matches!(k, K::Angle { .. }));
        let shown = dimension_text(&h.app.state, id).unwrap();
        assert_eq!(shown, format!("{degrees}\u{b0}"), "{place:?}");
        done(&mut h);
    }
    // A circle: the diameter, or the radius.
    near(
        only(
            &constrain(&mut h, &[(68.0, 0.0), (75.0, 10.0)], &[]),
            "Diameter",
        ),
        16.0,
    );
    done(&mut h);
    let s = constrain(&mut h, &[(68.0, 0.0), (75.0, 10.0)], &["radius"]);
    near(only(&s, "Radius"), 8.0);
    done(&mut h);
    // An arc: the radius, or the diameter.
    let on_arc = (60.0 + 10.0 * 0.5f64.sqrt(), 40.0 + 10.0 * 0.5f64.sqrt());
    near(
        only(&constrain(&mut h, &[on_arc, (75.0, 52.0)], &[]), "Radius"),
        10.0,
    );
    done(&mut h);
    let s = constrain(&mut h, &[on_arc, (75.0, 52.0)], &["diameter"]);
    near(only(&s, "Diameter"), 20.0);
    done(&mut h);
    // An ellipse: the semi-axis nearest the place.
    near(
        only(
            &constrain(&mut h, &[(-25.0, 0.0), (-30.0, 2.0)], &[]),
            "SemiAxis",
        ),
        15.0,
    );
    done(&mut h);
    near(
        only(
            &constrain(&mut h, &[(-25.0, 0.0), (-41.0, 11.0)], &[]),
            "SemiAxis",
        ),
        7.0,
    );
    done(&mut h);
    // A reference dimension.
    let s = constrain(&mut h, &[(22.0, 0.0), (15.0, -8.0)], &["reference"]);
    assert!(!dimension(&s, |k| matches!(k, K::Length { .. })).2);
    done(&mut h);
    assert_eq!(current(&h).constraints().count(), 0);
}

#[test]
fn the_right_click_menu_offers_the_alternatives() {
    let mut h = sketching();
    make(
        &mut h,
        json!([
            {"op": "add_point", "at": [0.0, 0.0]},
            {"op": "add_circle", "center": 0, "radius": 10.0},
        ]),
    );
    h.click_on("Constraint");
    at(&mut h, 10.0, 0.0);
    let p = screen(&h, 20.0, 15.0);
    for pressed in [true, false] {
        h.frame(vec![
            egui::Event::PointerMoved(p),
            egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    h.settle();
    h.click_on("Radius");
    at(&mut h, 20.0, 15.0);
    assert!(has(&current(&h), |k| matches!(k, K::Radius { .. })));
}

#[test]
fn glyphs_and_dimensions_are_picked_moved_and_deleted() {
    let mut h = sketching();
    rectangle(&mut h);
    let s = current(&h);
    let base = line_ids(&s)[0];
    let (id, ..) = dimension(&s, |k| matches!(k, K::Length { line, .. } if *line == base));

    // Dragging the value stores where it is, in one step.
    let from = label(&h, id);
    once(&mut h, |h| {
        super::drag(h, from, from + egui::vec2(40.0, 25.0))
    });
    let moved = label(&h, id);
    assert!(
        moved.distance(from + egui::vec2(40.0, 25.0)) < 12.0,
        "{from:?} {moved:?}"
    );
    assert_eq!(current(&h), s, "the geometry stays");

    // A glyph selects, and the geometry it ties lights up.
    let glyph = {
        let k = h.app.state.sketch.as_ref().unwrap();
        let found = k.extra.hits.iter().find(|x| {
            !x.dimension
                && matches!(
                    k.model.sketch.constraint(x.id).map(|c| &c.kind),
                    Ok(K::Horizontal { line }) if *line == base
                )
        });
        let hit = found.expect("a glyph on the base");
        (hit.id, hit.rect.center())
    };
    h.time += 1.0;
    h.click(glyph.1);
    let k = h.app.state.sketch.as_ref().unwrap();
    assert!(k.extra.chosen.contains(&glyph.0) && k.selection.is_empty());
    assert!(tied_geometry(k).contains(&base));
    once(&mut h, |h| h.key(Key::Delete, Modifiers::NONE));
    assert!(current(&h).constraint(glyph.0).is_err());
    assert_eq!(lines(&current(&h)), 4);
    assert_eq!(dof(&h), 1);
}

#[test]
fn nudging_and_repeating_from_the_keyboard() {
    let mut h = sketching();
    make(&mut h, json!(line([0.0, 0.0], [30.0, 10.0], 0)));
    pick(&mut h, &[(30.0, 10.0)]);
    once(&mut h, |h| h.key(Key::ArrowUp, Modifiers::COMMAND));
    point_at(&current(&h), 30.0, 11.0);
    tool(&mut h, "line");
    at(&mut h, 40.0, 0.0);
    at(&mut h, 50.0, 5.0);
    assert!(h.app.state.sketch.as_ref().unwrap().tool.is_none());
    h.key(Key::R, Modifiers::COMMAND);
    assert!(h.app.state.sketch.as_ref().unwrap().tool.is_some());
}

#[test]
fn typed_first_points_and_ellipse_radii_get_dimensions() {
    let mut h = sketching();
    tool(&mut h, "profile");
    h.run("sketch.hover", json!({"h": 3.0, "v": 4.0}));
    h.retype("H", "12");
    h.retype("V", "7");
    h.key(Key::Enter, Modifiers::NONE);
    at(&mut h, 40.0, 20.0);
    h.key(Key::Enter, Modifiers::NONE);
    let s = current(&h);
    assert!(
        has(
            &s,
            |k| matches!(k, K::HorizontalDistance { value, .. } if (value - 12.0).abs() < 1e-9)
        ),
        "{s:?}"
    );
    assert!(has(
        &s,
        |k| matches!(k, K::VerticalDistance { value, .. } if (value - 7.0).abs() < 1e-9)
    ));

    tool(&mut h, "ellipse");
    at(&mut h, -30.0, -20.0);
    at(&mut h, -10.0, -20.0);
    h.run("sketch.hover", json!({"h": -30.0, "v": -14.0}));
    h.retype("Radius", "9");
    h.key(Key::Enter, Modifiers::NONE);
    let s = current(&h);
    assert!(
        has(
            &s,
            |k| matches!(k, K::SemiAxis { y: true, value, .. } if (value - 9.0).abs() < 1e-9)
        ),
        "{s:?}"
    );
}
