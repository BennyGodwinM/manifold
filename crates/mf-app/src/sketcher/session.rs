//! Entering and leaving the Sketcher, keeping it in step with the document,
//! and choosing the support of a new sketch.

use std::collections::BTreeSet;

use glam::{DMat3, DQuat};
use mf_cmd::Args;
use mf_doc::NodeId;
use mf_feat::{SKETCH, kinds};
use mf_math::{DVec2, DVec3, Frame};
use mf_render::Camera;
use mf_sketch::EntityId;
use serde_json::{Value, json};

use super::extra::Mode;
use super::model::Model;
use super::model::ORIGIN;
use super::typed::Typed;
use super::{Saved, Sketcher, noted, number, stored, tolerance};
use crate::defaults::SKETCHER;
use crate::doc::run::run;
use crate::state::AppState;
use crate::strings::{tr, tr_args};
use mf_sketch::ConstraintId;

/// How far round-off may put a point from where it was, relative to its
/// distance from the origin of the sketch.
const SAME_PLACE: f64 = 1e-6;

fn frame_of(s: &mut AppState, node: NodeId) -> Result<Frame, String> {
    let args = Args::from([("node".to_owned(), Value::from(node.0))]);
    let report = s
        .session
        .execute("sketch.frame", &args)
        .map_err(|e| e.to_string())?;
    let vector = |name: &str| {
        serde_json::from_value::<[f64; 3]>(report.data["frame"][name].clone())
            .map(DVec3::from_array)
            .map_err(|e| e.to_string())
    };
    Frame::from_origin_zx(
        vector("origin")?,
        vector("normal")?,
        vector("x")?,
        &tolerance(s),
    )
    .map_err(|e| e.to_string())
}

/// A camera looking straight down on the sketch plane, framing what is in the
/// sketch.
fn facing(s: &AppState, frame: &Frame, model: &Model) -> Camera {
    let mut camera = s.view.camera;
    camera.orientation = DQuat::from_mat3(&DMat3::from_cols(frame.x, frame.y, frame.z)).normalize();
    let size = s.view.size.max(DVec2::splat(1.0));
    let aspect = size.x / size.y;
    let points = model.curves.iter().flat_map(|c| c.line.iter().copied());
    let points = points.chain(model.points.iter().map(|p| p.1));
    let bounds = points.fold(None, |b: Option<(DVec2, DVec2)>, p| {
        Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
    });
    // The part of the view that the action bar leaves clear, in pixels.
    let covered = f64::from(s.view.covered * s.view.pixels_per_point.max(1.0));
    let covered = covered.min(size.y / 2.0);
    let clear = size.y - covered;
    let mut height = number(s, "sketch.view_height");
    let mut middle = DVec2::ZERO;
    if let Some((lo, hi)) = bounds {
        let extent = (hi - lo) * camera.fit_margin.max(1.0) * 1.35;
        middle = (lo + hi) / 2.0;
        let needed = (extent.y * size.y / clear).max(extent.x / aspect);
        if needed > 0.0 {
            height = needed;
        }
    }
    // The middle of the sketch goes to the middle of the clear part.
    middle.y -= height * covered / size.y / 2.0;
    let target = frame.origin + frame.x * middle.x + frame.y * middle.y;
    camera.distance = (height / (2.0 * (camera.fov_y / 2.0).tan()))
        .clamp(camera.min_distance, camera.max_distance);
    camera.pivot = target;
    camera.eye = target + frame.z * camera.distance;
    camera
}

fn transition(s: &AppState) -> f64 {
    number(s, "sketch.animation_ms") / 1000.0
}

/// Turns the view to the sketch plane, framing the sketch.
pub fn look_at_sketch(s: &mut AppState) -> bool {
    let Some(k) = &s.sketch else { return false };
    let camera = facing(s, &k.frame, &k.model);
    let duration = transition(s);
    s.view.goto(camera, duration);
    true
}

