//! Clicks and menus on the rows of parameters and relations.

use egui::{Key, Ui};
use mf_cmd::Args;
use serde_json::Value;

use super::Ctx;
use super::tree::{Events, node_args};
use crate::a11y::node;
use crate::doc::tree::{Row, TreeView};
use crate::knowledge::Item;
use crate::strings::tr;

fn name_args(name: &str) -> Args {
    Args::from([("name".to_owned(), Value::from(name))])
}

/// What double-click and Enter do on a row.
fn open(item: Option<&Item>) -> Option<(&'static str, Args)> {
    match item {
        Some(Item::Parameter(name)) => Some(("knowledge.edit", name_args(name))),
        Some(Item::Relation {
            param, user: true, ..
        }) => Some(("knowledge.edit", name_args(param))),
        Some(Item::Relation { node, .. }) => Some(("feature.edit", node_args(*node))),
        Some(Item::Relations) => None,
        // The Parameters node itself.
        None => Some(("knowledge.new", Args::new())),
    }
}

pub(super) fn pointer(
    ui: &Ui,
    cx: &mut Ctx,
    tree: &TreeView,
    row: &Row,
    response: &egui::Response,
    events: &mut Events,
) {
    let id = row.node.id;
    let item = tree.item(id);
    let entered = response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if response.double_clicked() || entered {
        events.commands.extend(open(item));
    } else if response.clicked() || response.secondary_clicked() {
        if crate::knowledge::synthetic(id) {
            events.chosen = Some(Some(id));
            events.commands.push(("select.clear", Args::new()));
        } else {
            events.chosen = Some(None);
            let args = Args::from([("nodes".to_owned(), Value::from(vec![id.0]))]);
            events.commands.push(("select.set", args));
        }
    }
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
        match item {
            None => {
                if choose(ui, "tree.menu.new_parameter") {
                    events.commands.push(("knowledge.new", Args::new()));
                }
            }
            Some(Item::Relations) => {}
            Some(item) => {
                if choose(ui, "ui.menu.edit") {
                    events.commands.extend(open(Some(item)));
                }
                let key = match item {
                    Item::Parameter(_) => "ui.menu.delete",
                    _ => "tree.menu.clear_formula",
                };
                if choose(ui, key) {
                    events.chosen = Some(Some(id));
                    events.commands.push(("knowledge.delete", Args::new()));
                }
            }
        }
    });
}
