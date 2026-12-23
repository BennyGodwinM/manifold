//! Filling the panel's reference fields from what is picked, and coming back
//! from a sketch made for the panel.

use mf_cmd::Args;
use mf_doc::NodeId;
use mf_feat::{Produces, SKETCH, kinds};
use mf_topo::name::SubShapeName;
use serde_json::Value as Json;

use super::reference::{grouped, items, valued};
use super::{FeaturePanel, Field, RefKind, open};
use crate::pick::{SubElement, SubKind};
use crate::state::AppState;
use crate::strings::tr;

/// Puts an element into a field that takes it; false if it does not.
fn fill(field: &mut Field, element: &SubElement, thickness: f64) -> bool {
    let Some(kind) = field.reference() else {
        return false;
    };
    let fits = match kind {
        RefKind::Sketch => false,
        RefKind::Axis => element.kind() == SubKind::Edge,
        RefKind::Support => element.kind() == SubKind::Face && element.planar,
        RefKind::Faces | RefKind::Valued => element.kind() == SubKind::Face,
        RefKind::Edges => element.kind() == SubKind::Edge,
        RefKind::Direction => {
            element.kind() == SubKind::Edge || element.kind() == SubKind::Face && element.planar
        }
        RefKind::Features => false,
    };
    if !fits {
        return false;
    }
    let reference = element.reference();
    if kind == RefKind::Valued {
        let mut list = valued(&field.value());
        match list
            .iter()
            .position(|r| r.0.get("name") == reference.get("name"))
        {
            Some(at) => drop(list.remove(at)),
            None => list.push((reference, thickness)),
        }
        field.set_value(&grouped(&list));
    } else if kind.list() {
        let mut list = match field.value() {
            Json::Array(list) => list,
            Json::Null => Vec::new(),
            one => vec![one],
        };
        // A second pick takes it out again.
        match list
            .iter()
            .position(|r| r.get("name") == reference.get("name"))
        {
            Some(at) => drop(list.remove(at)),
            None => list.push(reference),
        }
        field.set_value(&Json::Array(list));
    } else {
        field.set_value(&reference);
    }
    true
}

/// Puts a node into a field that takes it.
fn fill_node(s: &AppState, field: &mut Field, node: NodeId) -> bool {
    let found = s.session.active().and_then(|d| d.document().node(node));
    let Some(kind) = found.map(|n| n.kind.as_str()) else {
        return false;
    };
    let produces = s.session.features().schema(kind).map(|s| s.produces);
    let fits = match field.reference() {
        Some(RefKind::Sketch) => kind == SKETCH,
        Some(RefKind::Support | RefKind::Direction) => kind == kinds::PLANE,
        Some(RefKind::Axis) => kind.contains("axis") || kind.contains("line"),
        Some(RefKind::Features) => produces == Some(Produces::Solid),
        _ => false,
    };
    if fits && field.reference() == Some(RefKind::Features) {
        let mut list = match field.value() {
            Json::Array(list) => list,
            _ => Vec::new(),
        };
        let node = Json::from(node.0);
        if !list.contains(&node) {
            list.push(node);
        }
        field.set_value(&Json::Array(list));
        return true;
    }
    if fits {
        // A bare number in an axis is a sketch line, so a node says it is one.
        match field.reference() {
            Some(RefKind::Axis) => field.set_value(&serde_json::json!({ "node": node.0 })),
            _ => field.set_value(&Json::from(node.0)),
        }
    }
    fits
}

/// The field a pick goes to: the chosen one, else the first that takes it.
fn offer(panel: &mut FeaturePanel, mut put: impl FnMut(&mut Field) -> bool) -> bool {
    let chosen = panel.active;
    let order = chosen.into_iter().chain(0..panel.fields.len());
    for at in order {
        if let Some(field) = panel.fields.get_mut(at)
            && put(field)
        {
            panel.active = Some(at);
            return true;
        }
    }
    false
}

/// The solid a reference of feature `node` may name: `solid`, unless that is
/// the feature itself or comes after it, then the one before the feature.
fn before(s: &AppState, node: NodeId, solid: NodeId) -> NodeId {
    let Some(doc) = s.session.active().map(|d| d.document()) else {
        return solid;
    };
    let siblings = doc
        .node(node)
        .and_then(|n| doc.node(n.parent?))
        .map_or(&[][..], |p| &p.children[..]);
    let place = |id: NodeId| siblings.iter().position(|&c| c == id);
    let (Some(at), Some(of_solid)) = (place(node), place(solid)) else {
        return solid;
    };
    if of_solid < at {
        return solid;
    }
    let solid_before = siblings[..at].iter().rev().copied().find(|&c| {
        doc.output_as::<mf_feat::FeatureOutput>(c)
            .is_some_and(|o| matches!(o, mf_feat::FeatureOutput::Solid(_)))
    });
    solid_before.unwrap_or(solid)
}

/// The sub-shapes the open panel's fields name, each with the node of the solid
/// the reference is on.
pub fn referenced(s: &AppState) -> Vec<(NodeId, SubShapeName)> {
    let Some(panel) = &s.panel else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for field in &panel.fields {
        let Some(kind) = field.reference() else {
            continue;
        };
        for item in items(kind, &field.value()) {
            let node = item.get("node").and_then(Json::as_u64);
            let name = item.get("name").cloned();
            let name = name.and_then(|n| serde_json::from_value::<SubShapeName>(n).ok());
            if let (Some(node), Some(name)) = (node, name) {
                out.push((NodeId(node), name));
            }
        }
    }
    out
}

