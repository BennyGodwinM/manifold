//! Bringing the items of the index up to date.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mf_diag::msg;
use mf_expr::{Options, parse};

use super::{Batch, Formula, Index, Item, Rebound, Shape, leaves_of};
use crate::document::Document;
use crate::formula::names::{Form, Missing, join, path_of};
use crate::formula::{FormulaHost, MEMBER_PREFIX, PARAMETERS_KIND};
use crate::node::{Node, NodeId};

impl Index {
    /// Brings every item of one node up to date.
    pub(super) fn node(
        &mut self,
        doc: &Document,
        host: Option<&dyn FormulaHost>,
        node: &Node,
        batch: &mut Batch,
    ) {
        let members = match host {
            Some(h) if h.hosts(&node.kind) => h.members(node),
            _ => Vec::new(),
        };
        let mut shapes: Vec<(String, Shape)> = Vec::new();
        let mut held = HashSet::new();
        for member in members {
            held.insert(member.key.clone());
            let shape = Shape {
                leaves: member.names,
                held: Some(member.value),
            };
            shapes.push((member.key, shape));
        }
        for (name, param) in node.params.iter() {
            if !held.contains(name)
                && let Some(leaves) = leaves_of(name, param)
            {
                shapes.push((name.to_owned(), Shape { leaves, held: None }));
            }
        }
        let path = path_of(doc, node);
        let moved = self.nodes.get(&node.id).is_some_and(|e| e.path != path);
        let kept: HashSet<&str> = shapes.iter().map(|(k, _)| k.as_str()).collect();
        let gone: Vec<String> = self.nodes.get(&node.id).map_or_else(Vec::new, |e| {
            e.slots
                .keys()
                .filter(|k| !kept.contains(k.as_str()))
                .cloned()
                .collect()
        });
        for key in gone {
            self.remove(node.id, &key, batch);
        }
        if shapes.is_empty() {
            self.nodes.remove(&node.id);
            return;
        }
        // Old names go while the old path is still known.
        if moved {
            let slots: Vec<usize> = self.slots(node.id).collect();
            for at in slots {
                self.unname(at, batch);
                if let Some(Some(item)) = self.items.get_mut(at) {
                    item.leaves.clear();
                }
            }
        }
        self.nodes.entry(node.id).or_default().path = path;
        for (key, shape) in shapes {
            self.place(node, &key, shape, batch);
        }
    }

    /// Brings one parameter of a node without members up to date.
    pub(super) fn param(&mut self, doc: &Document, node: &Node, name: &str, batch: &mut Batch) {
        let shape = node
            .params
            .get(name)
            .and_then(|p| leaves_of(name, p))
            .map(|leaves| Shape { leaves, held: None });
        let Some(shape) = shape else {
            self.remove(node.id, name, batch);
            return;
        };
        if !self.nodes.contains_key(&node.id) {
            let path = path_of(doc, node);
            self.nodes.entry(node.id).or_default().path = path;
        }
        self.place(node, name, shape, batch);
    }

    pub(super) fn place(&mut self, node: &Node, key: &str, shape: Shape, batch: &mut Batch) {
        let bare = node.kind == PARAMETERS_KIND;
        let found = self.find(node.id, key);
        let at = match found {
            Some(at) => at,
            None => {
                let at = self.free.pop().unwrap_or_else(|| {
                    self.items.push(None);
                    self.items.len() - 1
                });
                self.items[at] = Some(Item {
                    node: node.id,
                    key: key.to_owned(),
                    leaves: Vec::new(),
                    bare,
                    member: key.starts_with(MEMBER_PREFIX),
                    held: None,
                    seen: None,
                    formula: None,
                });
                self.nodes
                    .entry(node.id)
                    .or_default()
                    .slots
                    .insert(key.to_owned(), at);
                self.pending.insert(at);
                at
            }
        };
        let param = node.params.get(key);
        let Some(item) = self.items[at].as_mut() else {
            return;
        };
        // A renamed parameter still carries its old leaf.
        let renamed = item.leaves != shape.leaves || item.bare != bare;
        if item.held != shape.held || item.seen.as_ref() != param {
            item.held = shape.held;
            item.seen = param.cloned();
            self.pending.insert(at);
        }
        if renamed {
            if found.is_some() {
                self.relabelled.push((node.id, key.to_owned(), at));
            }
            self.unname(at, batch);
            if let Some(item) = self.items[at].as_mut() {
                item.leaves = shape.leaves;
                item.bare = bare;
            }
            self.add_names(at, batch);
        }
        self.text(at, param.and_then(|p| p.expr.as_deref()), batch);
    }

    /// Every name of an item, as stored in the table.
    pub(super) fn names(&self, at: usize) -> Vec<(String, Form)> {
        let Some(item) = self.item(at) else {
            return Vec::new();
        };
        let path = self.path(item.node);
        let shortest = usize::from(!item.bare).min(path.len());
        let mut out = Vec::new();
        for (leaf, name) in item.leaves.iter().enumerate() {
            for depth in shortest..=path.len() {
                let form = Form {
                    item: at,
                    depth,
                    leaf,
                };
                out.push((join(path, depth, name), form));
            }
        }
        out
    }

