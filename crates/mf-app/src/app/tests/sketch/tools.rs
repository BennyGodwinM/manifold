//! One test per drawing tool, and the typed coordinates.

use std::f64::consts::FRAC_PI_6;

use egui::{Key, Modifiers};
use mf_math::DVec2;
use mf_sketch::{ConstraintKind as K, Geometry};
use serde_json::json;

use super::*;

fn with_tool(id: &str) -> Harness {
    let mut h = sketching();
    tool(&mut h, id);
    h
}

fn clicks(h: &mut Harness, points: &[[f64; 2]]) {
    for &[x, y] in points {
        at(h, x, y);
    }
}

fn radius(s: &Sketch) -> (DVec2, f64) {
    let (_, e) = s
        .entities()
        .find(|(_, e)| matches!(e.geometry, Geometry::Circle { .. }))
        .unwrap();
    match e.geometry {
        Geometry::Circle { center, radius } => (s.point(center).unwrap(), radius),
        _ => unreachable!(),
    }
}

/// The only arc: centre, start, end, and whether it runs counter-clockwise.
fn arc(s: &Sketch) -> (DVec2, DVec2, DVec2, bool) {
    let found = s.entities().find_map(|(_, e)| match e.geometry {
        Geometry::Arc {
            center,
            start,
            end,
            ccw,
        } => Some((center, start, end, ccw)),
        _ => None,
    });
    let (c, a, b, ccw) = found.unwrap();
    let p = |id| s.point(id).unwrap();
    (p(c), p(a), p(b), ccw)
}

fn near(a: DVec2, x: f64, y: f64) -> bool {
    a.distance(DVec2::new(x, y)) < 1e-6
}

fn tool_is_down(h: &Harness) -> bool {
    h.app.state.sketch.as_ref().unwrap().tool.is_none()
}

#[test]
fn point() {
    let mut h = with_tool("point");
    clicks(&mut h, &[[12.0, 8.0]]);
    let s = current(&h);
    assert_eq!((points(&s), s.constraints().count()), (1, 0));
    point_at(&s, 12.0, 8.0);
    assert!(tool_is_down(&h));
}

#[test]
fn line() {
    let mut h = with_tool("line");
    clicks(&mut h, &[[-20.0, -10.0], [20.0, -10.0]]);
    let s = current(&h);
    assert_eq!((lines(&s), points(&s)), (1, 2));
    assert_eq!(kinds(&s), ["Horizontal"]);
}

#[test]
fn profile_closes_on_its_first_point() {
    let mut h = with_tool("profile");
    clicks(
        &mut h,
        &[[-10.0, -10.0], [20.0, -10.0], [20.0, 16.0], [-10.0, -10.0]],
    );
    let s = current(&h);
    assert_eq!((lines(&s), points(&s)), (3, 3));
    assert_eq!(kinds(&s), ["Horizontal", "Vertical"]);
    assert!(tool_is_down(&h));
    // Each segment was its own step.
    undo(&mut h);
    assert_eq!(lines(&current(&h)), 2);
}

#[test]
fn profile_continues_with_a_tangent_arc_and_ends_on_a_double_click() {
    let mut h = with_tool("profile");
    clicks(&mut h, &[[-20.0, -10.0], [10.0, -10.0]]);
    h.click_on("Tangent Arc");
    at(&mut h, 10.0, 10.0);
    let s = current(&h);
    assert_eq!((lines(&s), arcs(&s), points(&s)), (1, 1, 4));
    assert_eq!(kinds(&s), ["Horizontal", "Tangent"]);
    let (centre, start, end, ccw) = arc(&s);
    assert!(
        near(centre, 10.0, 0.0) && near(start, 10.0, -10.0) && near(end, 10.0, 10.0),
        "{centre} {start} {end}"
    );
    assert!(ccw);
    h.click_on("Tangent Arc");
    let p = screen(&h, -20.0, 10.0);
    h.double_click(p);
    let s = current(&h);
    assert_eq!((lines(&s), arcs(&s)), (2, 1));
    assert!(tool_is_down(&h));
}

#[test]
fn rectangle() {
    let mut h = with_tool("rectangle");
    clicks(&mut h, &[[30.0, 20.0], [-20.0, -16.0]]);
    let s = current(&h);
    assert_eq!((lines(&s), points(&s)), (4, 4));
    assert_eq!(
        kinds(&s),
        ["Horizontal", "Horizontal", "Vertical", "Vertical"]
    );
}