/// Opens an existing sketch for drawing.
pub fn enter(s: &mut AppState, node: NodeId) -> Result<(), String> {
    if s.sketch.as_ref().is_some_and(|k| k.node == node) {
        return Ok(());
    }
    exit(s);
    s.picks.cycle = None;
    crate::panel::cancel(s);
    let found = s
        .session
        .active()
        .map(|d| (d.id(), d.document().node(node).map(|n| n.kind.clone())));
    let Some((document, Some(kind))) = found else {
        return Err(tr("ui.error.select_first"));
    };
    if kind != SKETCH {
        return Err(tr("sketch.error.not_a_sketch"));
    }
    run(s, "doc.design_mode", &Args::new())?;
    let frame = frame_of(s, node)?;
    let sketch = stored(s, node).ok_or_else(|| tr("sketch.error.unreadable"))?;
    let model = Model::new(sketch, noted(s, node), &tolerance(s));
    let saved = Saved {
        camera: s.view.camera,
        workbench: s.workbench.clone(),
    };
    if !s.flag("sketch.keep_view") {
        let camera = facing(s, &frame, &model);
        let duration = transition(s);
        s.view.goto(camera, duration);
    }
    s.sketch_pick = false;
    s.sketch = Some(Box::new(Sketcher {
        node,
        document,
        frame,
        scale: number(s, "sketch.view_height") / s.view.size.y.max(1.0),
        model,
        epoch: s.epoch,
        saved,
        tool: None,
        typed: Typed::default(),
        construction: false,
        selection: BTreeSet::new(),
        hover: None,
        drag: None,
        marquee: None,
        snap: None,
        drag_ms: 0.0,
        cursor: None,
        extra: Default::default(),
    }));
    s.workbench = SKETCHER.to_owned();
    s.sections.insert(SKETCHER.to_owned(), "sketch".to_owned());
    s.scene
        .set_sketching(Some(node), s.flag("sketch.show_planes"));
    let name = crate::doc::node_name(&s.session, node);
    s.prompt = tr_args("sketch.prompt.entered", &[("name", &name)]);
    s.refresh();
    Ok(())
}

/// Puts the view and tools back as they were.
fn leave(s: &mut AppState, k: &Sketcher, restore: bool) {
    s.scene.set_sketching(None, true);
    if s.workbench == SKETCHER {
        s.workbench.clone_from(&k.saved.workbench);
    }
    if restore && !s.flag("sketch.keep_view") {
        let duration = transition(s);
        s.view.goto(k.saved.camera, duration);
    }
}

/// Exit Workbench.
pub fn exit(s: &mut AppState) {
    s.sketch_pick = false;
    s.picks.cycle = None;
    let Some(k) = s.sketch.take() else { return };
    leave(s, &k, true);
    let name = crate::doc::node_name(&s.session, k.node);
    s.prompt = tr_args("sketch.prompt.left", &[("name", &name)]);
    s.refresh();
}

/// Keeps the Sketcher in step with the document; leaves it when the sketch or
/// its document is gone.
pub fn sync(s: &mut AppState) {
    if s.sketch_pick
        && let Some(plane) = selected_of(s, kinds::PLANE)
    {
        s.sketch_pick = false;
        if let Err(e) = create(s, Value::from(plane.0)) {
            s.notify_error(e);
        }
    }
    let Some(mut k) = s.sketch.take() else { return };
    let open = s.session.active().map(|d| d.id());
    let same_document = open == Some(k.document);
    let present = same_document
        && s.session
            .active()
            .is_some_and(|d| d.document().node(k.node).is_some());
    if !present || s.workbench != SKETCHER {
        leave(s, &k, same_document);
        return;
    }
    if k.epoch != s.epoch {
        k.epoch = s.epoch;
        match stored(s, k.node) {
            Some(sketch) => {
                let notes = noted(s, k.node);
                if sketch != k.model.sketch || notes != k.model.notes {
                    k.model = Model::new(sketch, notes, &tolerance(s));
                    k.drag = None;
                }
            }
            None => log::warn!("the sketch cannot be read"),
        }
        match frame_of(s, k.node) {
            Ok(frame) => k.frame = frame,
            Err(e) => log::warn!("sketch plane: {e}"),
        }
        k.prune();
    }
    s.sketch = Some(k);
}

