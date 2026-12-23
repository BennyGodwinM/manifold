//! The specification tree, drawn over the viewport without a panel behind it.
//! Only the rows in view are laid out, so large products stay quick.

use egui::{Align2, Id, Key, Pos2, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2};
use mf_cmd::Args;
use mf_doc::NodeId;
use mf_session::TreeState;
use serde_json::{Value, json};

use super::Ctx;
use super::tree_keys;
use crate::doc::tree::{Row, TreeView, failed, scroll_to};
use crate::icons;
use crate::strings::tr;
use crate::theme::Look;

/// What the pointer did to the rows.
#[derive(Default)]
struct Events {
    commands: Vec<(&'static str, Args)>,
    toggle: Option<NodeId>,
    rename: Option<NodeId>,
    hovered: Option<NodeId>,
    /// Text of the rename field, and whether editing ended.
    typed: Option<(String, bool)>,
}

fn node_args(node: NodeId) -> Args {
    Args::from([("node".to_owned(), Value::from(node.0))])
}

fn select_args(nodes: &[NodeId]) -> Args {
    let ids: Vec<u64> = nodes.iter().map(|n| n.0).collect();
    Args::from([("nodes".to_owned(), json!(ids))])
}

pub fn show(ui: &mut Ui, cx: &mut Ctx, viewport: Rect, action_bar: Option<Rect>) {
    let look = *cx.look;
    let mut area = viewport.shrink(look.s.margin);
    area.set_width(area.width().min(look.s.tree_width));
    if let Some(bar) = action_bar
        && bar.left() < area.right()
    {
        area.max.y = area.max.y.min(bar.top() - look.s.margin);
    }
    tree_keys::pressed(ui.ctx(), cx);
    let selection = cx.state.selection();
    let reveal = cx.state.tree.reveal.take();
    if let Some(node) = reveal {
        cx.state.tree.open_to(node);
    }
    let mut events = Events::default();
    // The rows borrow the tree while the rest of the state is in use.
    let mut tree = std::mem::take(&mut cx.state.tree);
    let builder = UiBuilder::new().max_rect(area).id_salt("spec_tree");
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut scroll = ScrollArea::both().id_salt("spec_tree_scroll");
        let at = reveal.and_then(|n| tree.row_of(n));
        let to = at.and_then(|i| scroll_to(tree.scroll, area.height(), look.s.tree_row, i));
        if let Some(offset) = to {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let shown = scroll.show_rows(ui, look.s.tree_row, tree.row_count(), |ui, range| {
            for row in range.filter_map(|i| tree.row(i)) {
                draw_row(ui, cx, &tree, &row, &selection, &mut events);
            }
        });
        tree.scroll = shown.state.clamped_offset().y;
    });
    cx.state.tree = tree;
    apply(cx, events);
}

fn apply(cx: &mut Ctx, events: Events) {
    if let Some(node) = events.toggle {
        cx.state.tree.toggle(node);
    }
    if let Some((text, done)) = events.typed
        && let Some((node, held)) = &mut cx.state.tree.renaming
    {
        let node = *node;
        *held = text.clone();
        cx.state.tree.rename_focused = true;
        if done {
            cx.state.tree.renaming = None;
            let old = cx.state.tree.node(node).map(|n| n.label.clone());
            let text = text.trim();
            if !text.is_empty() && old.is_some_and(|o| o != text) {
                let mut args = node_args(node);
                args.insert("name".to_owned(), Value::from(text));
                cx.queue.push(("feature.rename".to_owned(), args));
            }
        }
    }
    if let Some(node) = events.rename {
        cx.state.tree.begin_rename(node);
    }
    cx.state.tree.hovered = events.hovered;
    for (id, args) in events.commands {
        cx.queue.push((id.to_owned(), args));
    }
}

/// Vertical and horizontal strokes joining a row to its ancestors.
fn connectors(ui: &Ui, look: &Look, row: &Row, rect: Rect) {
    let line = Stroke::new(look.s.line, look.c.text_dim.gamma_multiply(0.5));
    let y = rect.center().y;
    for (level, &continues) in row.lines.iter().enumerate() {
        let x = rect.left() + level as f32 * look.s.tree_indent + look.s.tree_row / 2.0;
        let own = level + 1 == row.depth;
        let bottom = if continues { rect.bottom() } else { y };
        if continues || own {
            ui.painter()
                .line_segment([Pos2::new(x, rect.top()), Pos2::new(x, bottom)], line);
        }
        if own {
            let end = Pos2::new(x + look.s.tree_indent / 2.0, y);
            ui.painter().line_segment([Pos2::new(x, y), end], line);
        }
    }
}

