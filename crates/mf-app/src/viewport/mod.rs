//! The 3-D viewport: navigation, picking and the rendered picture. It draws
//! only when the camera, the scene, the size or a setting has changed.

pub mod gpu;
mod input;
mod keys;
pub mod nav;
pub mod options;
mod overlay;
mod pixel;
pub mod select;
pub mod source;
mod subpick;
mod sync;
pub mod triad;
pub mod view;

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use egui::{PointerButton, Pos2, Rect, Sense, Ui, Vec2};
use mf_doc::NodeId;
use mf_render::{Bounds, Camera, FrameStats, RenderSettings};
pub use pixel::PixelRect;

use crate::layout::Ctx;
use crate::sketcher::Projector;
use crate::strings::tr;
use gpu::Gpu;
use nav::Navigator;
use source::SceneSource;
use sync::SceneSync;

pub trait ViewportHost {
    /// Draw into `rect`, the whole viewport area, and handle its input.
    fn ui(&mut self, ui: &mut Ui, rect: Rect, cx: &mut Ctx);

    /// True once the picture shows the current scene and nothing is moving.
    fn ready(&self) -> bool;

    /// What the last render did, if there is a graphics device.
    fn stats(&self) -> Option<FrameStats>;

    /// A PNG of the last picture, `width` pixels wide.
    fn capture(&self, width: u32) -> Option<Vec<u8>>;

    /// Pictures rendered so far.
    #[cfg(test)]
    fn renders(&self) -> u64;
}

/// What the picture was made from.
type FrameKey = (Camera, Option<u64>, u64, RenderSettings);

pub struct View3d {
    gpu: Option<Gpu>,
    sync: SceneSync,
    nav: Navigator,
    pointer: Option<Pos2>,
    /// The left button went down as part of a navigation chord.
    chorded: bool,
    frame: Option<FrameKey>,
    /// Pixel and render count of the last hover pick.
    hovered: Option<([u32; 2], u64)>,
    /// The part under the pointer.
    under: Option<u32>,
    /// What the last sub-element hover was picked for.
    sub_key: Option<subpick::Key>,
    renders: u64,
    ready: bool,
    /// No transitions and no hover highlight, for screenshots.
    still: bool,
}

impl View3d {
    /// `gpu` is `None` when there is no graphics device.
    pub fn new(gpu: Option<Gpu>, still: bool) -> Self {
        Self {
            gpu,
            sync: SceneSync::default(),
            nav: Navigator::default(),
            pointer: None,
            chorded: false,
            frame: None,
            hovered: None,
            under: None,
            sub_key: None,
            renders: 0,
            ready: false,
            still,
        }
    }

    pub fn attach(&mut self, gpu: Gpu) {
        self.gpu = Some(gpu);
        self.frame = None;
    }

    /// Render if the picture is out of date.
    fn draw(&mut self, settings: &RenderSettings, camera: &Camera) {
        let Some(gpu) = &mut self.gpu else { return };
        let key = (
            *camera,
            self.sync.revision(),
            self.sync.highlight_revision(),
            settings.clone(),
        );
        if self.frame.as_ref() == Some(&key) {
            return;
        }
        gpu.render(settings.clone(), &self.sync.scene, camera);
        self.frame = Some(key);
        self.renders += 1;
        log::debug!(
            "viewport render {}: {:.2} ms, {} draw calls",
            self.renders,
            gpu.stats().cpu_ms,
            gpu.stats().draw_calls
        );
    }

    /// The node of the solid under `pos`; reference planes are not solids.
    fn picked_solid(&self, at: PixelRect, pos: Pos2, cx: &Ctx) -> Option<NodeId> {
        let pick = self.gpu.as_ref()?.pick(at.pixel(pos))?;
        (pick & crate::doc::planes::PICK_BIT == 0)
            .then(|| cx.state.scene.node_of(pick))
            .flatten()
    }

    /// Find the part under the cursor.
    fn hover(&mut self, ui: &Ui, over: bool, at: PixelRect, enabled: bool) {
        let idle = self.nav.mode() == nav::Mode::Idle && !ui.input(|i| i.pointer.any_down());
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|_| over && enabled && !self.still);
        let target = match (pointer, idle) {
            (Some(pos), true) => {
                let key = (at.pixel(pos), self.renders);
                if self.hovered == Some(key) {
                    return;
                }
                self.hovered = Some(key);
                self.gpu.as_ref().and_then(|g| g.pick(key.0))
            }
            (Some(_), false) => return,
            (None, _) => {
                self.hovered = None;
                None
            }
        };
        self.under = target;
    }

    /// Pre-highlight what the pointer is on, in the view or in the tree.
    fn highlight(&mut self, cx: &mut Ctx) {
        let state = &mut *cx.state;
        let element = state.picks.hover.as_ref().map(|e| e.feature);
        // An element is shown by itself, not by lighting its whole part.
        let under = self.under.filter(|_| element.is_none());
        state.view_hover = element.or_else(|| under.and_then(|pick| state.scene.node_of(pick)));
        let tree: HashSet<NodeId> = state.tree.hovered.into_iter().collect();
        let mut picks: HashSet<u32> = state
            .scene
            .picks_of(&state.session, &tree)
            .into_iter()
            .collect();
        picks.extend(under);
        let part = state.view_hover.filter(|_| element.is_none());
        let nodes = tree.into_iter().chain(part).collect();
        state.scene.hover(&state.session, nodes);
        // Parts of which single elements are selected are not lit as a whole.
        let chosen: HashSet<NodeId> = state.picks.selected.iter().map(|e| e.feature).collect();
        let muted = state.scene.picks_of(&state.session, &chosen);
        self.sync.update(&state.scene);
        self.sync.set_muted(muted.into_iter().collect());
        self.sync.set_highlight(picks);
    }

    fn triad(&self, ui: &mut Ui, cx: &mut Ctx, viewport: Rect) {
        let look = *cx.look;
        let origin = triad::origin(&look, viewport);
        let reach = look.s.triad + look.s.triad_pick;
        let area = Rect::from_center_size(origin, Vec2::splat(2.0 * reach)).intersect(viewport);
        let camera = cx.state.view.camera;
        let response = ui.interact(area, ui.scope_id().with("triad"), Sense::CLICK);
        keys::axes(ui, cx, &camera, viewport);
        let axis = response
            .hover_pos()
            .and_then(|p| triad::hit(&camera, origin, look.s.triad, look.s.triad_pick, p));
        if let Some(axis) = axis {
            if response.clicked() {
                cx.invoke(triad::command(triad::snap(axis, &camera)));
            }
            let name = ["x", "y", "z"][axis];
            response.on_hover_text(crate::strings::tr_args("ui.triad.hint", &[("axis", name)]));
        }
        triad::draw(ui, &look, viewport, &camera);
    }
}