impl Sketcher {
    /// Forgets what refers to geometry that is no longer there, after an undo
    /// for instance.
    fn prune(&mut self) {
        let model = &self.model;
        let exists = |id: &EntityId| {
            model.sketch.entity(*id).is_ok() || *id == ORIGIN && model.origin.is_none()
        };
        self.selection.retain(exists);
        self.hover = self.hover.filter(exists);
        let held = |id: &ConstraintId| model.sketch.constraint(*id).is_ok();
        self.extra.chosen.retain(held);
        self.extra.hover_constraint = self.extra.hover_constraint.filter(held);
        self.extra.editor = self.extra.editor.take().filter(|e| held(&e.id));
        self.extra.label_drag = None;
        match &mut self.extra.mode {
            Some(Mode::Constrain(t)) if !t.picks.iter().all(exists) => t.picks.clear(),
            Some(Mode::Operate(o))
                if !(o.set.iter().all(exists) && o.picks.iter().all(|p| exists(&p.0))) =>
            {
                o.reset();
            }
            _ => {}
        }
        if let Some(tool) = &mut self.tool {
            let broken = tool.chain.is_some_and(|c| {
                model.point(c.point) != Some(c.at) && {
                    model
                        .point(c.point)
                        .is_none_or(|p| p.distance(c.at) > model_slack(c.at))
                } || !exists(&c.curve)
            });
            if broken {
                tool.reset();
            }
        }
    }
}

/// How far a solve may move a point that a profile still continues from.
fn model_slack(at: DVec2) -> f64 {
    SAME_PLACE * at.length().max(1.0)
}

/// The one selected node, if it is of this kind.
fn selected_of(s: &AppState, kind: &str) -> Option<NodeId> {
    let [only] = s.selection()[..] else {
        return None;
    };
    let node = s.session.active()?.document().node(only)?;
    (node.kind == kind).then_some(only)
}

/// Creates a sketch on a support and enters it.
pub fn create(s: &mut AppState, support: Value) -> Result<(), String> {
    exit(s);
    let args = Args::from([("support".to_owned(), support)]);
    let report = run(s, "sketch.create", &args)?;
    let node = report.node.ok_or_else(|| tr("sketch.error.unreadable"))?;
    enter(s, node)
}

/// The Sketch command: edits the selected sketch, sketches on the selected
/// plane, or asks for a plane or planar face.
pub fn start(s: &mut AppState, args: &Args) -> Result<(), String> {
    let part = s
        .session
        .active()
        .is_some_and(|d| d.document().kind() == mf_doc::DocKind::Part);
    if !part {
        return Err(tr("ui.error.need_part"));
    }
    if let Some(support) = args.get("support") {
        return create(s, support.clone());
    }
    if let Some(sketch) = selected_of(s, SKETCH) {
        return enter(s, sketch);
    }
    if let Some(plane) = selected_of(s, kinds::PLANE) {
        return create(s, Value::from(plane.0));
    }
    // A selected flat face supports the new sketch.
    if let [face] = &s.picks.selected[..]
        && face.planar
        && face.kind() == crate::pick::SubKind::Face
    {
        let reference = face.reference();
        return create(s, reference);
    }
    exit(s);
    s.sketch_pick = true;
    s.prompt = tr("sketch.prompt.pick_support");
    Ok(())
}

/// While asking for a support: the planar face of `node` that the ray hits.
pub fn pick_face(s: &mut AppState, node: NodeId, ray: (DVec3, DVec3)) -> Result<(), String> {
    let args = Args::from([
        ("node".to_owned(), Value::from(node.0)),
        ("origin".to_owned(), json!(ray.0.to_array())),
        ("direction".to_owned(), json!(ray.1.to_array())),
    ]);
    let report = s
        .session
        .execute("sketch.support_at", &args)
        .map_err(|e| e.to_string())?;
    s.sketch_pick = false;
    create(s, report.data["support"].clone())
}
