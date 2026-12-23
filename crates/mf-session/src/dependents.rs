//! Deleting nodes that other nodes use: who those are, and what becomes of
//! them.

use std::collections::HashSet;
use std::str::FromStr;

use mf_doc::product::INSTANCE_KIND;
use mf_doc::{Document, IN_WORK, Node, NodeId, SubRef, Value};

use crate::error::{SessionError, failed};
use crate::session::{Report, Session};

/// What a deletion does with the nodes that use what is deleted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Dependents {
    /// Nothing is deleted; the error names the dependents.
    #[default]
    Refuse,
    /// They are deleted too, in the same undo step.
    Delete,
    /// They stay, and report their missing references.
    Keep,
}

impl FromStr for Dependents {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "refuse" => Ok(Self::Refuse),
            "delete" => Ok(Self::Delete),
            "keep" => Ok(Self::Keep),
            _ => Err("must be \"refuse\", \"delete\" or \"keep\"".to_owned()),
        }
    }
}

/// The node and everything below it.
fn subtree(doc: &Document, top: NodeId, into: &mut HashSet<NodeId>) {
    let mut stack = vec![top];
    while let Some(id) = stack.pop() {
        if let Some(node) = doc.node(id)
            && into.insert(id)
        {
            stack.extend(node.children.iter().copied());
        }
    }
}

/// Whether `id` is a feature of `body` or lies below one. A node that is gone
/// counts, as it does for [`mf_doc`]'s own look-up.
fn in_body(doc: &Document, body: NodeId, id: NodeId) -> bool {
    let mut at = doc.node(id);
    if at.is_none() {
        return true;
    }
    while let Some(node) = at {
        if node.parent == Some(body) {
            return true;
        }
        at = node.parent.and_then(|p| doc.node(p));
    }
    false
}

/// Whether a face, edge or vertex that `user` names goes away with `doomed`.
fn sub_shape_uses(doc: &Document, user: &Node, r: &SubRef, doomed: &HashSet<NodeId>) -> bool {
    let body = user.parent.filter(|&p| doc.is_sequence(p));
    // Within a body the name is looked up in the solid before the user, so it
    // is lost with the features that made its faces, not with the node that
    // the reference happens to record.
    if r.node != user.id
        && body.is_some_and(|b| in_body(doc, b, r.node))
        && let Ok(name) = mf_feat::refs::parse_name(&r.name)
    {
        return mf_feat::refs::makers(&name)
            .iter()
            .any(|m| doomed.contains(m));
    }
    doomed.contains(&r.node)
}

fn uses(doc: &Document, user: &Node, doomed: &HashSet<NodeId>) -> bool {
    let container = doc.is_sequence(user.id);
    user.params.iter().any(|(name, p)| match &p.value {
        // A body's in-work object is moved on, not a use.
        _ if container && name == IN_WORK => false,
        Value::SubShape(r) => sub_shape_uses(doc, user, r, doomed),
        Value::SubShapes(list) | Value::ValuedSubShapes { list, .. } => list
            .items()
            .iter()
            .any(|r| sub_shape_uses(doc, user, r, doomed)),
        value => value.refs().iter().any(|id| doomed.contains(id)),
    })
}

/// The nodes outside `targets` and their subtrees that use them, directly or
/// through each other, in tree order.
fn dependents(doc: &Document, targets: &[NodeId]) -> Vec<NodeId> {
    let mut doomed = HashSet::new();
    for &target in targets {
        subtree(doc, target, &mut doomed);
    }
    let mut order = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        order.push(id);
        if let Some(node) = doc.node(id) {
            stack.extend(node.children.iter().rev().copied());
        }
    }
    let mut found = HashSet::new();
    loop {
        let before = found.len();
        for &id in &order {
            let Some(node) = doc.node(id).filter(|_| !doomed.contains(&id)) else {
                continue;
            };
            if uses(doc, node, &doomed) {
                found.insert(id);
                subtree(doc, id, &mut doomed);
            }
        }
        if found.len() == before {
            break;
        }
    }
    order.retain(|id| found.contains(id));
    order
}

impl Session {
    /// The nodes that use `nodes` or anything below them, in tree order.
    ///
    /// # Errors
    /// No document, or an unknown node.
    pub fn dependents_of_nodes(&self, nodes: &[NodeId]) -> Result<Vec<NodeId>, SessionError> {
        let doc = &self.open_ref()?.document;
        for &node in nodes {
            doc.get(node)?;
        }
        Ok(dependents(doc, nodes))
    }

    /// Removes a node with everything below it, if nothing else uses it.
    ///
    /// # Errors
    /// The root, an unknown node, or a node that others use.
    pub fn delete(&mut self, node: NodeId) -> Result<Report, SessionError> {
        self.delete_with(&[node], Dependents::Refuse)
    }

    /// Removes several nodes, with everything below them, as one undo step.
    /// Uses among the removed nodes do not block.
    ///
    /// # Errors
    /// The root, an unknown node, or a node that a remaining node uses.
    pub fn delete_many(&mut self, nodes: &[NodeId]) -> Result<Report, SessionError> {
        self.delete_with(nodes, Dependents::Refuse)
    }

    /// Removes nodes with everything below them as one undo step; `choice`
    /// says what happens to the nodes that use them.
    ///
    /// # Errors
    /// The root or an unknown node; dependents with [`Dependents::Refuse`]; an
    /// instance that would lose its definition with [`Dependents::Keep`]; a
    /// formula naming a removed node.
    pub fn delete_with(
        &mut self,
        nodes: &[NodeId],
        choice: Dependents,
    ) -> Result<Report, SessionError> {
        let users = self.dependents_of_nodes(nodes)?;
        let doc = &self.open_ref()?.document;
        let named = |ids: &[NodeId]| {
            let names = ids.iter().filter_map(|&id| doc.node(id));
            let names: Vec<String> = names.map(|n| format!("'{}'", n.name)).collect();
            names.join(", ")
        };
        let mut all = nodes.to_vec();
        let mut keep = false;
        match choice {
            _ if users.is_empty() => {}
            Dependents::Refuse => {
                return Err(failed(format!(
                    "{} is used by {}; delete those too (dependents \"delete\") \
                     or keep them with missing references (dependents \"keep\")",
                    named(nodes),
                    named(&users)
                )));
            }
            Dependents::Delete => all.extend(&users),
            Dependents::Keep => {
                let instance =
                    |id: &&NodeId| doc.node(**id).is_some_and(|n| n.kind == INSTANCE_KIND);
                let lost: Vec<NodeId> = users.iter().filter(instance).copied().collect();
                if !lost.is_empty() {
                    return Err(failed(format!(
                        "{} cannot exist without {}; delete them too",
                        named(&lost),
                        named(nodes)
                    )));
                }
                keep = true;
            }
        }
        self.apply("delete", None, true, |tx, _| {
            if keep {
                tx.remove_keeping(&all)
            } else {
                tx.remove_many(&all)
            }
        })?;
        Ok(self.report())
    }
}
