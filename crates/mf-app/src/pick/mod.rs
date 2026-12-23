//! Picking single faces, edges and vertices of solids: what is hovered, what
//! is selected, and the selection filter.
//!
//! Picking is a CPU ray cast and screen-distance test on a tessellation of
//! each solid under the pointer (the renderer's pick buffer only knows whole
//! parts). Solids are culled by their boxes first, and tessellations are kept
//! until the document changes.

mod cast;
mod model;
pub mod paint;

use mf_doc::NodeId;
use mf_session::DocId;
use mf_topo::name::SubShapeName;
use serde_json::{Value, json};

pub use cast::View;
pub use model::{Cache, Pickable, Placed, sketch_at};

use crate::state::AppState;
use crate::strings::{tr, tr_args};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubKind {
    Face,
    Edge,
    Vertex,
}

/// A face, edge or vertex of a solid, by its persistent name.
#[derive(Debug, Clone, PartialEq)]
pub struct SubElement {
    /// The body, or the solid outside a body, that is drawn.
    pub owner: NodeId,
    /// The feature whose solid a reference to this element names.
    pub solid: NodeId,
    /// The feature that made it.
    pub feature: NodeId,
    pub name: SubShapeName,
    /// A face that is flat.
    pub planar: bool,
}

impl SubElement {
    pub fn kind(&self) -> SubKind {
        match self.name {
            SubShapeName::Face(_) => SubKind::Face,
            SubShapeName::Edge(_) => SubKind::Edge,
            SubShapeName::Vertex(_) => SubKind::Vertex,
        }
    }

    /// The same element, whatever solid a reference would name today.
    pub fn same(&self, other: &SubElement) -> bool {
        self.owner == other.owner && self.name == other.name
    }

    /// The reference a command takes.
    pub fn reference(&self) -> Value {
        json!({ "node": self.solid.0, "name": self.name })
    }
}

/// Which elements a click may select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Filter {
    pub faces: bool,
    pub edges: bool,
    pub vertices: bool,
    pub features: bool,
}

impl Filter {
    pub const KEYS: [(&'static str, &'static str); 4] = [
        ("select.filter.faces", "pick.filter_faces"),
        ("select.filter.edges", "pick.filter_edges"),
        ("select.filter.vertices", "pick.filter_vertices"),
        ("select.filter.features", "pick.filter_features"),
    ];

    /// Whether a filter setting is one of faces, edges or vertices.
    pub fn is_sub_element(setting: &str) -> bool {
        Self::KEYS[..3].iter().any(|k| k.0 == setting)
    }

    pub fn of(state: &AppState) -> Self {
        let on = |i: usize| state.flag(Self::KEYS[i].0);
        Self {
            faces: on(0),
            edges: on(1),
            vertices: on(2),
            features: on(3),
        }
    }
}

/// Faces, edges and vertices are picked in parts only: in a product a click
/// takes the instance.
pub fn sub_elements_unavailable(state: &AppState) -> bool {
    let open = state.session.active();
    open.is_some_and(|d| d.document().kind() == mf_doc::DocKind::Product)
}

#[derive(Default)]
pub struct Picks {
    pub selected: Vec<SubElement>,
    pub hover: Option<SubElement>,
    /// The element reached with the keyboard, by its place in the list.
    pub cycle: Option<usize>,
    /// Milliseconds of the last pick under the pointer.
    pub last_pick_ms: f64,
    pub cache: Cache,
    /// The document and edit count that `placed` was made from.
    stamp: Option<(DocId, u64)>,
    placed: Vec<Placed>,
}

impl Picks {
    /// The solids on screen in a part.
    pub fn placed(state: &mut AppState) -> Vec<Placed> {
        let stamp = state.session.active().map(|d| (d.id(), state.epoch));
        if state.picks.stamp != stamp {
            state.picks.stamp = stamp;
            state.picks.placed = model::placed(&state.session, &state.scene);
            state.picks.cache.keep(&state.picks.placed);
        }
        state.picks.placed.clone()
    }
}

/// The element under a screen position, honouring `filter`.
pub fn at(
    state: &mut AppState,
    view: &View,
    pos: egui::Pos2,
    filter: Filter,
) -> Option<SubElement> {
    let started = std::time::Instant::now();
    let placed = Picks::placed(state);
    let radius = state.config.settings.get_float("view.pick.radius");
    let radius = radius.unwrap_or_default() as f32;
    let near: Vec<_> = placed
        .iter()
        .filter(|p| view.covers(p, pos, radius))
        .filter_map(|p| Some((p, state.picks.cache.get(p)?)))
        .collect();
    let found = cast::pick(view, pos, radius, filter, &near);
    state.picks.last_pick_ms = started.elapsed().as_secs_f64() * 1000.0;
    found.map(|f| with_feature(state, f))
}

/// Every element the filter allows, solid by solid, for the keyboard.
pub fn all(state: &mut AppState, filter: Filter) -> Vec<SubElement> {
    let placed = Picks::placed(state);
    let near: Vec<_> = placed
        .iter()
        .filter_map(|p| Some((p, state.picks.cache.get(p)?)))
        .collect();
    let found = cast::all(filter, &near);
    found.into_iter().map(|f| with_feature(state, f)).collect()
}

