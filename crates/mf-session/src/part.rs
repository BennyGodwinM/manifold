//! Commands on the feature list of a body: the in-work object and the order.

use mf_diag::msg;
use std::collections::HashMap;

use mf_doc::{Document, IN_WORK, NodeId, Transaction, Value};
use mf_feat::refs;

use crate::error::{SessionError, failed};
use crate::instance::Patch;
use crate::session::{Report, Session};

/// The nodes a value needs before it. Of a sub-shape reference these are the
/// features that made the sub-shape, not the one it was picked on.
fn needed(value: &Value) -> Vec<NodeId> {
    let references = match value {
        Value::SubShape(r) => std::slice::from_ref(r),
        Value::SubShapes(list) | Value::ValuedSubShapes { list, .. } => list.items(),
        other => return other.refs().to_vec(),
    };
    references
        .iter()
        .flat_map(|r| {
            refs::parse_name(&r.name).map_or_else(|_| vec![r.node], |name| refs::makers(&name))
        })
        .collect()
}

/// Makes `child` the in-work object of `body`; the last child needs no
/// parameter, so that features added later are part of the result.
pub(crate) fn set_in_work(
    tx: &mut Transaction<'_>,
    body: NodeId,
    child: Option<NodeId>,
) -> mf_doc::Result<()> {
    let node = tx.document().get(body)?;
    let set = node.params.value(IN_WORK).is_some();
    match child.filter(|c| node.children.last() != Some(c)) {
        Some(child) => tx.set_param(body, IN_WORK, Value::Ref(child)),
        None if set => tx.remove_param(body, IN_WORK),
        None => Ok(()),
    }
}

/// Every node at and below `id`.
fn subtree(doc: &Document, id: NodeId) -> Vec<NodeId> {
    let mut out = vec![id];
    let mut at = 0;
    while let Some(&id) = out.get(at) {
        at += 1;
        if let Some(node) = doc.node(id) {
            out.extend(node.children.iter().copied());
        }
    }
    out
}

/// Refuses an order of a body's children in which one would come before
/// something it refers to.
fn check_order(doc: &Document, order: &[NodeId]) -> Result<(), SessionError> {
    let mut place = HashMap::new();
    for (i, &child) in order.iter().enumerate() {
        for id in subtree(doc, child) {
            place.insert(id, i);
        }
    }
    for (i, &child) in order.iter().enumerate() {
        for id in subtree(doc, child) {
            let Some(node) = doc.node(id) else { continue };
            // The in-work object names a position, not an input.
            let used_by = node
                .params
                .iter()
                .filter(|&(name, _)| !(doc.is_sequence(id) && name == IN_WORK))
                .flat_map(|(_, p)| needed(&p.value));
            for used in &used_by.collect::<Vec<_>>() {
                if place.get(used).is_some_and(|&j| j > i) {
                    let name = |id| doc.node(id).map_or("?", |n| n.name.as_str());
                    return Err(failed(msg!(
                        "session.order.uses",
                        name = name(id),
                        other = name(*used)
                    )));
                }
            }
        }
    }
    Ok(())
}

impl Session {
    /// Makes a feature the in-work object of its body: the body's solid is
    /// the one after that feature, and new features go behind it. Given the
    /// body itself, the last feature is in work again.
    ///
    /// # Errors
    /// The node is neither a body nor directly in one.
    pub fn define_in_work(&mut self, node: NodeId) -> Result<Report, SessionError> {
        let doc = &self.open_ref()?.document;
        let target = doc.get(node)?;
        let (body, child) = if doc.is_sequence(node) && !self.in_body(doc, node) {
            (node, None)
        } else {
            let body = target
                .parent
                .filter(|&p| doc.is_sequence(p))
                .ok_or_else(|| failed(msg!("session.not_body_feature", name = &target.name)))?;
            (body, Some(node))
        };
        self.apply("define in work", Patch::Rebuild, true, |tx, _| {
            set_in_work(tx, body, child)
        })?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }

    fn in_body(&self, doc: &Document, node: NodeId) -> bool {
        doc.node(node)
            .and_then(|n| n.parent)
            .is_some_and(|p| doc.is_sequence(p))
    }

    /// Moves a feature to `index` among the features of its body.
    ///
    /// # Errors
    /// The node is not directly in a body, or would come before something it
    /// refers to.
    pub fn reorder(&mut self, node: NodeId, index: usize) -> Result<Report, SessionError> {
        let doc = &self.open_ref()?.document;
        let target = doc.get(node)?;
        let body = target
            .parent
            .filter(|&p| doc.is_sequence(p))
            .ok_or_else(|| failed(msg!("session.not_body_feature", name = &target.name)))?;
        let mut order = doc.get(body)?.children.clone();
        order.retain(|&c| c != node);
        let index = index.min(order.len());
        order.insert(index, node);
        check_order(doc, &order)?;
        self.apply("reorder", Patch::Rebuild, true, |tx, _| {
            tx.reorder(node, index)
        })?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }
}
