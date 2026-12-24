//! The name table and parsed formulas of a document, kept up to date from
//! the changes made to it rather than rebuilt.

mod maintain;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use mf_diag::msg::Msg;
use mf_expr::Expr;

use super::names::Form;
use super::{FormulaHost, MEMBER_NAME_PREFIX, MEMBER_PREFIX, param_type};
use crate::document::Document;
use crate::node::NodeId;
use crate::value::{Param, Value};

/// Something done to the document that the index has to hear about.
#[derive(Debug, Clone)]
pub(crate) enum Touch {
    /// A parameter was set or removed.
    Param(NodeId, String),
    /// A node was added, removed, renamed or moved.
    Tree(NodeId),
}

#[derive(Clone)]
pub(super) struct Formula {
    text: String,
    pub parsed: Arc<Result<Expr, Msg>>,
    /// Written names to what they stand for.
    pub refs: HashMap<String, Form>,
    /// Why it cannot be evaluated at all.
    pub broken: Option<Msg>,
}

/// One thing a formula can name.
#[derive(Clone)]
pub(super) struct Item {
    pub node: NodeId,
    /// Parameter name (for a member, the parameter that would drive it).
    pub key: String,
    /// Leaf names, the stable one first.
    pub leaves: Vec<String>,
    /// A user parameter, which messages call by its name alone.
    pub bare: bool,
    pub member: bool,
    /// The value of a member in the data of its node.
    pub held: Option<Value>,
    /// The parameter as last seen.
    seen: Option<Param>,
    pub formula: Option<Formula>,
}

#[derive(Clone, Default)]
struct Entry {
    path: Vec<String>,
    slots: HashMap<String, usize>,
}

/// What one round of changes did to the index.
#[derive(Default)]
struct Batch {
    /// Names that now stand for something else.
    names: HashSet<String>,
    /// Formulas with new text.
    fresh: BTreeSet<usize>,
}

/// The references a formula had before the changes moved them.
pub(crate) type Rebound = Vec<(usize, HashMap<String, Form>)>;

/// The parts of an item that come from outside its parameter.
struct Shape {
    leaves: Vec<String>,
    held: Option<Value>,
}

#[derive(Clone, Default)]
pub(crate) struct Index {
    items: Vec<Option<Item>>,
    free: Vec<usize>,
    nodes: HashMap<NodeId, Entry>,
    by_name: HashMap<String, Vec<Form>>,
    /// Formulas writing each name, whether or not it stands for anything.
    mentions: HashMap<String, BTreeSet<usize>>,
    /// Formulas using each item.
    users: HashMap<usize, BTreeSet<usize>>,
    /// Formulas to solve again.
    pub(super) pending: BTreeSet<usize>,
    /// Parameters whose error no longer applies.
    pub(super) cleared: Vec<(NodeId, String)>,
    /// Items now called something else, under the key their error has. One
    /// is solved again only if it has an error, to word it afresh.
    pub(super) relabelled: Vec<(NodeId, String, usize)>,
}

impl Index {
    pub(super) fn item(&self, at: usize) -> Option<&Item> {
        self.items.get(at)?.as_ref()
    }

    pub(super) fn forms(&self, name: &str) -> &[Form] {
        self.by_name.get(name).map_or(&[], Vec::as_slice)
    }

    pub(super) fn path(&self, node: NodeId) -> &[String] {
        self.nodes.get(&node).map_or(&[], |e| &e.path)
    }

    pub(super) fn find(&self, node: NodeId, key: &str) -> Option<usize> {
        self.nodes.get(&node)?.slots.get(key).copied()
    }

    /// The slots of the items of a node.
    pub(super) fn slots(&self, node: NodeId) -> impl Iterator<Item = usize> + '_ {
        self.nodes
            .get(&node)
            .into_iter()
            .flat_map(|e| e.slots.values().copied())
    }

    pub(super) fn users(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        self.users.get(&at).into_iter().flatten().copied()
    }

    /// An index of the whole document, with every formula to be solved.
    pub(super) fn build(doc: &Document, host: Option<&dyn FormulaHost>) -> Self {
        let mut index = Self::default();
        let mut batch = Batch::default();
        for node in doc.nodes() {
            index.node(doc, host, node, &mut batch);
        }
        index.rebind(batch, &mut Vec::new());
        index
    }

    /// Takes in the changes and says which formulas now read differently.
    pub(super) fn update(
        &mut self,
        doc: &Document,
        host: Option<&dyn FormulaHost>,
        log: Vec<Touch>,
    ) -> Rebound {
        let mut trees = BTreeSet::new();
        let mut hosted = BTreeSet::new();
        let mut params = Vec::new();
        for touch in log {
            match touch {
                Touch::Tree(id) => {
                    trees.insert(id);
                }
                Touch::Param(id, name) => {
                    let held = doc
                        .node(id)
                        .is_some_and(|n| host.is_some_and(|h| h.hosts(&n.kind)));
                    if held {
                        hosted.insert(id);
                    } else {
                        params.push((id, name));
                    }
                }
            }
        }
        let mut batch = Batch::default();
        let mut done = HashSet::new();
        for id in trees {
            if doc.node(id).is_none() {
                self.drop_node(id, &mut batch);
                continue;
            }
            // Paths below a renamed or moved node change with it.
            let mut stack = vec![id];
            while let Some(x) = stack.pop() {
                if let Some(node) = doc.node(x)
                    && done.insert(x)
                {
                    self.node(doc, host, node, &mut batch);
                    stack.extend(node.children.iter().copied());
                }
            }
        }
        for id in hosted {
            if !done.contains(&id)
                && let Some(node) = doc.node(id)
            {
                self.node(doc, host, node, &mut batch);
            }
        }
        for (id, name) in params {
            if let Some(node) = doc.node(id)
                && !done.contains(&id)
            {
                self.param(doc, node, &name, &mut batch);
            }
        }
        let mut rebound = Vec::new();
        self.rebind(batch, &mut rebound);
        rebound
    }

    /// Follows a parameter that is about to be found under another name.
    pub(super) fn rekey(&mut self, node: NodeId, old: &str, new: &str) {
        let Some(entry) = self.nodes.get_mut(&node) else {
            return;
        };
        let Some(at) = entry.slots.remove(old) else {
            return;
        };
        entry.slots.insert(new.to_owned(), at);
        if let Some(Some(item)) = self.items.get_mut(at) {
            item.key = new.to_owned();
            self.relabelled.push((node, old.to_owned(), at));
        }
    }
}

/// The names a parameter can be written by; `None` if formulas cannot see it.
fn leaves_of(name: &str, param: &Param) -> Option<Vec<String>> {
    if name.starts_with(MEMBER_NAME_PREFIX) || param_type(&param.value).is_none() {
        return None;
    }
    // A driving parameter whose quantity is gone cannot be named.
    Some(if name.starts_with(MEMBER_PREFIX) {
        Vec::new()
    } else {
        vec![name.to_owned()]
    })
}
