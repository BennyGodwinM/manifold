//! What custom widgets tell AccessKit, and keyboard context menus.

use egui::accesskit::{self, HasPopup, Live};
use egui::{
    AreaState, Context, Id, Key, LayerId, Modifiers, Order, Popup, Response, Role, SetOpenCommand,
    Ui, Vec2, WidgetInfo, vec2,
};

use super::Focus;
use crate::strings::tr_args;

/// Changes the node of a widget, if accessibility is on.
pub fn edit(response: &Response, change: impl FnOnce(&mut accesskit::Node)) {
    response.ctx.accesskit_node_builder(response.id, change);
}

/// Role, name and whether it can be used.
pub fn describe(response: &Response, role: Role, name: &str) {
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(role, enabled, name));
}

pub fn button(response: &Response, name: &str) {
    describe(response, Role::Button, name);
}

/// A tab of a tab row or a page list.
pub fn tab(response: &Response, selected: bool) {
    edit(response, |node| {
        node.set_role(Role::Tab);
        node.clear_toggled();
        node.set_selected(selected);
    });
}

/// A button that opens a menu.
pub fn opens_menu(response: &Response) {
    let open = Popup::menu(response).is_open();
    edit(response, |node| {
        node.set_has_popup(HasPopup::Menu);
        node.set_expanded(open);
    });
}

/// Text that a screen reader speaks when it changes.
pub fn announce(response: &Response) {
    edit(response, |node| node.set_live(Live::Polite));
}

/// The context menu of a widget, also opened by the Menu key or Shift+F10.
pub fn context_menu(
    ui: &Ui,
    focus: &mut Focus,
    response: &Response,
    content: impl FnOnce(&mut Ui, &mut Focus),
) {
    let asked = response.has_focus()
        && ui.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Menu) || i.consume_key(Modifiers::SHIFT, Key::F10)
        });
    let mut popup = Popup::context_menu(response);
    if asked {
        focus.keyboard_menu = Some(response.id);
        focus.enter_menu();
        popup = popup
            .open_memory(Some(SetOpenCommand::Bool(true)))
            .at_position(response.rect.left_bottom());
    } else if focus.keyboard_menu == Some(response.id) {
        popup = popup
            .open_memory(None)
            .at_position(response.rect.left_bottom());
    }
    popup.show(|ui| content(ui, focus));
}

/// Opens a button's menu on its first entry when the button was used by key.
pub fn menu_button(focus: &mut Focus, response: &Response) {
    opens_menu(response);
    if response.clicked() && !response.clicked_by(egui::PointerButton::Primary) {
        focus.enter_menu();
    }
}

/// The title bar of a movable window, which egui leaves unnamed. With the
/// keyboard on it the arrows move the window.
pub fn title_bar(ctx: &Context, focus: &mut Focus, window: Id, title: &str, step: f32) {
    let id = window.with("__title_click");
    if !ctx.has_accesskit_node(id) {
        return;
    }
    let name = tr_args("ui.a11y.move_window", &[("name", title)]);
    ctx.accesskit_node_builder(id, |node| {
        node.set_role(Role::TitleBar);
        node.set_label(name);
    });
    focus.movable(id);
    if !ctx.memory(|m| m.has_focus(id)) {
        return;
    }
    let mut by = Vec2::ZERO;
    for (key, direction) in [
        (Key::ArrowLeft, vec2(-1.0, 0.0)),
        (Key::ArrowRight, vec2(1.0, 0.0)),
        (Key::ArrowUp, vec2(0.0, -1.0)),
        (Key::ArrowDown, vec2(0.0, 1.0)),
    ] {
        by += direction * super::plain(ctx, key) as f32 * step;
    }
    if by != Vec2::ZERO
        && let Some(mut state) = AreaState::load(ctx, window)
        && let Some(position) = &mut state.pivot_pos
    {
        *position += by;
        ctx.memory_mut(|m| {
            m.areas_mut()
                .set_state(LayerId::new(Order::Middle, window), state)
        });
    }
}
