//! Parameters and relations: their rows in the tree and the commands on them.

pub mod dialog;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use mf_cmd::Args;
use mf_doc::Units;
use mf_doc::{NodeId, PARAMETERS_KIND};
use mf_feat::UnitKind;
use mf_session::{Session, TreeNode, TreeState};
use serde_json::Value;

use crate::doc::units::{show, symbol};

pub const PARAMETER_ROW: &str = "knowledge.parameter";
pub const RELATION_ROW: &str = "knowledge.relation";
pub const RELATIONS_ROW: &str = "knowledge.relations";

/// Marks the ids of rows that stand for no node of the document.
const SYNTHETIC: u64 = 1 << 62;

pub fn synthetic(id: NodeId) -> bool {
    id.0 & SYNTHETIC != 0
}

/// What a row that is no node stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Parameter(String),
    Relation {
        node: NodeId,
        param: String,
        /// Set when it drives a user parameter.
        user: bool,
    },
    Relations,
}

fn id_of(key: impl Hash) -> NodeId {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    NodeId(SYNTHETIC | (hasher.finish() >> 2))
}

fn row(id: NodeId, kind: &str, label: String, icon: &str) -> TreeNode {
    TreeNode {
        id,
        kind: kind.to_owned(),
        label,
        icon: icon.to_owned(),
        state: TreeState::Ok,
        message: None,
        visible: true,
        selected: false,
        active: true,
        in_work: false,
        children: Vec::new(),
    }
}

fn query(session: &mut Session, command: &str) -> Vec<Value> {
    let report = session.execute(command, &Args::new());
    let list = report.ok().and_then(|r| r.data.as_array().cloned());
    list.unwrap_or_default()
}

fn text<'a>(entry: &'a Value, key: &str) -> &'a str {
    entry[key].as_str().unwrap_or_default()
}

fn failed(node: &mut TreeNode, entry: &Value) {
    if let Some(error) = entry["error"].as_str() {
        node.state = TreeState::Error;
        node.message = Some(error.to_owned());
    }
}

fn with_unit(units: Units, kind: UnitKind, value: f64) -> String {
    format!("{} {}", show(units, kind, value), symbol(units, kind))
}

/// Adds the parameters below their node and a Relations node below the root.
pub fn augment(
    session: &mut Session,
    root: &mut TreeNode,
    (parameters, relations): (bool, bool),
    units: Units,
) -> HashMap<NodeId, Item> {
    let mut items = HashMap::new();
    let set = root.children.iter_mut().find(|c| c.kind == PARAMETERS_KIND);
    let set_id = set.as_ref().map(|s| s.id);
    if !parameters {
        root.children.retain(|c| c.kind != PARAMETERS_KIND);
    } else if let Some(set) = set {
        for entry in query(session, "param.list") {
            let name = text(&entry, "name");
            let value = entry["value"].as_f64();
            let shown = match (text(&entry, "type"), value) {
                ("length", Some(v)) => with_unit(units, UnitKind::Length, v),
                ("angle", Some(v)) => with_unit(units, UnitKind::Angle, v),
                _ => text(&entry, "display").to_owned(),
            };
            // A driven parameter shows its formula in the row, and the value
            // on hover, so that neither is cut off.
            let formula = entry["formula"].as_str();
            let label = format!("{name} = {}", formula.unwrap_or(&shown));
            let id = id_of(("parameter", name));
            let mut node = row(id, PARAMETER_ROW, label, "parameter");
            node.message = formula.map(|_| format!("{name} = {shown}"));
            failed(&mut node, &entry);
            items.insert(id, Item::Parameter(name.to_owned()));
            set.children.push(node);
        }
    }
    if !relations {
        return items;
    }
    let listed = query(session, "relations.list");
    if listed.is_empty() {
        return items;
    }
    let id = id_of("relations");
    let title = crate::strings::tr("tree.relations");
    let mut group = row(id, RELATIONS_ROW, title, "relations");
    items.insert(id, Item::Relations);
    for entry in listed {
        let node = NodeId(entry["node"].as_u64().unwrap_or_default());
        let param = text(&entry, "param");
        let user = Some(node) == set_id;
        let owner = if user {
            param.to_owned()
        } else {
            // The owner is a path from the body; the feature and value do.
            let path: Vec<&str> = text(&entry, "owner").rsplit('\\').take(2).collect();
            path.into_iter().rev().collect::<Vec<_>>().join("\\")
        };
        let label = format!("{owner} = {}", text(&entry, "formula"));
        let id = id_of(("relation", node.0, param));
        let mut line = row(id, RELATION_ROW, label, "formula");
        failed(&mut line, &entry);
        let param = param.to_owned();
        items.insert(id, Item::Relation { node, param, user });
        group.children.push(line);
    }
    root.children.push(group);
    items
}