    pub(super) fn add_names(&mut self, at: usize, batch: &mut Batch) {
        for (name, form) in self.names(at) {
            batch.names.insert(name.clone());
            self.by_name.entry(name).or_default().push(form);
        }
    }

    pub(super) fn unname(&mut self, at: usize, batch: &mut Batch) {
        for (name, _) in self.names(at) {
            if let Some(forms) = self.by_name.get_mut(&name) {
                forms.retain(|f| f.item != at);
                if forms.is_empty() {
                    self.by_name.remove(&name);
                }
            }
            batch.names.insert(name);
        }
    }

    /// Takes the formula text of an item, parsing it only if it changed.
    pub(super) fn text(&mut self, at: usize, text: Option<&str>, batch: &mut Batch) {
        let Some(Some(item)) = self.items.get(at) else {
            return;
        };
        if item.formula.as_ref().map(|f| f.text.as_str()) == text {
            return;
        }
        let options = Options::default();
        let parsed = text.map(|t| {
            let parsed = parse(t, &options).map_err(|e| e.msg());
            (t.to_owned(), Arc::new(parsed))
        });
        self.unbind(at);
        let Some(Some(item)) = self.items.get_mut(at) else {
            return;
        };
        match parsed {
            Some((text, parsed)) => {
                if let Ok(expr) = parsed.as_ref() {
                    for name in expr.references() {
                        self.mentions.entry(name).or_default().insert(at);
                    }
                }
                item.formula = Some(Formula {
                    text,
                    parsed,
                    refs: HashMap::new(),
                    broken: None,
                });
                batch.fresh.insert(at);
            }
            None => {
                if item.formula.take().is_some() {
                    self.cleared.push((item.node, item.key.clone()));
                }
            }
        }
    }

    /// Forgets what the formula of an item refers to.
    pub(super) fn unbind(&mut self, at: usize) {
        let Some(Some(item)) = self.items.get_mut(at) else {
            return;
        };
        let Some(formula) = &mut item.formula else {
            return;
        };
        for form in std::mem::take(&mut formula.refs).into_values() {
            if let Some(users) = self.users.get_mut(&form.item) {
                users.remove(&at);
            }
        }
        if let Ok(expr) = formula.parsed.as_ref() {
            for name in expr.references() {
                if let Some(mentioned) = self.mentions.get_mut(&name) {
                    mentioned.remove(&at);
                    if mentioned.is_empty() {
                        self.mentions.remove(&name);
                    }
                }
            }
        }
    }

    pub(super) fn remove(&mut self, node: NodeId, key: &str, batch: &mut Batch) {
        let Some(at) = self.find(node, key) else {
            return;
        };
        self.unname(at, batch);
        self.unbind(at);
        if let Some(entry) = self.nodes.get_mut(&node) {
            entry.slots.remove(key);
        }
        self.items[at] = None;
        self.free.push(at);
        self.pending.remove(&at);
        self.cleared.push((node, key.to_owned()));
    }

    pub(super) fn drop_node(&mut self, node: NodeId, batch: &mut Batch) {
        let keys: Vec<String> = self
            .nodes
            .get(&node)
            .map_or_else(Vec::new, |e| e.slots.keys().cloned().collect());
        for key in keys {
            self.remove(node, &key, batch);
        }
        self.nodes.remove(&node);
    }

    /// Resolves again the formulas that write a changed name.
    pub(super) fn rebind(&mut self, batch: Batch, rebound: &mut Rebound) {
        let mut todo = batch.fresh.clone();
        for name in &batch.names {
            todo.extend(self.mentions.get(name).into_iter().flatten().copied());
        }
        for at in todo {
            let Some(formula) = self.item(at).and_then(|i| i.formula.as_ref()) else {
                continue;
            };
            let mut refs = HashMap::new();
            let mut broken = None;
            if let Ok(expr) = formula.parsed.as_ref() {
                for name in expr.references() {
                    match self.resolve(&name) {
                        Ok(form) => {
                            refs.insert(name, form);
                        }
                        Err(why) => {
                            broken.get_or_insert_with(|| match why {
                                Missing::Unknown => {
                                    msg!("doc.formula.unknown_parameter", name = &name)
                                }
                                Missing::Ambiguous => {
                                    msg!("doc.formula.ambiguous_name", name = &name)
                                }
                            });
                        }
                    }
                }
            }
            if refs == formula.refs && broken == formula.broken && !batch.fresh.contains(&at) {
                continue;
            }
            let Some(formula) = self.items[at].as_mut().and_then(|i| i.formula.as_mut()) else {
                continue;
            };
            formula.broken = broken;
            let old = std::mem::replace(&mut formula.refs, refs.clone());
            for form in old.values() {
                if let Some(users) = self.users.get_mut(&form.item) {
                    users.remove(&at);
                }
            }
            for form in refs.values() {
                self.users.entry(form.item).or_default().insert(at);
            }
            rebound.push((at, old));
            self.pending.insert(at);
        }
    }
}
