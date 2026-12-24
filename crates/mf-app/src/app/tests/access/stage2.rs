//! The walk over the Sketcher and Part Design surfaces. The feature panels come
//! from the feature registry and the Sketcher tools from the command registry,
//! so a new kind or tool is walked without being listed here.

use mf_feat::{SKETCH, ValueType};
use serde_json::json;

use super::*;
use crate::app::tests::macros::{fixture, padded, polygon, sketch};
use crate::panel;

/// Feature kinds: every one that a panel edits.
fn kinds() -> Vec<String> {
    let h = Harness::empty();
    let features = h.app.state.session.features();
    features
        .schemas()
        .filter(|s| s.kind != SKETCH && !s.params.is_empty())
        .filter(|s| s.kind != mf_doc::product::INSTANCE_KIND)
        .map(|s| s.kind.clone())
        .collect()
}

/// Each kind's panel with its references picked, then with each word of its
/// lists and each state of its check boxes, so that fields which appear only
/// sometimes are walked too.
fn feature_panels() -> usize {
    let mut walked = 0;
    for kind in kinds() {
        let mut h = Harness::empty();
        let values = fixture(&mut h, &kind).unwrap_or_default();
        panel::open_insert(&mut h.app.state, &kind).expect("the panel opens");
        {
            let open = h.app.state.panel.as_mut().expect("a panel");
            for (name, value) in &values {
                let field = open.fields.iter_mut().find(|f| f.spec.name == *name);
                field.expect("a field").set_value(value);
            }
        }
        panel::apply(&mut h.app.state);
        h.wait();
        walked += walk(&mut h, &format!("{kind} panel"));
        let switches: Vec<(usize, Vec<String>)> =
            h.app.state.panel.as_ref().map_or_else(Vec::new, |p| {
                let fields = p.fields.iter().enumerate();
                fields
                    .filter_map(|(at, f)| match f.spec.ty {
                        ValueType::Bool => Some((at, vec!["true".to_owned()])),
                        _ if !f.spec.choices.is_empty() => Some((at, f.spec.choices.clone())),
                        _ => None,
                    })
                    .collect()
            });
        for (at, words) in switches {
            for word in words {
                let Some(open) = h.app.state.panel.as_mut() else {
                    break;
                };
                let before = std::mem::replace(&mut open.fields[at].texts, vec![word.clone()]);
                h.wait();
                check(&h, &format!("{kind} panel, {word}"));
                if let Some(open) = h.app.state.panel.as_mut() {
                    open.fields[at].texts = before;
                }
            }
        }
        // A formula on the first number, and the menu of that field.
        let number = h.app.state.panel.as_ref().and_then(|p| {
            let fields = &p.fields;
            (0..fields.len()).find(|&i| fields[i].numeric() && fields[i].applies(fields))
        });
        if let Some(at) = number {
            let open = h.app.state.panel.as_mut().expect("a panel");
            let label = open.fields[at].label.clone();
            open.fields[at].type_in("=1".to_owned());
            h.wait();
            walked += walk(&mut h, &format!("{kind} panel with a formula"));
            let field = h
                .fields
                .iter()
                .find(|f| f.0.starts_with(&label))
                .map(|f| f.1);
            h.click(field.expect("the field"));
            h.key(Key::F10, Modifiers::SHIFT);
            h.wait();
            h.named_node("Edit formula");
            h.named_node("Clear formula");
            walked += check(&h, &format!("{kind} formula menu"));
            h.tab_to("Clear formula");
            h.tap(Key::Escape);
        }
    }
    walked
}

