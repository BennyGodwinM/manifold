//! The viewport and its triad by keyboard and for assistive technology.

use egui::accesskit::Action;
use egui::{Key, Rect, Response, Role, Sense, Ui, Vec2};
use mf_render::Camera;

use super::triad;
use crate::a11y::{self, Region, node};
use crate::layout::Ctx;
use crate::strings::{tr, tr_args};

/// Keys that act on the view while the viewport has the keyboard.
const KEYS: [(Key, &str); 9] = [
    (Key::ArrowLeft, "view.rotate_left"),
    (Key::ArrowRight, "view.rotate_right"),
    (Key::ArrowUp, "view.rotate_up"),
    (Key::ArrowDown, "view.rotate_down"),
    (Key::Plus, "view.zoom_in"),
    (Key::Equals, "view.zoom_in"),
    (Key::Minus, "view.zoom_out"),
    (Key::Home, "view.fit_all"),
    (Key::Enter, "pick.choose"),
];

pub fn view(ui: &Ui, cx: &mut Ctx, response: &Response) {
    let selected = cx.state.selection().len().to_string();
    let selected = tr_args("ui.status.selected", &[("count", &selected)]);
    node::describe(response, Role::Image, &tr("ui.viewport.name"));
    node::edit(response, |n| {
        n.set_value(selected);
        n.set_description(tr("ui.a11y.viewport_keys"));
    });
    cx.state.focus.region(Region::Viewport, response.id);
    cx.state.focus.entry(Region::Viewport, response.id);
    // Enter also selects what `]` highlighted while nothing has the keyboard.
    let highlighted = cx.state.picks.cycle.is_some() && ui.memory(|m| m.focused()).is_none();
    if response.has_focus() || highlighted {
        if cx.state.sketch.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, Key::Enter))
        {
            cx.invoke("pick.choose_add");
        }
        for (key, command) in KEYS {
            // The Sketcher has its own use for these.
            if cx.state.sketch.is_some() && command.starts_with("pick.") {
                continue;
            }
            for _ in 0..a11y::plain(ui.ctx(), key) {
                cx.invoke(command);
            }
        }
    }
}

/// One focusable button on the tip of each axis. The pointer uses the area
/// around the whole triad instead.
pub fn axes(ui: &Ui, cx: &mut Ctx, camera: &Camera, viewport: Rect) {
    let look = *cx.look;
    let origin = triad::origin(&look, viewport);
    for (axis, (direction, _)) in triad::axes(camera).into_iter().enumerate() {
        let tip = origin + direction * look.s.triad;
        let area = Rect::from_center_size(tip, Vec2::splat(2.0 * look.s.triad_pick));
        let id = ui.scope_id().with(("triad_axis", axis));
        let response = ui.interact(area, id, Sense::focusable_noninteractive());
        let name = ["x", "y", "z"][axis];
        node::button(&response, &tr_args("ui.triad.hint", &[("axis", name)]));
        node::edit(&response, |n| n.add_action(Action::Click));
        cx.state.focus.region(Region::Viewport, response.id);
        let pressed = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        let asked = ui.input(|i| i.has_accesskit_action_request(id, Action::Click));
        if pressed || asked {
            cx.invoke(triad::command(triad::snap(axis, camera)));
        }
    }
}