#[test]
fn centred_rectangle() {
    let mut h = with_tool("centred_rectangle");
    clicks(&mut h, &[[0.0, 0.0], [20.0, 10.0]]);
    let s = current(&h);
    assert_eq!((lines(&s), points(&s)), (5, 5));
    assert_eq!(
        kinds(&s),
        [
            // The centre, clicked on the origin, stays there.
            "Fix",
            "Horizontal",
            "Horizontal",
            "Midpoint",
            "Vertical",
            "Vertical"
        ]
    );
    let diagonal = s.entities().filter(|(_, e)| e.construction).count();
    assert_eq!(diagonal, 1);
    for (x, y) in [(20.0, 10.0), (-20.0, -10.0), (20.0, -10.0), (0.0, 0.0)] {
        point_at(&s, x, y);
    }
}

#[test]
fn circle() {
    let mut h = with_tool("circle");
    clicks(&mut h, &[[4.0, 6.0], [16.0, 6.0]]);
    let s = current(&h);
    assert_eq!(
        (circles(&s), points(&s), s.constraints().count()),
        (1, 1, 0)
    );
    let (c, r) = radius(&s);
    assert!(near(c, 4.0, 6.0) && (r - 12.0).abs() < 1e-6);
}

#[test]
fn three_point_circle() {
    let mut h = with_tool("circle3");
    clicks(&mut h, &[[16.0, 0.0], [0.0, 16.0], [-16.0, 0.0]]);
    let (c, r) = radius(&current(&h));
    assert!(near(c, 0.0, 0.0) && (r - 16.0).abs() < 1e-6, "{c} {r}");
}

#[test]
fn arc_runs_the_way_the_pointer_went() {
    for (end, ccw) in [(20.0, true), (-20.0, false)] {
        let mut h = with_tool("arc");
        clicks(&mut h, &[[0.0, 0.0], [20.0, 0.0], [0.0, end]]);
        let s = current(&h);
        assert_eq!((arcs(&s), points(&s)), (1, 3));
        let (c, a, b, way) = arc(&s);
        assert!(near(c, 0.0, 0.0) && near(a, 20.0, 0.0) && near(b, 0.0, end));
        assert_eq!(way, ccw);
    }
}

#[test]
fn three_point_arc() {
    let mut h = with_tool("arc3");
    clicks(&mut h, &[[16.0, 0.0], [0.0, 16.0], [-16.0, 0.0]]);
    let s = current(&h);
    assert_eq!((arcs(&s), points(&s)), (1, 3));
    let (c, a, b, ccw) = arc(&s);
    assert!(near(c, 0.0, 0.0) && near(a, 16.0, 0.0) && near(b, -16.0, 0.0));
    assert!(ccw);
}

#[test]
fn ellipse() {
    let mut h = with_tool("ellipse");
    clicks(&mut h, &[[0.0, 0.0], [30.0, 0.0], [10.0, 14.0]]);
    let s = current(&h);
    let found = s.entities().find_map(|(_, e)| match e.geometry {
        Geometry::Ellipse {
            radius_x,
            radius_y,
            angle,
            ..
        } => Some((radius_x, radius_y, angle)),
        _ => None,
    });
    let (rx, ry, angle) = found.unwrap();
    assert!((rx - 30.0).abs() < 1e-6 && (ry - 14.0).abs() < 1e-6 && angle.abs() < 1e-9);
}

#[test]
fn spline_ends_on_enter_or_a_double_click() {
    let is_spline = |g: &Geometry| matches!(g, Geometry::Spline { .. });
    let mut h = with_tool("spline");
    clicks(&mut h, &[[-30.0, 2.0], [-10.0, 14.0], [10.0, -14.0]]);
    assert_eq!(count(&current(&h), is_spline), 0);
    h.key(Key::Enter, Modifiers::NONE);
    let s = current(&h);
    assert_eq!((count(&s, is_spline), points(&s)), (1, 3));
    tool(&mut h, "spline");
    clicks(&mut h, &[[-30.0, 20.0], [-10.0, 34.0]]);
    let p = screen(&h, 10.0, 20.0);
    h.double_click(p);
    assert_eq!(count(&current(&h), is_spline), 2);
}