fn draw_row(
    ui: &mut Ui,
    cx: &mut Ctx,
    tree: &TreeView,
    row: &Row,
    selection: &[NodeId],
    events: &mut Events,
) {
    let look = *cx.look;
    let s = look.s;
    let data = row.node;
    let suppressed = data.state == TreeState::Suppressed;
    let dim = look.c.text_dim.gamma_multiply(0.7);
    let ink = if data.visible && !suppressed {
        look.c.text
    } else {
        dim
    };
    let galley = ui
        .painter()
        .layout_no_wrap(data.label.clone(), look.font(s.text), ink);
    let indent = row.depth as f32 * s.tree_indent;
    let renaming = tree
        .renaming
        .as_ref()
        .filter(|r| r.0 == data.id)
        .map(|r| r.1.clone());
    let fixed = indent + 2.0 * s.tree_row + 2.0 * s.gap;
    let text_width = if renaming.is_some() {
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
    connectors(ui, &look, row, rect);

    if row.has_children {
        let response = ui.interact(
            toggle,
            Id::unique(("tree_toggle", data.id.0)),
            Sense::click(),
        );
        let name = if row.open {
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
            events.toggle = Some(data.id);
        }
    }

    let response = ui.interact(label, tree_keys::row_id(data.id), Sense::click());
    let selected = selection.contains(&data.id);
    if selected {
        ui.painter()
            .rect_filled(label, look.radius(), look.c.selection);
    } else if response.hovered() || cx.state.view_hover == Some(data.id) {
        ui.painter().rect_filled(label, look.radius(), look.c.hover);
    }
    if response.hovered() {
        events.hovered = Some(data.id);
    }
    let line = if data.visible && !suppressed {
        look.c.icon
    } else {
        dim
    };
    icons::draw(
        ui.painter(),
        icon,
        &data.icon,
        line,
        look.c.accent,
        s.icon_stroke,
    );
    if failed(data) {
        let at = icon.right_bottom();
        ui.painter().circle_filled(at, s.gap * 0.8, look.c.error);
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            "!",
            look.font(s.gap * 1.7),
            look.c.background,
        );
    }

    if let Some(mut text) = renaming {
        let field = Rect::from_min_size(
            Pos2::new(text_left, rect.top()),
            Vec2::new(text_width, s.tree_row),
        );
        let edit = ui.put(field, TextEdit::singleline(&mut text));
        if !tree.rename_focused {
            edit.request_focus();
            events.typed = Some((text, false));
        } else {
            let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
            if cancelled {
                text = data.label.clone();
            }
            events.typed = Some((text, edit.lost_focus()));
        }
    } else {
        let at = Pos2::new(text_left, y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, ink);
        pointer(ui, cx, row, &response, selection, events);
    }
    let name = data.label.clone();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, name.clone()));
    if let Some(message) = &data.message {
        response.on_hover_text(message);
    }
}

fn pointer(
    ui: &Ui,
    cx: &Ctx,
    row: &Row,
    response: &egui::Response,
    selection: &[NodeId],
    events: &mut Events,
) {
    let data = row.node;
    let editable = cx
        .state
        .session
        .features()
        .schema(&data.kind)
        .is_some_and(|schema| !schema.params.is_empty());
    if response.double_clicked() {
        if editable {
            events.commands.push(("feature.edit", node_args(data.id)));
        } else {
            events.rename = Some(data.id);
        }
    } else if response.clicked() {
        let additive = ui.input(|i| i.modifiers.command || i.modifiers.shift);
        let mut nodes = if additive {
            selection.to_vec()
        } else {
            Vec::new()
        };
        match nodes.iter().position(|&n| n == data.id) {
            Some(at) => drop(nodes.remove(at)),
            None => nodes.push(data.id),
        }
        events.commands.push(("select.set", select_args(&nodes)));
    } else if response.secondary_clicked() && !selection.contains(&data.id) {
        events
            .commands
            .push(("select.set", select_args(&[data.id])));
    }
    let root = row.depth == 0;
    response.context_menu(|ui| {
        let mut entry = |ui: &mut Ui, key: &str, command: &'static str, args: Args| {
            if ui.button(tr(key)).clicked() {
                events.commands.push((command, args));
                ui.close();
            }
        };
        if editable {
            entry(ui, "ui.menu.edit", "feature.edit", node_args(data.id));
        }
        if ui.button(tr("ui.menu.rename")).clicked() {
            events.rename = Some(data.id);
            ui.close();
        }
        let visibility = if data.visible {
            "ui.menu.hide"
        } else {
            "ui.menu.show"
        };
        let mut args = node_args(data.id);
        args.insert("visible".to_owned(), Value::from(!data.visible));
        entry(ui, visibility, "node.set_visible", args);
        if !root {
            let suppressed = data.state == TreeState::Suppressed;
            let mut args = node_args(data.id);
            args.insert("suppressed".to_owned(), Value::from(!suppressed));
            let key = if suppressed {
                "ui.menu.activate"
            } else {
                "ui.menu.suppress"
            };
            entry(ui, key, "feature.suppress", args);
            entry(ui, "ui.menu.delete", "feature.delete", Args::new());
        }
        let key = "ui.menu.properties";
        entry(ui, key, "measure.mass_properties", node_args(data.id));
    });
}
