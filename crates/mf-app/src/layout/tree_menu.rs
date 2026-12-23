//! The context menu of a row of the specification tree.

use egui::Ui;
use mf_cmd::Args;
use mf_session::TreeState;
use serde_json::Value;

use super::Ctx;
use super::tree::{Events, node_args};
use crate::a11y::node;
use crate::doc::tree::{Row, TreeView};
use crate::strings::tr;

pub(super) fn show(
    ui: &Ui,
    cx: &mut Ctx,
    tree: &TreeView,
    row: &Row,
    response: &egui::Response,
    editable: bool,
    events: &mut Events,
) {
    let data = row.node;
    let root = row.depth == 0;
    let document = cx.state.session.active().map(|d| d.document());
    let in_body = document.is_some_and(|d| {
        let parent = d.node(data.id).and_then(|n| n.parent);
        parent.is_some_and(|p| d.is_sequence(p))
    });
    let body = document.is_some_and(|d| d.is_sequence(data.id));
    let (position, size) = tree.place(data.id);
    node::context_menu(ui, &mut cx.state.focus, response, |ui, focus| {
        let mut choose = |ui: &mut Ui, key: &str| {
            let button = ui.button(tr(key));
            focus.menu_entry(&button);
            let chosen = button.clicked();
            if chosen {
                ui.close();
            }
            chosen
        };
        if editable && choose(ui, "ui.menu.edit") {
            events.commands.push(("feature.edit", node_args(data.id)));
        }
        if choose(ui, "ui.menu.rename") {
            events.rename = Some(data.id);
        }
        let mut entry = |ui: &mut Ui, key: &str, command: &'static str, args: Args| {
            if choose(ui, key) {
                events.commands.push((command, args));
            }
        };
        let visibility = if data.visible {
            "ui.menu.hide"
        } else {
            "ui.menu.show"
        };
        let mut args = node_args(data.id);
        args.insert("visible".to_owned(), Value::from(!data.visible));
        entry(ui, visibility, "node.set_visible", args);
        if in_body || body {
            let key = "ui.menu.define_in_work";
            entry(ui, key, "part.define_in_work", node_args(data.id));
        }
        if in_body {
            let moves = [
                (position > 1, "ui.menu.move_up", position.saturating_sub(2)),
                (position < size, "ui.menu.move_down", position),
            ];
            for (possible, key, index) in moves {
                if possible {
                    let mut args = node_args(data.id);
                    args.insert("index".to_owned(), Value::from(index));
                    entry(ui, key, "feature.reorder", args);
                }
            }
        }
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