/// Parameters, relations, the parameter window, the questions before deleting,
/// the selection filter and the passing messages.
fn knowledge_and_dialogs() -> usize {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    let pad = padded(&mut h);
    h.run(
        "param.create",
        json!({"name": "Width", "type": "length", "value": 60}),
    );
    h.run(
        "param.create",
        json!({"name": "Depth", "type": "length", "formula": "Width / 2"}),
    );
    h.run(
        "feature.set_formula",
        json!({"node": pad, "name": "length", "formula": "Width / 4"}),
    );
    h.wait();
    let mut walked = walk(&mut h, "parameters and relations");
    for name in ["Faces", "Edges", "Vertices", "Features"] {
        h.named_node(name);
    }
    let row = h.find("Width = 60 mm").expect("the parameter row");
    h.click(row);
    h.key(Key::F10, Modifiers::SHIFT);
    h.wait();
    walked += check(&h, "parameter row menu");
    h.tap(Key::Escape);
    for (command, args) in [
        ("knowledge.new", json!({})),
        ("knowledge.edit", json!({"name": "Depth"})),
    ] {
        h.run(command, args);
        h.wait();
        walked += walk(&mut h, command);
        h.tap(Key::Escape);
        h.wait();
        assert!(h.app.state.knowledge.is_none());
    }
    // Deleting what a feature uses, and deleting a container.
    for label in ["Sketch.1", "PartBody"] {
        let node = h.id_of(label);
        h.app.state.tree.chosen = None;
        h.run("select.set", json!({"nodes": [node]}));
        let behind = reach::behind(&h);
        h.tap(Key::Delete);
        h.wait();
        assert!(h.app.state.confirm.is_some(), "{label}");
        walked += walk_over(&mut h, &format!("delete question for {label}"), &behind);
        h.tap(Key::Escape);
        h.wait();
    }
    h.app.state.notify("A message".to_owned());
    h.app.state.notify_error("A failure".to_owned());
    h.settle();
    walked += walk(&mut h, "messages");
    walked
}

/// The buttons of every page of the action bar.
fn action_bar_pages(h: &mut Harness, surface: &str) -> usize {
    let tabs: Vec<String> = h
        .update()
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Tab)
        .map(|(_, n)| h.name_of(n))
        .filter(|n| !n.ends_with('*') && n != "Part")
        .collect();
    let mut walked = 0;
    for tab in tabs {
        h.click_on(&tab);
        walked += walk(h, &format!("{surface}, {tab}"));
    }
    walked
}

/// A part in the Sketcher on the xy plane holding two lines of an open profile.
fn in_sketch() -> Harness {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    let mut ops = polygon(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]]);
    ops.pop();
    ops.push(json!({"op": "add_constraint",
        "kind": {"Length": {"line": 3, "value": 40}}}));
    let node = sketch(&mut h, json!(2), ops);
    h.run("sketch.enter", json!({"node": node}));
    h.wait();
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
    h
}

fn sketcher() -> usize {
    let mut h = in_sketch();
    let mut walked = action_bar_pages(&mut h, "Sketcher");
    // Every tool and operation, with its fields.
    let tools: Vec<String> = h
        .app
        .registry
        .list()
        .map(|m| m.id.clone())
        .filter(|id| id.starts_with("sketch.tool.") || id.starts_with("sketch.op."))
        .collect();
    assert!(tools.len() > 15, "{tools:?}");
    for tool in tools {
        let mut h = in_sketch();
        h.run(&tool, json!({}));
        h.wait();
        walked += check(&h, &tool);
    }
    // Typed coordinates: Tab moves between the fields of the tool.
    let mut h = in_sketch();
    h.run("sketch.tool.line", json!({}));
    h.wait();
    h.text("5");
    h.wait();
    walked += check(&h, "typed coordinates");
    assert_eq!(h.focus().map(accesskit::Node::role), Some(Role::TextInput));
    let first = h.focused();
    h.tap(Key::Tab);
    assert_ne!(h.focused(), first, "Tab moves to the next field");
    h.tap(Key::Escape);
    // The dialogs.
    let mut h = in_sketch();
    h.run("sketch.select", json!({"ids": [3, 4]}));
    h.run("sketch.constraints_dialog", json!({}));
    h.wait();
    walked += walk(&mut h, "constraint dialog");
    let mut h = in_sketch();
    h.run("sketch.analysis", json!({}));
    h.wait();
    walked += walk(&mut h, "Sketch Analysis");
    let mut h = in_sketch();
    h.run("sketch.edit_dimension", json!({"constraint": 0}));
    h.wait();
    walked += walk(&mut h, "dimension field");
    let mut h = in_sketch();
    h.run("sketch.select", json!({"ids": [3]}));
    h.run("sketch.constrain.horizontal", json!({}));
    let behind = reach::behind(&h);
    h.run("sketch.constrain.vertical", json!({}));
    h.wait();
    walked += walk_over(&mut h, "over-constraint", &behind);
    walked
}

pub(super) fn surfaces() -> usize {
    let mut h = Harness::empty();
    h.run("doc.new_part", json!({"name": "Part"}));
    let mut walked = action_bar_pages(&mut h, "Part Design");
    walked += feature_panels();
    walked += knowledge_and_dialogs();
    walked += sketcher();
    walked
}
