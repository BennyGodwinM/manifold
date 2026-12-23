//! Sub-element hovering and clicking in the view.

use egui::{Pos2, Ui};
use mf_cmd::Args;
use serde_json::Value;

use super::{PixelRect, View3d, nav, select};
use crate::commands::pick::element_args;
use crate::layout::Ctx;
use crate::pick::{self, Filter, SubElement, SubKind};
use crate::sketcher::Projector;
use mf_math::Frame;

/// What a pointer position was picked for.
pub(super) type Key = ([u32; 2], u64, u64);

/// The filter in force: a support has to be a face.
fn filter(cx: &Ctx) -> Filter {
    let mut filter = Filter::of(cx.state);
    if cx.state.sketch_pick {
        (filter.faces, filter.edges, filter.vertices) = (true, false, false);
    }
    filter
}

impl View3d {
    /// The element under the pointer, unless the keyboard chose one.
    pub(super) fn hover_element(&mut self, ui: &Ui, over: bool, at: PixelRect, cx: &mut Ctx) {
        if self.still {
            return;
        }
        let idle = self.nav.mode() == nav::Mode::Idle && !ui.input(|i| i.pointer.any_down());
        let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|_| over);
        let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        if cx.state.picks.cycle.is_some() {
            if !(moved && pointer.is_some()) {
                return;
            }
            cx.state.picks.cycle = None;
            // The line about the keys no longer holds.
            cx.state.prompt = crate::strings::tr("ui.prompt.idle");
            self.sub_key = None;
        }
        let Some(pos) = pointer.filter(|_| cx.state.sketch.is_none()) else {
            self.sub_key = None;
            cx.state.picks.hover = None;
            return;
        };
        if !idle {
            return;
        }
        let key = (at.pixel(pos), self.renders, cx.state.epoch);
        if self.sub_key == Some(key) {
            return;
        }
        self.sub_key = Some(key);
        let view = pick::View::new(cx.state.view.camera, at.rect);
        let filter = filter(cx);
        cx.state.picks.hover = pick::at(cx.state, &view, pos, filter);
        log::debug!("sub-element pick: {:.2} ms", cx.state.picks.last_pick_ms);
    }

    /// Handles a click on an element or a sketch; false leaves it to the
    /// whole-part selection.
    pub(super) fn click_element(
        &mut self,
        at: PixelRect,
        pos: Pos2,
        toggle: bool,
        cx: &mut Ctx,
    ) -> bool {
        let view = pick::View::new(cx.state.view.camera, at.rect);
        let filter = filter(cx);
        let element = pick::at(cx.state, &view, pos, filter);
        let radius = cx.state.config.settings.get_float("view.pick.radius");
        let radius = radius.unwrap_or_default() as f32;
        // Sketch curves lie over faces but under edges and vertices.
        let over_face = element.as_ref().is_none_or(|e| e.kind() == SubKind::Face);
        if over_face
            && filter.features
            && !cx.state.sketch_pick
            && let Some(sketch) =
                pick::sketch_at(&cx.state.session, &cx.state.scene, &view, pos, radius)
        {
            let id = if cx.state.panel.is_some() {
                "panel.pick_node"
            } else {
                "pick.node"
            };
            let args = Args::from([
                ("node".to_owned(), Value::from(sketch.0)),
                ("toggle".to_owned(), Value::from(toggle)),
            ]);
            cx.queue.push((id.to_owned(), args));
            return true;
        }
        let Some(element) = element else {
            return false;
        };
        queue(element, toggle, cx);
        true
    }
}

fn queue(element: SubElement, toggle: bool, cx: &mut Ctx) {
    if cx.state.panel.is_some() {
        cx.queue
            .push(("panel.pick".to_owned(), element_args(&element, false)));
    } else if cx.state.sketch_pick {
        if element.planar {
            let args = Args::from([("support".to_owned(), element.reference())]);
            cx.queue.push(("part.sketch".to_owned(), args));
        } else {
            cx.state
                .notify_error(crate::strings::tr("pick.error.not_flat"));
        }
    } else {
        cx.queue
            .push(("pick.select".to_owned(), element_args(&element, toggle)));
    }
}

impl View3d {
    /// A click on the view outside the Sketcher.
    pub(super) fn click(&mut self, at: PixelRect, pos: Pos2, adds: bool, cx: &mut Ctx) {
        if self.click_element(at, pos, adds, cx) {
            return;
        }
        if cx.state.sketch_pick {
            if let Some(node) = self.picked_solid(at, pos, cx) {
                let ray = Projector::new(cx.state.view.camera, Frame::world(), at.rect).ray(pos);
                if let Err(e) = crate::sketcher::pick_face(cx.state, node, ray) {
                    cx.state.notify_error(e);
                }
            }
            return;
        }
        // A click that found no element ends the selection of elements.
        if !adds && cx.state.panel.is_none() {
            cx.state.picks.selected.clear();
        }
        let Some(gpu) = &self.gpu else { return };
        let pick = gpu.pick(at.pixel(pos));
        if cx.state.panel.is_some() {
            if let Some(node) = pick.and_then(|p| cx.state.scene.node_of(p)) {
                let args = mf_cmd::Args::from([("node".to_owned(), node.0.into())]);
                cx.queue.push(("panel.pick_node".to_owned(), args));
            }
            return;
        }
        let mut call = select::click(gpu, at.pixel(pos), adds);
        // With features filtered out, only planes are left to click.
        if !cx.state.flag("select.filter.features")
            && pick.is_some_and(|p| p & crate::doc::planes::PICK_BIT == 0)
        {
            call.1.insert("id".to_owned(), 0.into());
        }
        cx.queue.push(call);
    }
}