impl ViewportHost for View3d {
    fn ui(&mut self, ui: &mut Ui, rect: Rect, cx: &mut Ctx) {
        let look = *cx.look;
        let at = PixelRect::new(rect, ui.ctx().pixels_per_point());
        let response = ui.interact(
            rect,
            ui.scope_id().with("viewport"),
            Sense::click_and_drag(),
        );
        keys::view(ui, cx, &response);
        let settings = &cx.state.config.settings;
        let navigation = options::navigation(settings);
        let mut params = options::view_params(settings);
        let render = options::render_settings(settings, &look, at.size);
        let hover = settings
            .get_bool("view.hover_highlight")
            .unwrap_or_default();
        let overlay = settings.get_bool("view.stats_overlay").unwrap_or_default();
        let toggle = settings
            .get_str("select.toggle_modifier")
            .map(str::to_owned);
        if self.still {
            params.duration = 0.0;
        }
        let over = response.contains_pointer();

        self.sync.update(&cx.state.scene);
        let sketching = cx.state.sketch.is_some();
        cx.state.view.size = at.extent();
        let now = ui.input(|i| i.time);
        cx.state.view.pixels_per_point = ui.ctx().pixels_per_point();
        let covered = f64::from(cx.state.view.covered * cx.state.view.pixels_per_point);
        // Frame the reference planes too.
        let framed = self
            .sync
            .bounds()
            .into_iter()
            .chain(cx.state.scene.plane_bounds());
        cx.state
            .view
            .update(framed.reduce(Bounds::union), covered, &params, now);
        self.navigate(ui, over, at, &navigation, cx);
        let camera = cx.state.view.camera;
        self.draw(&render, &camera);
        self.hover(ui, over, at, hover && !sketching);
        self.hover_element(ui, over && hover, at, cx);
        self.highlight(cx);
        self.draw(&render, &camera);

        // The sketch is drawn and worked on over the picture.
        let projector = cx
            .state
            .sketch
            .as_ref()
            .map(|k| Projector::new(cx.state.view.camera, k.frame, at.rect));
        if let Some(projector) = &projector {
            let taken = self.chorded || self.nav.mode() != nav::Mode::Idle;
            crate::sketcher::pointer(ui, cx, &response, projector, taken);
        }
        if !sketching
            && response.clicked_by(PointerButton::Primary)
            && !self.chorded
            && let Some(pos) = response.interact_pointer_pos()
        {
            let held = ui.input(|i| i.modifiers);
            let adds = select::toggling(toggle.as_deref(), held);
            self.click(at, pos, adds, cx);
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, look.c.viewport_background);
        match self.gpu.as_ref().and_then(Gpu::texture) {
            Some(texture) => {
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                painter.image(texture, at.rect, uv, egui::Color32::WHITE);
            }
            None => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    tr("ui.viewport.unavailable"),
                    look.font(look.s.text),
                    look.c.text_dim,
                );
            }
        }
        if let Some(projector) = &projector {
            crate::sketcher::paint(&painter, cx, projector);
        } else {
            let view = crate::pick::View::new(cx.state.view.camera, at.rect);
            crate::pick::paint::show(&painter, cx.state, &look, &view);
        }
        self.triad(ui, cx, rect);
        if overlay && let Some(gpu) = &self.gpu {
            overlay::stats(
                ui,
                &look,
                rect,
                gpu.stats(),
                cx.state.frame_times,
                self.renders,
            );
        }
        if cx.state.view.animating() {
            ui.ctx().request_repaint();
        }
        self.ready = self.gpu.is_none()
            || (cx.state.view.settled() && self.sync.revision() == Some(cx.state.scene.revision()));
    }

    fn ready(&self) -> bool {
        self.ready
    }

    fn stats(&self) -> Option<FrameStats> {
        self.gpu.as_ref().map(Gpu::stats)
    }

    fn capture(&self, width: u32) -> Option<Vec<u8>> {
        self.gpu.as_ref()?.capture(width)
    }

    #[cfg(test)]
    fn renders(&self) -> u64 {
        self.renders
    }
}