/// Replaces a generating feature that the tree does not have.
fn with_feature(state: &AppState, mut element: SubElement) -> SubElement {
    let known = |id: NodeId| {
        let open = state.session.active();
        open.is_some_and(|d| d.document().node(id).is_some())
    };
    if !known(element.feature) {
        element.feature = element.solid;
    }
    element
}

/// "Pad.1 / end face".
pub fn label(state: &AppState, element: &SubElement) -> String {
    let name = crate::doc::node_name(&state.session, element.feature);
    let faces = |list: &[mf_topo::name::FaceName]| {
        let parts: Vec<String> = list.iter().map(mf_feat::refs::face_role).collect();
        parts.join(", ")
    };
    let what = match &element.name {
        SubShapeName::Face(f) => mf_feat::refs::face_role(f),
        SubShapeName::Edge(e) => {
            let mut text = tr_args("pick.edge", &[("faces", &faces(&e.faces))]);
            if e.piece > 0 {
                text = format!("{text} {}", e.piece);
            }
            text
        }
        SubShapeName::Vertex(v) => {
            let mut text = tr_args("pick.vertex", &[("faces", &faces(&v.faces))]);
            if v.piece > 0 {
                text = format!("{text} {}", v.piece);
            }
            text
        }
    };
    format!("{name} / {what}")
}

/// Selects an element (or adds or removes it) and its feature in the tree.
pub fn select(state: &mut AppState, element: SubElement, toggle: bool) -> Result<(), String> {
    let mut nodes: Vec<u64> = match toggle {
        true => state.selection().iter().map(|n| n.0).collect(),
        false => Vec::new(),
    };
    let feature = element.feature.0;
    if !toggle {
        state.picks.selected.clear();
    }
    let held = state.picks.selected.iter().position(|e| e.same(&element));
    match held {
        Some(at) => {
            state.picks.selected.remove(at);
            if !state.picks.selected.iter().any(|e| e.feature.0 == feature) {
                nodes.retain(|&n| n != feature);
            }
        }
        None => {
            if !nodes.contains(&feature) {
                nodes.push(feature);
            }
            state.picks.selected.push(element.clone());
        }
    }
    state.tree.reveal = Some(element.feature);
    state.prompt = tr_args("pick.prompt.selected", &[("name", &label(state, &element))]);
    crate::commands::editing::select_nodes(state, &nodes)
}

/// Tessellates the drawn solids when the scene is rebuilt, so that the first
/// hover over them costs no more than the next.
pub fn warm(state: &mut AppState) {
    if state.sketch.is_some() {
        return;
    }
    for placed in Picks::placed(state) {
        state.picks.cache.get(&placed);
    }
}

/// Drops elements that no longer exist or whose feature is not selected.
pub fn prune(state: &mut AppState) {
    if state.picks.selected.is_empty() && state.picks.hover.is_none() {
        return;
    }
    let placed = Picks::placed(state);
    let selection = state.selection();
    let resolve = |picks: &mut Picks, element: &mut SubElement| {
        let Some(owner) = placed.iter().find(|p| p.owner == element.owner) else {
            return false;
        };
        let found = picks.cache.get(owner).is_some_and(|p| p.has(&element.name));
        element.solid = owner.solid;
        found
    };
    let mut selected = std::mem::take(&mut state.picks.selected);
    selected.retain_mut(|e| selection.contains(&e.feature) && resolve(&mut state.picks, e));
    state.picks.selected = selected;
    let hover = state.picks.hover.take();
    state.picks.hover = hover.filter(|e| resolve(&mut state.picks, &mut e.clone()));
}

/// Moves the keyboard highlight by `by` elements.
pub fn cycle(state: &mut AppState, by: isize) -> Result<(), String> {
    if state.sketch.is_some() {
        return crate::sketcher::cycle(state, by);
    }
    let elements = all(state, Filter::of(state));
    let count = isize::try_from(elements.len()).unwrap_or_default();
    if count == 0 {
        return Err(tr("pick.error.nothing"));
    }
    let from = state.picks.cycle.and_then(|i| isize::try_from(i).ok());
    let next = match from {
        Some(at) => (at + by).rem_euclid(count),
        None if by > 0 => 0,
        None => count - 1,
    };
    let next = usize::try_from(next).unwrap_or_default();
    state.picks.cycle = Some(next);
    state.picks.hover = elements.get(next).cloned();
    if let Some(element) = &state.picks.hover {
        state.prompt = tr_args("pick.prompt.hover", &[("name", &label(state, element))]);
    }
    Ok(())
}

/// The readable name of a `{node, name}` reference.
pub fn describe(state: &AppState, reference: &Value) -> String {
    let name = reference.get("name").cloned();
    let node = reference.get("node").and_then(Value::as_u64);
    let parsed = name.and_then(|n| serde_json::from_value::<SubShapeName>(n).ok());
    let (Some(name), Some(node)) = (parsed, node) else {
        return reference.to_string();
    };
    let feature = match &name {
        SubShapeName::Face(f) => f.origin.feature,
        SubShapeName::Edge(e) => e.faces[0].origin.feature.max(e.faces[1].origin.feature),
        SubShapeName::Vertex(v) => v.faces.iter().map(|f| f.origin.feature).max().unwrap_or(0),
    };
    let element = SubElement {
        owner: NodeId(node),
        solid: NodeId(node),
        feature: NodeId(feature),
        name,
        planar: false,
    };
    label(state, &with_feature(state, element))
}
