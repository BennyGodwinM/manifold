//! The specification tree, drawn over the viewport without a panel behind it.

use egui::{Align2, Id, Key, Pos2, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2};
use mf_cmd::Args;
use serde_json::Value;

use super::Ctx;
use crate::icons;
use crate::tree_model::TreeNode;

#[derive(Default)]
pub struct TreeState {
    /// Node being renamed and the text so far.
    renaming: Option<(u64, String)>,
    focus_requested: bool,
}

pub fn show(
    ui: &mut Ui,
    cx: &mut Ctx,
    state: &mut TreeState,
    viewport: Rect,
    action_bar: Option<Rect>,
) {
    let look = *cx.look;
    let mut area = viewport.shrink(look.s.margin);
    area.set_width(area.width().min(look.s.tree_width));
    if let Some(bar) = action_bar
        && bar.left() < area.right()
    {
        area.max.y = area.max.y.min(bar.top() - look.s.margin);
    }
    let builder = UiBuilder::new().max_rect(area).id_salt("spec_tree");
    ui.scope_builder(builder, |ui| {
        ScrollArea::both()
            .id_salt("spec_tree_scroll")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for root in cx.state.tree.roots() {
                    node(ui, cx, state, root, 0);
                }
            });
    });
}

fn node(ui: &mut Ui, cx: &mut Ctx, state: &mut TreeState, id: u64, depth: u8) {
    let Some(data) = cx.state.tree.node(id).cloned() else {
        return;
    };
    let expanded = cx.state.tree.is_expanded(id);
    let joint = row(ui, cx, state, &data, depth);
    if !expanded {
        return;
    }
    let look = *cx.look;
    let line = Stroke::new(look.s.line, look.c.text_dim.gamma_multiply(0.5));
    let mut last = joint.y;
    for &child in &data.children {
        let y = ui.cursor().top() + look.s.tree_row / 2.0;
        let end = Pos2::new(joint.x + look.s.tree_indent / 2.0, y);
        ui.painter()
            .line_segment([Pos2::new(joint.x, y), end], line);
        last = y;
        // Depth is limited so that a cyclic model cannot overflow the stack.
        if depth < u8::MAX {
            node(ui, cx, state, child, depth + 1);
        }
    }
    if !data.children.is_empty() {
        let top = Pos2::new(joint.x, joint.y + look.s.tree_row / 2.0);
        ui.painter()
            .line_segment([top, Pos2::new(joint.x, last)], line);
    }
}

/// Draw one row; returns the point the children's connector hangs from.
fn row(ui: &mut Ui, cx: &mut Ctx, state: &mut TreeState, data: &TreeNode, depth: u8) -> Pos2 {
    let look = *cx.look;
    let s = look.s;
    let ink = if data.visible {
        look.c.text
    } else {
        look.c.text_dim.gamma_multiply(0.7)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(data.label.clone(), look.font(s.text), ink);
    let indent = f32::from(depth) * s.tree_indent;
    let renaming = state.renaming.as_ref().is_some_and(|r| r.0 == data.id);
    let fixed = indent + 2.0 * s.tree_row + 2.0 * s.gap;
    let text_width = if renaming {
        (s.tree_width - fixed - s.tree_row).max(s.tree_row)
    } else {
        galley.size().x
    };
    let width = fixed + text_width + s.tree_row;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, s.tree_row), Sense::hover());
    let y = rect.center().y;
    let cell = |x: f32, size: f32| {
        Rect::from_center_size(Pos2::new(x + s.tree_row / 2.0, y), Vec2::splat(size))
    };
    let toggle = cell(rect.left() + indent, s.tree_row * 0.7);
    let icon = cell(rect.left() + indent + s.tree_row, s.icon * 0.85);
    let text_left = rect.left() + fixed;
    let label = Rect::from_min_max(
        Pos2::new(icon.left() - s.gap / 2.0, rect.top()),
        Pos2::new(text_left + text_width + s.gap, rect.bottom()),
    );

    if !data.children.is_empty() {
        let response = ui.interact(toggle, Id::unique(("tree_toggle", data.id)), Sense::click());
        let expanded = cx.state.tree.is_expanded(data.id);
        let name = if expanded {
            "chevron_down"
        } else {
            "chevron_right"
        };
        let color = if response.hovered() {
            look.c.accent
        } else {
            look.c.text_dim
        };
        icons::draw(
            ui.painter(),
            toggle,
            name,
            color,
            look.c.accent,
            s.icon_stroke,
        );
        if response.clicked() {
            cx.state.tree.set_expanded(data.id, !expanded);
        }
    }

    let response = ui.interact(label, Id::unique(("tree_row", data.id)), Sense::click());
    if cx.state.tree.is_selected(data.id) {
        ui.painter()
            .rect_filled(label, look.radius(), look.c.selection);
    } else if response.hovered() {
        ui.painter().rect_filled(label, look.radius(), look.c.hover);
    }
    let line = if data.visible {
        look.c.icon
    } else {
        look.c.text_dim.gamma_multiply(0.7)
    };
    icons::draw(
        ui.painter(),
        icon,
        data.icon,
        line,
        look.c.accent,
        s.icon_stroke,
    );
    if data.error {
        let at = icon.right_bottom();
        ui.painter().circle_filled(at, s.gap * 0.7, look.c.error);
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            "!",
            look.font(s.gap * 1.6),
            look.c.background,
        );
    }

    if renaming {
        let field = Rect::from_min_size(
            Pos2::new(text_left, rect.top()),
            Vec2::new(text_width, s.tree_row),
        );
        rename(ui, cx, state, field);
    } else {
        let at = Pos2::new(text_left, y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, ink);
        if response.double_clicked() {
            state.renaming = Some((data.id, data.label.clone()));
            state.focus_requested = false;
        } else if response.clicked() {
            let additive = ui.input(|i| i.modifiers.command || i.modifiers.shift);
            cx.state.tree.select(data.id, additive);
        }
    }
    let name = data.label.clone();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, name.clone()));
    Pos2::new(toggle.center().x, y)
}

fn rename(ui: &mut Ui, cx: &mut Ctx, state: &mut TreeState, field: Rect) {
    let Some((id, text)) = &mut state.renaming else {
        return;
    };
    let id = *id;
    let response = ui.put(field, TextEdit::singleline(text));
    if !state.focus_requested {
        response.request_focus();
        state.focus_requested = true;
        return;
    }
    if response.lost_focus() {
        if !ui.input(|i| i.key_pressed(Key::Escape)) && !text.trim().is_empty() {
            let args = Args::from([
                ("id".to_owned(), Value::from(id)),
                ("name".to_owned(), Value::from(text.clone())),
            ]);
            cx.queue.push(("tree.rename".to_owned(), args));
        }
        state.renaming = None;
    }
}