/// What a face newly listed with a thickness of its own starts with: the
/// feature's thickness.
fn other_thickness(s: &AppState, panel: &FeaturePanel) -> f64 {
    let main = panel.fields.iter().find(|f| f.spec.name == "thickness");
    let held = main.and_then(|f| f.json(s.units()).ok());
    held.and_then(|v| v.as_f64()).unwrap_or(1.0)
}

/// A face or edge picked while the panel is open.
pub fn take(s: &mut AppState, element: &SubElement) -> Result<(), String> {
    let Some(mut panel) = s.panel.take() else {
        return Ok(());
    };
    let mut element = element.clone();
    if let Some(node) = panel.node {
        element.solid = before(s, node, element.solid);
    }
    let element = &element;
    // The preview's own faces cannot support the feature that makes them.
    let own = panel.editing.is_none() && panel.node == Some(element.feature);
    let thickness = other_thickness(s, &panel);
    let taken = !own && offer(&mut panel, |f| fill(f, element, thickness));
    if taken {
        panel.due = Some(0.0);
    }
    s.panel = Some(panel);
    if taken {
        Ok(())
    } else {
        Err(tr(if own {
            "panel.error.own_element"
        } else {
            "panel.error.not_taken"
        }))
    }
}

/// A node picked in the view or the tree; true if a field took it.
pub fn take_node(s: &mut AppState, node: NodeId) -> bool {
    let Some(mut panel) = s.panel.take() else {
        return false;
    };
    let taken = offer(&mut panel, |f| fill_node(s, f, node));
    if taken {
        panel.due = Some(0.0);
    }
    s.panel = Some(panel);
    taken
}

/// Whether a selected sketch can play the field's role: a profile needs a
/// closed profile, a positioning sketch exactly one point of its own. Anything
/// that is not a sketch field is not judged here.
fn sketch_suits(s: &AppState, field: &Field, node: NodeId) -> bool {
    if field.reference() != Some(RefKind::Sketch) {
        return true;
    }
    let open = s.session.active().map(|d| d.document());
    let Some(mf_feat::FeatureOutput::Sketch(out)) =
        open.and_then(|d| d.output_as::<mf_feat::FeatureOutput>(node))
    else {
        return false;
    };
    if field.spec.name != "position" {
        return !out.profiles.profiles.is_empty();
    }
    let entities = || out.sketch.entities().filter(|(_, e)| !e.construction);
    let used: std::collections::BTreeSet<_> =
        entities().flat_map(|(_, e)| e.geometry.points()).collect();
    let free = entities().filter(|(id, e)| {
        matches!(e.geometry, mf_sketch::Geometry::Point { .. }) && !used.contains(id)
    });
    free.count() == 1
}

/// Fills a new panel from what was selected before it opened.
pub(super) fn preselect(s: &AppState, panel: &mut FeaturePanel) {
    for node in s.selection() {
        offer(panel, |f| {
            f.texts.first().is_some_and(String::is_empty)
                && sketch_suits(s, f, node)
                && fill_node(s, f, node)
        });
    }
    // Faces and edges selected beforehand go into the first list that takes
    // them.
    let thickness = other_thickness(s, panel);
    for element in &s.picks.selected {
        let lists = panel
            .fields
            .iter_mut()
            .filter(|f| f.reference().is_some_and(RefKind::list));
        for field in lists {
            if fill(field, element, thickness) {
                break;
            }
        }
    }
    panel.active = panel
        .fields
        .iter()
        .position(|f| f.reference().is_some() && f.texts.first().is_some_and(String::is_empty));
    panel.seen = s.selection();
}

/// A panel put aside while its profile is sketched.
pub struct Stash {
    kind: String,
    editing: Option<NodeId>,
    values: Vec<(Vec<String>, Option<String>)>,
    /// The field the sketch is for.
    field: usize,
    sketch: Option<NodeId>,
}

/// Puts the panel aside and starts a sketch for field `field`.
pub fn new_sketch(s: &mut AppState, field: usize) -> Result<(), String> {
    let Some(panel) = &s.panel else {
        return Ok(());
    };
    let stash = Stash {
        kind: panel.kind.clone(),
        editing: panel.editing,
        values: panel
            .fields
            .iter()
            .map(|f| (f.texts.clone(), f.formula.clone()))
            .collect(),
        field,
        sketch: None,
    };
    super::cancel(s);
    // A selected sketch would be opened instead of a new one made.
    let selected_sketch = s
        .selection()
        .iter()
        .any(|&n| crate::doc::node_kind(&s.session, n) == SKETCH);
    if selected_sketch {
        crate::commands::editing::select_nodes(s, &[])?;
    }
    s.panel_stash = Some(stash);
    crate::sketcher::start(s, &Args::new())
}

/// Brings the panel back once the Sketcher is left.
pub fn resume(s: &mut AppState) {
    let Some(mut stash) = s.panel_stash.take() else {
        return;
    };
    if let Some(sketcher) = &s.sketch {
        stash.sketch = Some(sketcher.node);
        s.panel_stash = Some(stash);
        return;
    }
    if s.sketch_pick {
        s.panel_stash = Some(stash);
        return;
    }
    if s.panel.is_some() {
        return;
    }
    if let Err(e) = open(s, &stash.kind, stash.editing) {
        s.notify_error(e);
        return;
    }
    let Some(panel) = &mut s.panel else { return };
    for (field, (texts, formula)) in panel.fields.iter_mut().zip(stash.values) {
        field.texts = texts;
        field.formula = formula;
    }
    if let (Some(sketch), Some(field)) = (stash.sketch, panel.fields.get_mut(stash.field)) {
        field.set_value(&Json::from(sketch.0));
    }
    super::apply(s);
}
