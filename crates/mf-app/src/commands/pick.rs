//! Selecting faces, edges and vertices, and the selection filter.

use mf_cmd::{Args, CommandError};
use mf_doc::NodeId;
use mf_topo::name::SubShapeName;
use serde_json::Value;

use super::{Registry, add, failed, set_flag};
use crate::pick::{self, Filter, SubElement};
use crate::state::AppState;
use crate::strings::{tr, tr_args};

/// The arguments that describe an element.
pub fn element_args(element: &SubElement, toggle: bool) -> Args {
    Args::from([
        ("owner".to_owned(), Value::from(element.owner.0)),
        ("solid".to_owned(), Value::from(element.solid.0)),
        ("feature".to_owned(), Value::from(element.feature.0)),
        (
            "name".to_owned(),
            serde_json::to_value(&element.name).unwrap_or_default(),
        ),
        ("planar".to_owned(), Value::from(element.planar)),
        ("toggle".to_owned(), Value::from(toggle)),
    ])
}

/// The element the arguments describe.
pub fn element_of(args: &Args) -> Result<(SubElement, bool), String> {
    let bad = || tr("ui.error.bad_pick");
    let node = |key: &str| args.get(key).and_then(Value::as_u64).map(NodeId);
    let name = args.get("name").cloned().ok_or_else(bad)?;
    let element = SubElement {
        owner: node("owner").ok_or_else(bad)?,
        solid: node("solid").ok_or_else(bad)?,
        feature: node("feature").ok_or_else(bad)?,
        name: serde_json::from_value::<SubShapeName>(name).map_err(|_| bad())?,
        planar: args.get("planar").and_then(Value::as_bool) == Some(true),
    };
    let toggle = args.get("toggle").and_then(Value::as_bool) == Some(true);
    Ok((element, toggle))
}

/// Selects what the keyboard highlights; an open panel takes it instead.
fn choose(s: &mut AppState, toggle: bool) -> Result<(), String> {
    if s.sketch.is_some() {
        return crate::sketcher::take_element(s, toggle);
    }
    let element = s
        .picks
        .hover
        .clone()
        .ok_or_else(|| tr("pick.error.nothing"))?;
    if s.panel.is_some() {
        return crate::panel::take(s, &element);
    }
    if s.sketch_pick && element.planar {
        let support = Args::from([("support".to_owned(), element.reference())]);
        return crate::sketcher::start(s, &support);
    }
    pick::select(s, element, toggle)?;
    if s.picks.cycle.is_some()
        && let Some(element) = &s.picks.hover
    {
        s.prompt = tr_args("pick.prompt.kept", &[("name", &pick::label(s, element))]);
    }
    Ok(())
}

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "pick.select",
            "Select Element",
            "Select a face, edge or vertex",
            "feature",
        ),
        |s, args| {
            let (element, toggle) = element_of(args).map_err(failed)?;
            pick::select(s, element, toggle).map_err(failed)
        },
    )?;
    add(
        r,
        (
            "pick.node",
            "Select Sketch",
            "Select a sketch by its curves",
            "sketch",
        ),
        |s, args| node(s, args).map_err(failed),
    )?;
    for (id, label, tooltip, by) in [
        (
            "pick.next",
            "Next Element",
            "Highlight the next face, edge or vertex",
            1,
        ),
        (
            "pick.previous",
            "Previous Element",
            "Highlight the previous face, edge or vertex",
            -1,
        ),
    ] {
        add(r, (id, label, tooltip, "feature"), move |s, _| {
            pick::cycle(s, by).map_err(failed)
        })?;
    }
    for (id, label, tooltip, toggle) in [
        (
            "pick.choose",
            "Select Highlighted",
            "Select the highlighted element",
            false,
        ),
        (
            "pick.choose_add",
            "Add Highlighted",
            "Add the highlighted element to the selection, or take it out",
            true,
        ),
    ] {
        add(r, (id, label, tooltip, "feature"), move |s, _| {
            choose(s, toggle).map_err(failed)
        })?;
    }
    let labels = [
        ("Filter Faces", "Allow faces to be selected"),
        ("Filter Edges", "Allow edges to be selected"),
        ("Filter Vertices", "Allow vertices to be selected"),
        ("Filter Features", "Allow whole features to be selected"),
    ];
    for ((setting, id), (label, tooltip)) in Filter::KEYS.into_iter().zip(labels) {
        add(r, (id, label, tooltip, "feature"), move |s, _| {
            if Filter::is_sub_element(setting) && pick::sub_elements_unavailable(s) {
                return Err(failed(tr("pick.filter.products")));
            }
            s.picks.cycle = None;
            s.picks.hover = None;
            set_flag(s, setting)
        })?;
    }
    Ok(())
}

/// A click on a sketch curve: selects the sketch.
fn node(s: &mut AppState, args: &Args) -> Result<(), String> {
    let node = args.get("node").and_then(Value::as_u64);
    let node = node.ok_or_else(|| tr("ui.error.bad_pick"))?;
    let toggle = args.get("toggle").and_then(Value::as_bool) == Some(true);
    let mut nodes: Vec<u64> = match toggle {
        true => s.selection().iter().map(|n| n.0).collect(),
        false => Vec::new(),
    };
    match nodes.iter().position(|&n| n == node) {
        Some(at) => drop(nodes.remove(at)),
        None => nodes.push(node),
    }
    s.tree.reveal = Some(NodeId(node));
    super::editing::select_nodes(s, &nodes)
}
