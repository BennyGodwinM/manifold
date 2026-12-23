//! Pointer events that move the camera.

use egui::{Event, PointerButton, Pos2, Ui};
use glam::{DVec2, DVec3};

use super::nav::{self, Button, NavSettings, PivotRule};
use super::source::SceneSource;
use super::{PixelRect, View3d};
use crate::layout::Ctx;

impl View3d {
    /// Apply this frame's pointer events to the camera.
    pub(super) fn navigate(
        &mut self,
        ui: &Ui,
        over: bool,
        at: PixelRect,
        s: &NavSettings,
        cx: &mut Ctx,
    ) {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                Event::PointerMoved(pos) => {
                    let last = self.pointer.replace(pos);
                    let delta = last.map_or(DVec2::ZERO, |l| at.local(pos) - at.local(l));
                    if let Some(motion) = self.nav.drag(delta, at.extent(), s) {
                        cx.state.view.cancel_transition();
                        nav::apply(&mut cx.state.view.camera, motion, at.extent());
                    }
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    self.pointer = Some(pos);
                    let button = match button {
                        PointerButton::Primary => Button::Left,
                        PointerButton::Middle => Button::Middle,
                        PointerButton::Secondary => Button::Right,
                        _ => continue,
                    };
                    if pressed && !over {
                        continue;
                    }
                    if pressed && button == Button::Left {
                        self.chorded = self.nav.chording();
                    }
                    if self.nav.button(button, pressed, s.preset) {
                        cx.state.view.cancel_transition();
                        cx.state.view.camera.pivot = self.pivot(at, pos, s.pivot, cx);
                    }
                }
                Event::MouseWheel { unit, delta, .. } if over => {
                    let notches = match unit {
                        egui::MouseWheelUnit::Point => f64::from(delta.y) / s.wheel_points,
                        _ => f64::from(delta.y),
                    };
                    let cursor = self.pointer.map_or(at.extent() / 2.0, |p| at.local(p));
                    if notches != 0.0 {
                        cx.state.view.cancel_transition();
                        let motion = nav::wheel(notches, cursor, s);
                        nav::apply(&mut cx.state.view.camera, motion, at.extent());
                    }
                }
                Event::WindowFocused(false) => self.nav.release_all(),
                _ => {}
            }
        }
    }

    fn pivot(&self, at: PixelRect, pos: Pos2, rule: PivotRule, cx: &Ctx) -> DVec3 {
        let camera = &cx.state.view.camera;
        match rule {
            PivotRule::Screen => camera.target(),
            PivotRule::Model => self.sync.bounds().map_or(camera.target(), |b| b.center()),
            PivotRule::Cursor => {
                let ray = camera.ray_through_pixel(at.local(pos), at.extent());
                let hit = self.gpu.as_ref().and_then(|g| g.pick(at.pixel(pos)));
                let source: &dyn SceneSource = &cx.state.scene;
                let centre = hit.and_then(|id| {
                    let instance = source.instances().iter().find(|i| i.pick_id == id)?;
                    let shape = source.shapes().iter().find(|s| s.key == instance.shape)?;
                    Some(shape.bounds.transformed(&instance.transform).center())
                });
                // The point of the ray nearest to the part's middle.
                centre.map_or(camera.target(), |c| {
                    ray.origin + ray.direction * (c - ray.origin).dot(ray.direction)
                })
            }
        }
    }
}
