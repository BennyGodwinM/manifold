//! The usability findings from writing the guide, each as a test through the
//! interface.

use egui::{Event, Key, Modifiers, Pos2};
use glam::DVec3;
use serde_json::json;

use super::Harness;
use crate::pick::{SubElement, SubKind, View};

/// A 40 x 30 x 20 block in the named standard view.
fn boxed(view: &str) -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Box"}));
    h.run(
        "feature.insert",
        json!({"kind": "prim.block", "params": {"dx": 40, "dy": 30, "dz": 20}}),
    );
    h.run(&format!("view.{view}"), json!({}));
    h.run("view.fit_all", json!({}));
    h.wait();
    h
}

fn hover(h: &mut Harness, at: Pos2) -> Option<SubElement> {
    h.time += 1.0;
    h.frame(vec![Event::PointerMoved(at)]);
    h.settle();
    h.app.state.picks.hover.clone()
}

/// The corners of a picked element's box in space: enough to tell which edge or
/// vertex of the block it is.
fn ends(h: &mut Harness, element: &SubElement) -> Vec<DVec3> {
    use mf_topo::name::SubShapeName as N;
    let placed = crate::pick::Picks::placed(&mut h.app.state);
    let solid = h.app.state.picks.cache.get(&placed[0]).unwrap();
    let ids = match &element.name {
        N::Vertex(n) => vec![solid.names.vertex_by_name(n).unwrap()],
        N::Edge(n) => {
            let edge = solid
                .body
                .edge(solid.names.edge_by_name(n).unwrap())
                .unwrap();
            vec![edge.start, edge.end]
        }
        N::Face(_) => Vec::new(),
    };
    ids.iter()
        .map(|&v| {
            placed[0]
                .transform
                .transform_point3(solid.body.vertex(v).unwrap().point)
        })
        .collect()
}

fn is(found: &[DVec3], wanted: &[DVec3]) -> bool {
    found.len() == wanted.len()
        && wanted
            .iter()
            .all(|w| found.iter().any(|f| f.distance(*w) < 1e-6))
}

/// Finding 1: every edge and vertex of a box that can be seen wins over the
/// face behind or beside it.
#[test]
fn every_visible_edge_and_vertex_of_a_box_is_picked_in_the_standard_views() {
    for (name, edges, vertices) in [("iso", 9, 7), ("front", 4, 4), ("top", 4, 4)] {
        let mut h = boxed(name);
        let placed = crate::pick::Picks::placed(&mut h.app.state);
        let c = placed[0].corners;
        let lo = c.iter().copied().reduce(DVec3::min).unwrap();
        let hi = c.iter().copied().reduce(DVec3::max).unwrap();
        let camera = h.app.state.view.camera;
        let view = View::new(camera, h.app.viewport_rect.unwrap());
        let corner = |i: usize| {
            DVec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        };
        // A face of the box is seen when the eye is on its outer side; an edge
        // when one of its faces is, a vertex when one of its three is.
        let seen = |points: &[usize]| {
            (0..3).any(|axis| {
                let bit = 1 << axis;
                let side = points[0] & bit;
                points.iter().all(|p| p & bit == side)
                    && if side == 0 {
                        camera.eye[axis] < lo[axis]
                    } else {
                        camera.eye[axis] > hi[axis]
                    }
            })
        };
        let (mut edge_count, mut vertex_count) = (0, 0);
        for a in 0..8 {
            if seen(&[a]) {
                vertex_count += 1;
                let at = view.screen(corner(a)).unwrap();
                let found = hover(&mut h, at).expect("a vertex");
                let found = ends(&mut h, &found);
                assert!(is(&found, &[corner(a)]), "{name} vertex {a}: {found:?}");
            }
            for bit in [1, 2, 4] {
                let b = a | bit;
                if a & bit != 0 || !seen(&[a, b]) {
                    continue;
                }
                edge_count += 1;
                let (p, q) = (corner(a), corner(b));
                let mid = view.screen((p + q) / 2.0).unwrap();
                let across = (view.screen(q).unwrap() - view.screen(p).unwrap())
                    .rot90()
                    .normalized();
                for off in [-3.0, -1.0, 0.0, 1.0, 3.0] {
                    let found = hover(&mut h, mid + across * off).expect("an edge");
                    assert_eq!(found.kind(), SubKind::Edge, "{name} edge {a}-{b} at {off}");
                    let found = ends(&mut h, &found);
                    assert!(is(&found, &[p, q]), "{name} edge {a}-{b}: {found:?}");
                }
            }
        }
        assert_eq!((edge_count, vertex_count), (edges, vertices), "{name}");
        // Faces stay easy to pick away from their edges.
        let middle = view.screen((lo + hi) / 2.0).unwrap();
        let found = hover(&mut h, middle).expect("a face");
        assert_eq!(found.kind(), SubKind::Face, "{name}");
    }
}