#[test]
fn a_double_clicked_tool_button_repeats_until_escape() {
    let mut h = sketching();
    let button = h.find("Point").unwrap();
    h.double_click(button);
    clicks(&mut h, &[[10.0, 10.0], [20.0, 14.0]]);
    assert_eq!(points(&current(&h)), 2);
    assert!(!tool_is_down(&h));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(tool_is_down(&h));
}

#[test]
fn construction_applies_to_new_geometry_and_to_the_selection() {
    let mut h = sketching();
    h.click_on("Construction");
    tool(&mut h, "line");
    clicks(&mut h, &[[-20.0, -10.0], [20.0, 6.0]]);
    let line = line_ids(&current(&h))[0];
    assert!(current(&h).entity(line).unwrap().construction);
    h.run("sketch.select", json!({"ids": [line.0]}));
    h.click_on("Construction");
    assert!(!current(&h).entity(line).unwrap().construction);
    assert!(!h.app.state.sketch.as_ref().unwrap().construction);
}

#[test]
fn a_typed_length_and_angle_place_and_dimension_the_line() {
    for dimensions in [true, false] {
        let mut h = sketching();
        h.app
            .state
            .config
            .settings
            .set(
                "sketch.dimensions_typed",
                mf_cmd::SettingValue::Bool(dimensions),
            )
            .unwrap();
        tool(&mut h, "line");
        at(&mut h, 0.0, 0.0);
        h.retype("Length", "50");
        h.retype("Angle", "30");
        h.key(Key::Enter, Modifiers::NONE);
        let s = current(&h);
        let line = line_ids(&s)[0];
        let ends = s.entity(line).unwrap().geometry.end_points().unwrap();
        let end = s.point(ends[1]).unwrap();
        let expected = DVec2::from_angle(FRAC_PI_6) * 50.0;
        assert!(end.distance(expected) < 1e-9, "{end} {expected}");
        if dimensions {
            assert!(has(&s, |c| matches!(c, K::Length { line: l, value }
                if *l == line && (*value - 50.0).abs() < 1e-9)));
            assert!(has(&s, |c| matches!(c, K::Angle { b, value, .. }
                if *b == line && (*value - FRAC_PI_6).abs() < 1e-9)));
        } else {
            // Only the start, which stays on the origin.
            assert_eq!(kinds(&s), ["Fix"]);
        }
    }
}

#[test]
fn coordinates_can_be_typed_without_a_click() {
    let mut h = with_tool("line");
    h.text("10");
    h.key(Key::Tab, Modifiers::NONE);
    h.text("6");
    h.key(Key::Enter, Modifiers::NONE);
    h.text("40");
    h.key(Key::Tab, Modifiers::NONE);
    h.text("26");
    h.key(Key::Enter, Modifiers::NONE);
    let s = current(&h);
    let (a, b) = (point_at(&s, 10.0, 6.0), point_at(&s, 40.0, 26.0));
    assert!(has(
        &s,
        |c| matches!(c, K::HorizontalDistance { a: p, b: q, value }
        if *p == a && *q == b && (*value - 30.0).abs() < 1e-9)
    ));
    assert!(has(&s, |c| matches!(c, K::VerticalDistance { value, .. }
        if (*value - 20.0).abs() < 1e-9)));
}

#[test]
fn a_typed_rectangle_and_circle_carry_their_dimensions() {
    let mut h = with_tool("rectangle");
    at(&mut h, -10.0, -10.0);
    let p = screen(&h, 10.0, 10.0);
    h.frame(vec![egui::Event::PointerMoved(p)]);
    h.retype("Width", "34");
    h.retype("Height", "17");
    h.key(Key::Enter, Modifiers::NONE);
    let s = current(&h);
    point_at(&s, 24.0, 7.0);
    assert!(has(&s, |c| matches!(c, K::HorizontalDistance { value, .. }
        if (*value - 34.0).abs() < 1e-9)));
    assert!(has(&s, |c| matches!(c, K::VerticalDistance { value, .. }
        if (*value - 17.0).abs() < 1e-9)));
    tool(&mut h, "circle");
    at(&mut h, -30.0, 20.0);
    h.retype("Radius", "7.5");
    h.key(Key::Enter, Modifiers::NONE);
    let s = current(&h);
    assert!((radius(&s).1 - 7.5).abs() < 1e-9);
    assert!(has(
        &s,
        |c| matches!(c, K::Radius { value, .. } if (*value - 7.5).abs() < 1e-9)
    ));
}
