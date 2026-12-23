//! The Sketcher workbench. A [`Sketcher`] holds the view of one sketch node
//! and the tool in progress; everything drawn is read from the document and
//! every change is a `sketch.edit` command.

mod actions;
mod analysis;
mod annot;
mod build;
mod constrain;
mod draw;
mod edit;
mod extra;
mod fields;
mod geometric;
mod input;
mod interact;
mod keyboard;
mod measure;
mod model;
mod operate;
mod operate_offset;
mod plane;
mod planned;
mod select;
mod session;
pub(crate) mod snap;
mod strings;
#[cfg(test)]
pub(crate) mod testing;
mod tools;
mod typed;
mod windows;

use std::collections::BTreeSet;

use mf_cmd::Args;
use mf_doc::{MEMBER_PREFIX, NodeId};
use mf_feat::read_sketch;
use mf_math::{DVec2, Frame, Tol};
use mf_render::Camera;
use mf_session::DocId;
use mf_session::PLACE_PREFIX;
use mf_sketch::{ConstraintId, EntityId, Sketch};
use serde_json::Value;

use crate::doc::run::run;
use crate::state::AppState;
use crate::strings::{tr, tr_args};

pub use actions::{
    click, escape, finish, hover, remember, repeat, select_entities, set_tool, toggle_construction,
    toggle_tangent_arc,
};
pub use constrain::{answer as answer_offer, option as dimension_option, start as constraint_tool};
pub use draw::paint;
pub use edit::{choose, constrain, delete as delete_chosen, set_dimension, toggle_reference};
pub use fields::show as field_bar;
pub use geometric::Geo;
pub use input::viewport as pointer;
pub use interact::{arc_operation, nudge, operate};
pub use keyboard::{cycle, take_element};
pub use operate::Op;
pub use plane::Projector;
pub use session::{enter, exit, look_at_sketch, pick_face, start, sync};
pub use strings::register;
pub use tools::Tool;
pub use windows::{
    analysis_select, open_editor, show as windows, toggle_analysis, toggle_constraint_dialog,
};

use model::Model;
#[cfg(test)]
pub(crate) use model::State;
use select::Drag;
use snap::{Kinds, Snap};
use tools::{Active, Options};
use typed::Typed;

/// What to go back to on leaving.
struct Saved {
    camera: Camera,
    workbench: String,
}

pub struct Sketcher {
    pub node: NodeId,
    document: DocId,
    pub frame: Frame,
    pub model: Model,
    epoch: u64,
    saved: Saved,
    pub tool: Option<Active>,
    pub typed: Typed,
    /// New geometry is construction geometry.
    pub construction: bool,
    pub selection: BTreeSet<EntityId>,
    pub hover: Option<EntityId>,
    drag: Option<Drag>,
    /// The selection rectangle being dragged, in screen points.
    marquee: Option<(egui::Pos2, egui::Pos2)>,
    /// Where the next point of the tool would go.
    pub snap: Option<Snap>,
    /// Millimetres under one screen point.
    pub scale: f64,
    /// Where the pointer last was, in sketch coordinates.
    cursor: Option<DVec2>,
    /// Time of the last drag step in milliseconds.
    pub drag_ms: f64,
    pub extra: extra::Extra,
}

fn number(s: &AppState, id: &str) -> f64 {
    s.config.settings.get_float(id).unwrap_or_default()
}

pub fn tolerance(s: &AppState) -> Tol {
    s.session.active().map_or_else(Tol::default, |open| {
        let t = open.document().tolerance();
        Tol {
            linear: t.linear,
            angular: t.angular,
        }
    })
}

fn kinds_of(s: &AppState) -> Kinds {
    let on = |name: &str| s.flag(&format!("sketch.snap.{name}"));
    Kinds {
        grid: on("grid"),
        axes: on("axes"),
        point: on("point"),
        midpoint: on("midpoint"),
        centre: on("centre"),
        curve: on("curve"),
        intersection: on("intersection"),
        horizontal: on("horizontal"),
        vertical: on("vertical"),
        alignment: on("alignment"),
        parallel: on("parallel"),
        perpendicular: on("perpendicular"),
        tangent: on("tangent"),
    }
}

/// Distance between the grid points.
pub fn grid_step(s: &AppState) -> f64 {
    let graduations = s.config.settings.get_int("sketch.grid.graduations");
    number(s, "sketch.grid.spacing") / graduations.unwrap_or(1).max(1) as f64
}

fn options(s: &AppState, sketcher: &Sketcher) -> Options {
    Options {
        detect: s.flag("sketch.constraints_detected"),
        dimensions: s.flag("sketch.dimensions_typed"),
        construction: sketcher.construction,
        tol: tolerance(s),
    }
}

/// The arguments of a `sketch.edit`.
pub fn edit_args(node: NodeId, ops: Vec<Value>) -> Args {
    Args::from([
        ("node".to_owned(), Value::from(node.0)),
        ("ops".to_owned(), Value::from(ops)),
    ])
}

/// Runs the operations on the sketch being edited, as one undo step.
pub fn apply(s: &mut AppState, ops: Vec<Value>) -> Result<(), String> {
    let Some(node) = s.sketch.as_ref().map(|k| k.node) else {
        return Err(tr("sketch.error.not_editing"));
    };
    if ops.is_empty() {
        return Ok(());
    }
    run(s, "sketch.edit", &edit_args(node, ops)).map(drop)
}

/// What the document notes about the dimensions of a node.
fn noted(s: &AppState, node: NodeId) -> model::Notes {
    let mut notes = model::Notes::default();
    let Some(target) = s.session.active().and_then(|d| d.document().node(node)) else {
        return notes;
    };
    for (key, param) in target.params.iter() {
        let id = |prefix: &str| key.strip_prefix(prefix)?.parse().ok().map(ConstraintId);
        if let Some(c) = id(PLACE_PREFIX)
            && let mf_doc::Value::Vector([x, y, _]) = param.value
        {
            notes.places.insert(c, DVec2::new(x, y));
        }
        if let Some(c) = id(MEMBER_PREFIX)
            && let Some(text) = &param.expr
        {
            notes.formulas.insert(c, text.clone());
        }
    }
    notes
}

/// The document's sketch of a node.
fn stored(s: &AppState, node: NodeId) -> Option<Sketch> {
    let target = s.session.active()?.document().node(node)?;
    match target.params.value("sketch") {
        Some(value) => read_sketch(value)
            .map_err(|e| log::warn!("{}: {e}", target.name))
            .ok(),
        None => Some(Sketch::new()),
    }
}

/// The status line's name and freedom.
pub fn status(s: &AppState) -> Option<String> {
    let k = s.sketch.as_deref()?;
    let name = crate::doc::node_name(&s.session, k.node);
    let dof = k.model.dof.to_string();
    let mut text = tr_args("sketch.status", &[("name", &name), ("dof", &dof)]);
    if !k.model.responsible.is_empty() {
        let n = k.model.responsible.len().to_string();
        let clashing = tr_args("sketch.status.conflicting", &[("count", &n)]);
        text = format!("{text} \u{b7} {clashing}");
    }
    Some(text)
}