fn part() -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    h
}

/// The listed commands of the current workbench, as command search shows them.
fn listed(h: &Harness) -> Vec<(String, String)> {
    h.app
        .registry
        .list()
        .filter(|m| crate::commands::listed(&h.app.state, &m.id))
        .map(|m| (m.id.clone(), m.label.clone()))
        .collect()
}

fn no_duplicates(commands: &[(String, String)]) {
    let mut seen = std::collections::BTreeMap::new();
    for (id, label) in commands {
        if let Some(first) = seen.insert(label.clone(), id.clone()) {
            panic!("'{label}' is both {first} and {id}");
        }
    }
}

/// Finding 2: one entry for one label, and no entry that needs a script.
#[test]
fn command_search_lists_no_label_twice_and_nothing_that_needs_arguments() {
    let design = part();
    let mut sketch = part();
    sketch.run("part.sketch", json!({"support": 2}));
    sketch.wait();
    for h in [design, sketch] {
        let commands = listed(&h);
        no_duplicates(&commands);
        for (id, _) in &commands {
            let mut h = if h.app.state.sketch.is_some() {
                let mut h = part();
                h.run("part.sketch", json!({"support": 2}));
                h.wait();
                h
            } else {
                part()
            };
            if !h.app.registry.enabled(id, &h.app.state) {
                continue;
            }
            if let Err(reason) = h.app.execute(id, &Default::default()) {
                assert!(
                    !reason.is_empty() && !reason.contains("argument"),
                    "{id}: {reason}"
                );
            }
        }
    }
}

/// Finding 2: the first hit for "Sketch" and for "Hole" is the one that works.
#[test]
fn searching_sketch_and_hole_runs_the_first_entry() {
    let mut h = part();
    h.click_on("xy plane");
    for name in ["Sketch", "Hole"] {
        h.key(Key::F, Modifiers::COMMAND);
        h.text(name);
        h.key(Key::Enter, Modifiers::NONE);
        h.wait();
        if name == "Sketch" {
            assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
            h.run("sketch.exit", json!({}));
            h.wait();
        } else {
            let panel = h.app.state.panel.as_ref().expect("the Hole panel");
            assert_eq!(panel.kind, "part.hole");
        }
    }
}

/// Finding 3: once `]` has started picking, arrows step and Enter selects,
/// wherever the keyboard was, until Escape.
#[test]
fn keyboard_picking_keeps_the_arrows_until_escape() {
    let mut h = boxed("iso");
    let name = crate::strings::tr("ui.viewport.name");
    tab_to(&mut h, &name);
    let camera = h.app.state.view.camera;
    h.key(Key::CloseBracket, Modifiers::NONE);
    let first = h.app.state.picks.hover.clone().expect("a highlight");
    assert!(h.app.state.prompt.contains("Esc"), "{}", h.app.state.prompt);
    h.key(Key::ArrowRight, Modifiers::NONE);
    let second = h.app.state.picks.hover.clone().expect("a highlight");
    assert_ne!(first.name, second.name);
    h.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(h.app.state.picks.hover.clone().unwrap().name, first.name);
    assert_eq!(h.app.state.view.camera, camera, "an arrow turned the view");
    h.key(Key::Enter, Modifiers::NONE);
    h.key(Key::ArrowDown, Modifiers::NONE);
    h.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(h.app.state.picks.selected.len(), 2);
    assert_eq!(h.app.state.view.camera, camera);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.state.picks.cycle.is_none() && h.app.state.picks.hover.is_none());
    tab_to(&mut h, &name);
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert_ne!(
        h.app.state.view.camera, camera,
        "arrows turn the view again"
    );
}

/// The names of the widget that has the keyboard.
fn focused(h: &Harness) -> String {
    let update = h.access.as_ref().unwrap();
    let node = update.nodes.iter().find(|(id, _)| *id == update.focus);
    let node = node.map(|n| &n.1);
    let name = node.and_then(|n| n.label().or_else(|| n.value()));
    name.unwrap_or_default().to_owned()
}

fn tab_to(h: &mut Harness, start: &str) {
    for _ in 0..60 {
        if focused(h).starts_with(start) {
            return;
        }
        h.key(Key::Tab, Modifiers::NONE);
    }
    panic!("Tab never reached '{start}'");
}

fn padded() -> Harness {
    let mut h = part();
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    let sketch = h.app.state.sketch.as_ref().unwrap().node.0;
    h.run(
        "sketch.edit",
        json!({"node": sketch, "ops": [
            {"op": "add_point", "at": [0.0, 0.0]},
            {"op": "add_circle", "center": 0, "radius": 10.0},
        ]}),
    );
    h.run("sketch.exit", json!({}));
    h.wait();
    h
}

/// Finding 4: Enter is OK and Escape is Cancel, whatever button has the focus.
#[test]
fn enter_is_ok_and_escape_is_cancel_in_a_definition_panel() {
    let mut h = padded();
    let id = h.id_of("Sketch.1");
    h.run("select.set", json!({"nodes": [id]}));
    h.run("part.pad", json!({}));
    h.wait();
    tab_to(&mut h, "Cancel");
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    assert!(h.app.state.panel.is_none());
    assert!(
        h.app.state.tree.nodes().any(|n| n.label == "Pad.1"),
        "Enter was not OK"
    );

    h.run("select.set", json!({"nodes": [id]}));
    h.run("part.pocket", json!({}));
    h.wait();
    // A value that cannot be read keeps Enter in its field.
    h.retype("Length", "abc");
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    assert!(h.app.state.panel.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    h.wait();
    assert!(h.app.state.panel.is_none());
    assert!(!h.app.state.tree.nodes().any(|n| n.label == "Pocket.1"));
}

/// Finding 4: a reference field takes a tree row chosen with the arrows.
#[test]
fn a_reference_field_takes_a_tree_row_chosen_by_keyboard() {
    let mut h = padded();
    let id = h.id_of("Sketch.1");
    h.run("select.set", json!({"nodes": [id]}));
    h.run("part.pad", json!({}));
    h.wait();
    h.click_on("OK");
    h.wait();
    h.run("select.set", json!({"nodes": []}));
    h.run("part.mirror", json!({}));
    h.wait();
    let field = |h: &Harness| {
        let panel = h.app.state.panel.as_ref().unwrap();
        let plane = panel.fields.iter().find(|f| f.label == "Mirroring element");
        plane
            .unwrap_or_else(|| {
                panic!(
                    "{:?}",
                    panel
                        .fields
                        .iter()
                        .map(|f| f.label.clone())
                        .collect::<Vec<_>>()
                )
            })
            .texts
            .clone()
    };
    let before = field(&h);
    tab_to(&mut h, "Mirroring element");
    // Up the tree until the yz plane is the row.
    let wanted = h.id_of("yz plane");
    for _ in 0..20 {
        h.key(Key::ArrowUp, Modifiers::NONE);
        if h.app.state.tree.chosen == Some(mf_doc::NodeId(wanted)) {
            break;
        }
    }
    assert_eq!(h.app.state.tree.chosen, Some(mf_doc::NodeId(wanted)));
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    assert!(h.app.state.panel.is_some(), "Enter took the row, not OK");
    assert_ne!(field(&h), before);
    assert!(
        field(&h)[0].contains(&wanted.to_string()),
        "{:?}",
        field(&h)
    );
}

fn sketching() -> Harness {
    let mut h = part();
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    h
}

fn sketch_at(h: &mut Harness, x: f64, y: f64) {
    let k = h.app.state.sketch.as_ref().unwrap();
    let area = h.app.viewport_rect.unwrap();
    let projector = crate::sketcher::Projector::new(h.app.state.view.camera, k.frame, area);
    let at = projector.screen(mf_math::DVec2::new(x, y)).unwrap();
    h.time += 1.0;
    h.click(at);
}

fn dof(h: &Harness) -> usize {
    h.app.state.sketch.as_ref().unwrap().model.dof
}

/// Finding 5: elements are selected and constrained without a pointer.
#[test]
fn sketch_elements_are_selected_by_keyboard() {
    let mut h = sketching();
    let node = h.app.state.sketch.as_ref().unwrap().node.0;
    h.run(
        "sketch.edit",
        json!({"node": node, "ops": [
            {"op": "add_point", "at": [10.0, 10.0]},
            {"op": "add_point", "at": [30.0, 12.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_point", "at": [10.0, 25.0]},
            {"op": "add_point", "at": [30.0, 22.0]},
            {"op": "add_line", "start": 3, "end": 4},
        ]}),
    );
    h.wait();
    let line = |h: &Harness| h.app.state.prompt.starts_with("Line #");
    let step_to_line = |h: &mut Harness| {
        for _ in 0..12 {
            h.key(Key::CloseBracket, Modifiers::NONE);
            if line(h) {
                return;
            }
        }
        panic!("no line highlighted: {}", h.app.state.prompt);
    };
    let free = dof(&h);
    step_to_line(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    step_to_line(&mut h);
    h.key(Key::Enter, Modifiers::SHIFT);
    let selected = h.app.state.sketch.as_ref().unwrap().selection.len();
    assert_eq!(selected, 2, "{}", h.app.state.prompt);
    h.run("sketch.constrain.parallel", json!({}));
    h.wait();
    assert_eq!(dof(&h), free - 1, "{}", h.app.state.prompt);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.state.picks.cycle.is_none());
    assert!(h.app.state.sketch.is_some(), "Esc only ended picking");
}

/// Finding 6: the origin and the axes hold what is put on them.
#[test]
fn a_point_on_the_origin_or_an_axis_is_constrained_to_it() {
    // A circle: only its radius stays free.
    let mut h = sketching();
    h.run("sketch.tool.circle", json!({}));
    sketch_at(&mut h, 0.3, -0.2);
    sketch_at(&mut h, 15.0, 9.0);
    assert_eq!(dof(&h), 1);
    // A point on either axis keeps one degree of freedom, off them two.
    for (at, left) in [((20.0, 0.3), 1), ((-0.3, 14.0), 1), ((18.0, 12.0), 2)] {
        let mut h = sketching();
        h.run("sketch.tool.point", json!({}));
        sketch_at(&mut h, at.0, at.1);
        assert_eq!(dof(&h), left, "{at:?}");
    }
    // The snap has its own switch.
    let mut h = sketching();
    let off = mf_cmd::SettingValue::Bool(false);
    for name in ["sketch.snap.axes", "sketch.snap.grid"] {
        h.app.state.config.settings.set(name, off.clone()).unwrap();
    }
    h.run("sketch.tool.point", json!({}));
    sketch_at(&mut h, 20.3, 0.4);
    assert_eq!(dof(&h), 2);
}

/// A plate from (0,0,0) to (100,100,10).
fn plate() -> Harness {
    let mut h = part();
    h.run(
        "feature.insert",
        json!({"kind": "prim.block", "params": {"dx": 100, "dy": 100, "dz": 10}}),
    );
    h
}

/// A sketch on the xy plane, finished.
fn sketch_of(h: &mut Harness, ops: serde_json::Value) -> u64 {
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    let node = h.app.state.sketch.as_ref().unwrap().node.0;
    h.run("sketch.edit", json!({"node": node, "ops": ops}));
    h.run("sketch.exit", json!({}));
    h.wait();
    node
}

fn circle_ops() -> serde_json::Value {
    json!([
        {"op": "add_point", "at": [70.0, 50.0]},
        {"op": "add_circle", "center": 0, "radius": 5.0},
    ])
}

fn check_box(h: &mut Harness, name: &str) {
    let update = h.access.as_ref().unwrap();
    let found = update
        .nodes
        .iter()
        .find(|(_, n)| n.role() == egui::accesskit::Role::CheckBox && n.label() == Some(name));
    let b = found.and_then(|(_, n)| n.bounds()).expect("a check box");
    let at = Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    h.click(at);
}

fn position(h: &Harness) -> Vec<String> {
    let panel = h.app.state.panel.as_ref().expect("a panel");
    let field = panel.fields.iter().find(|f| f.spec.name == "position");
    field.expect("a position field").texts.clone()
}

/// Finding 7: a profile left selected does not become the Hole's position.
#[test]
fn a_new_hole_does_not_take_the_pocket_profile_as_its_position() {
    let mut h = plate();
    let profile = sketch_of(&mut h, circle_ops());
    h.run("select.set", json!({"nodes": [profile]}));
    h.run("part.pocket", json!({}));
    h.wait();
    check_box(&mut h, "Reverse direction");
    h.wait();
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none());
    h.run("select.set", json!({"nodes": [profile]}));
    h.run("part.hole", json!({}));
    h.wait();
    assert_eq!(position(&h), [""]);
    h.run("panel.cancel", json!({}));
    let point = sketch_of(&mut h, json!([{"op": "add_point", "at": [20.0, 20.0]}]));
    h.run("select.set", json!({"nodes": [point]}));
    h.run("part.hole", json!({}));
    h.wait();
    assert_ne!(position(&h), [""]);
}

fn rect_of(h: &Harness, id: &'static str) -> egui::Rect {
    h.ctx
        .memory(|m| m.area_rect(egui::Id::unique(id)))
        .unwrap_or_else(|| panic!("no {id}"))
}

/// Finding 8: a panel being filled says what is missing in itself, and no
/// message covers it.
#[test]
fn a_panel_being_filled_shows_no_messages_over_its_buttons() {
    let mut h = plate();
    let block = h.id_of("Block.1");
    h.run("select.set", json!({"nodes": [block]}));
    h.run("part.rect_pattern", json!({}));
    h.wait();
    let notices = |h: &Harness| {
        let shown = h.app.state.notices.iter();
        shown.map(|n| n.text.clone()).collect::<Vec<_>>()
    };
    let error = |h: &Harness| h.app.state.panel.as_ref().unwrap().error.clone();
    assert!(notices(&h).is_empty(), "{:?}", notices(&h));
    let said = error(&h).expect("said in the panel");
    assert!(said.contains("First direction"), "{said}");
    assert!(!said.contains("direction_1"), "{said}");
    // A value the feature refuses: still only in the panel.
    h.click_on("xy plane");
    h.wait();
    assert!(notices(&h).is_empty(), "{:?}", notices(&h));
    let said = error(&h).expect("the spacing is zero");
    assert!(!said.contains("spacing_1"), "{said}");
    // A message from elsewhere keeps clear of the panel.
    h.app.state.notify_error("elsewhere".to_owned());
    h.settle();
    h.settle();
    let (panel, message) = (rect_of(&h, "feature_panel"), rect_of(&h, "notices"));
    assert!(!panel.intersects(message), "{panel:?} {message:?}");
}

/// Finding 9: a direction given by numbers reads as one and can be replaced.
#[test]
fn a_scripted_direction_reads_as_an_axis_or_a_vector() {
    let mut h = plate();
    let block = h.id_of("Block.1");
    h.run(
        "feature.insert",
        json!({"kind": "part.rect_pattern", "params": {
            "object": [block], "direction_1": [0.0, 0.6, 0.8], "instances_1": 2,
            "spacing_1": 200.0, "direction_2": [1.0, 0.0, 0.0],
        }}),
    );
    h.wait();
    let row = h
        .app
        .state
        .tree
        .nodes()
        .find(|n| n.label.contains("Pattern"));
    let row = row.expect("the pattern").label.clone();
    let at = h.find(&row).unwrap();
    h.double_click(at);
    h.wait();
    let names: Vec<&str> = h.nodes.iter().map(|n| n.0.as_str()).collect();
    for wanted in ["(0, 0.6, 0.8)", "X axis"] {
        assert!(
            names.iter().any(|n| n.contains(wanted)),
            "{wanted}: {names:?}"
        );
    }
    let button = h.nodes.iter().find(|n| n.0.contains("(0, 0.6, 0.8)"));
    let button = button.unwrap().1;
    h.click(button);
    h.click_on("xy plane");
    let panel = h.app.state.panel.as_ref().unwrap();
    let field = panel.fields.iter().find(|f| f.spec.name == "direction_1");
    let id = h
        .app
        .state
        .tree
        .nodes()
        .find(|n| n.label == "xy plane")
        .unwrap()
        .id;
    assert!(field.unwrap().texts[0].contains(&id.0.to_string()));
}

/// Finding 12: a plane selected measures the part; an empty part says why not.
#[test]
fn mass_properties_of_a_plane_measure_the_part() {
    let mut h = plate();
    h.click_on("xy plane");
    h.run("measure.mass_properties", json!({}));
    h.wait();
    let errors = |h: &Harness| h.app.state.notices.iter().filter(|n| n.error).count();
    assert_eq!(errors(&h), 0, "{}", h.app.state.prompt);
    let measured = h.app.state.properties.as_ref().expect("the properties");
    let node = measured.node;
    assert_eq!(
        node,
        Some(h.app.state.session.active().unwrap().document().root())
    );
    let mut h = part();
    h.click_on("xy plane");
    h.run("measure.mass_properties", json!({}));
    h.wait();
    assert_eq!(errors(&h), 0);
    assert!(
        h.app.state.prompt.contains("select"),
        "{}",
        h.app.state.prompt
    );
}

/// The Circular Pattern panel, to a volume worked out by hand: a 100 x 100 x 10
/// plate with four bosses of radius 5 standing 10 above it.
#[test]
fn the_circular_pattern_panel_gives_the_volume_worked_out_by_hand() {
    let mut h = plate();
    let profile = sketch_of(&mut h, circle_ops());
    h.run("select.set", json!({"nodes": [profile]}));
    h.run("part.pad", json!({}));
    h.wait();
    h.retype("Length", "20");
    h.click_on("OK");
    h.wait();
    let pad = h.id_of("Pad.1");
    h.run("select.set", json!({"nodes": [pad]}));
    h.run("part.circ_pattern", json!({}));
    h.wait();
    // The normal of the xy plane, through the middle of the plate.
    h.click_on("xy plane");
    h.retype("Axis point (mm) X", "50");
    h.retype("Axis point (mm) Y", "50");
    h.wait();
    h.click_on("OK");
    h.wait();
    let panel = h.app.state.panel.as_ref();
    assert!(panel.is_none(), "{:?}", panel.and_then(|p| p.error.clone()));
    let body = h.id_of("PartBody");
    let mass = h.app.state.session.mass_of(mf_doc::NodeId(body)).unwrap();
    let expected = 100.0 * 100.0 * 10.0 + 4.0 * std::f64::consts::PI * 25.0 * 10.0;
    assert!(
        (mass.volume - expected).abs() < 1e-6 * expected,
        "{}",
        mass.volume
    );
}

/// Finding 11: an action-bar label breaks at spaces only.
#[test]
fn action_bar_labels_never_split_a_word() {
    let h = part();
    // Seven units a character, so long words do not fit at the usual size.
    let measure = |text: &str, size: f32| text.chars().count() as f32 * size * 0.6;
    let labels: Vec<String> = h.app.registry.list().map(|m| m.label.clone()).collect();
    let long = "Supercalifragilistic pattern of many instances here".to_owned();
    for label in labels.iter().chain([&long]) {
        let (lines, size) = crate::layout::caption::lines(label, 70.0, 11.5, 9.5, measure);
        assert!(lines.len() <= 2 && size >= 9.5, "{label}: {lines:?}");
        let words: Vec<&str> = label.split_whitespace().collect();
        for line in &lines {
            assert!(measure(line, size) <= 70.0, "{label}: {lines:?}");
            for word in line.split_whitespace() {
                let whole = words.contains(&word);
                assert!(whole || word.ends_with('\u{2026}'), "{label}: {lines:?}");
            }
        }
        let fits = words.iter().all(|w| measure(w, 9.5) <= 70.0) && label.len() < 20;
        if fits {
            assert_eq!(lines.join(" "), words.join(" "), "{label}");
        }
    }
}

/// Finding 10: a lost reference is said in words, with the names the panel's
/// list uses, and without the stored form.
#[test]
fn a_lost_edge_is_named_by_feature_and_face() {
    let mut h = part();
    let corners = [[-30.0, -20.0], [30.0, -20.0], [30.0, 20.0], [-30.0, 20.0]];
    let mut ops: Vec<_> = corners
        .iter()
        .map(|p| json!({"op": "add_point", "at": p}))
        .collect();
    ops.extend((0..4).map(|i| json!({"op": "add_line", "start": i, "end": (i + 1) % 4})));
    let profile = sketch_of(&mut h, json!(ops));
    h.run("select.set", json!({"nodes": [profile]}));
    h.run("part.pad", json!({}));
    h.wait();
    h.click_on("OK");
    h.wait();
    h.run("view.iso", json!({}));
    h.run("view.fit_all", json!({}));
    h.wait();
    let view = View::new(h.app.state.view.camera, h.app.viewport_rect.unwrap());
    let edge = view.screen(DVec3::new(30.0, -20.0, 5.0)).unwrap();
    h.time += 1.0;
    h.click(edge);
    let listed = crate::pick::label(&h.app.state, &h.app.state.picks.selected[0]);
    h.run("part.fillet", json!({}));
    h.wait();
    h.retype("Radius", "3");
    h.click_on("OK");
    h.wait();
    h.run(
        "sketch.edit",
        json!({"node": profile, "ops": [
            {"op": "remove", "entity": 4},
            {"op": "add_point", "at": [0.0, -30.0]},
            {"op": "add_line", "start": 0, "end": 8},
            {"op": "add_line", "start": 8, "end": 1},
        ]}),
    );
    h.wait();
    let id = h.id_of("Edge Fillet.1");
    let open = h.app.state.session.active().unwrap();
    let node = open.document().node(mf_doc::NodeId(id)).unwrap();
    let said = match &node.state {
        mf_doc::NodeState::Error(why) => why.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        said,
        "Edge Fillet.1: the edge between Pad.1 / side face 4 and \
         Pad.1 / side face 5 no longer exists"
    );
    for face in ["side face 4", "side face 5"] {
        assert!(listed.contains(face), "{listed}");
    }
}
