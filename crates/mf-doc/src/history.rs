//! Transactions, undo and redo.

use crate::document::{Change, Document, NewEdges, Tolerance};
use crate::error::{DocError, Result};
use crate::formula::{MEMBER_NAME_PREFIX, MEMBER_PREFIX};
use crate::node::{Node, NodeId, NodeSpec, NodeState};
use crate::product::{SOURCE, SOURCE_NODE, StructuralEdit, check_instance_path};
use crate::sequence::IN_WORK;
use crate::units::Units;
use crate::value::Param;
use std::collections::{HashSet, VecDeque};

mod formulas;
mod run;

/// Default number of undo steps kept.
pub const DEFAULT_UNDO_DEPTH: usize = 100;

/// One committed step: the changes that revert it, in the order the
/// original changes were made.
#[derive(Debug, Clone)]
struct Entry {
    name: String,
    inverses: Vec<Change>,
}

#[derive(Debug, Clone)]
pub(crate) struct History {
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
    depth: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            depth: DEFAULT_UNDO_DEPTH,
        }
    }
}

impl History {
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    fn push_undo(&mut self, entry: Entry) {
        self.undo.push_back(entry);
        while self.undo.len() > self.depth {
            self.undo.pop_front();
        }
    }
}

/// What a change may add to the product structure.
fn structural_edit(change: &Change) -> Option<StructuralEdit> {
    match change {
        Change::Insert { node, .. } => Some(StructuralEdit::Instance(node.id)),
        Change::SetParam { id, name, .. } if name == SOURCE || name == SOURCE_NODE => {
            Some(StructuralEdit::Instance(*id))
        }
        Change::Move { id, .. } => Some(StructuralEdit::Moved(*id)),
        _ => None,
    }
}

/// An open transaction. All edits of a [`Document`] are made through it.
///
/// An edit that returns an error has no effect. If the closure given to
/// [`Document::transact`] returns an error, every edit is reverted.
pub struct Transaction<'a> {
    doc: &'a mut Document,
    inverses: Vec<Change>,
}

impl Transaction<'_> {
    /// The document as it is now, including edits made so far.
    pub fn document(&self) -> &Document {
        self.doc
    }

    /// Applies one change, rejecting it if it closes a dependency cycle or
    /// puts a definition inside itself.
    fn run(&mut self, change: Change) -> Result<()> {
        let structural = structural_edit(&change);
        let mark = self.doc.cache_log.as_ref().map_or(0, Vec::len);
        let mut edges = NewEdges::new();
        let inverse = self.doc.apply(change, &mut edges);
        for (from, added) in &edges {
            if let Some(to) = self.doc.graph.reaches(*from, added) {
                self.doc.apply(inverse, &mut NewEdges::new());
                self.doc.restore_cache(mark);
                return Err(DocError::Cycle { from: *from, to });
            }
        }
        if let Some(edit) = structural
            && let Some((instance, definition)) = self.doc.self_instantiation(edit)
        {
            self.doc.apply(inverse, &mut NewEdges::new());
            self.doc.restore_cache(mark);
            return Err(DocError::InstanceCycle {
                instance,
                definition,
            });
        }
        if !matches!(inverse, Change::Nothing) {
            self.inverses.push(inverse);
        }
        Ok(())
    }

    fn check_param(&self, param: &Param) -> Result<()> {
        param.validate()?;
        for &id in param.value.refs() {
            // A sub-shape reference may outlive the node it was made on (ids
            // are never handed out twice).
            if !(param.value.names_sub_shapes() && id.0 < self.doc.next_id) {
                self.doc.get(id)?;
            }
        }
        Ok(())
    }

    fn non_root(&self, id: NodeId) -> Result<&Node> {
        let node = self.doc.get(id)?;
        if node.parent.is_none() {
            return Err(DocError::RootImmutable);
        }
        Ok(node)
    }

    /// Adds a node below `parent` and returns its new id.
    ///
    /// # Errors
    /// Unknown parent or referenced node, invalid parameter, or cycle.
    pub fn add(&mut self, parent: NodeId, spec: NodeSpec) -> Result<NodeId> {
        let len = self.doc.get(parent)?.children.len();
        for (name, p) in spec.params.iter() {
            self.check_param(p)?;
            check_instance_path(&spec.kind, name, &p.value, None)?;
        }
        let id = NodeId(self.doc.next_id);
        let node = Node {
            id,
            kind: spec.kind,
            name: spec.name,
            params: spec.params,
            parent: Some(parent),
            children: Vec::new(),
            state: NodeState::Dirty,
            visible: spec.visible,
        };
        // Consumed even if rejected: ids are never handed out twice.
        self.doc.next_id =
            id.0.checked_add(1)
                .ok_or_else(|| DocError::InvalidValue(mf_diag::msg!("doc.value.ids_exhausted")))?;
        self.run(Change::Insert {
            node: Box::new(node),
            index: spec.index.unwrap_or(len).min(len),
        })?;
        Ok(id)
    }

    /// Removes a node with its subtree.
    ///
    /// # Errors
    /// [`DocError::HasDependents`] if nodes outside the subtree reference it.
    pub fn remove(&mut self, id: NodeId) -> Result<()> {
        self.remove_many(&[id])
    }

    /// Removes several subtrees at once; references among them are allowed.
    ///
    /// # Errors
    /// As [`Transaction::remove`]; nothing is removed on error.
    pub fn remove_many(&mut self, ids: &[NodeId]) -> Result<()> {
        self.remove_subtrees(ids, false)
    }

    /// Removes subtrees although nodes outside them reference them. Those
    /// keep their references, which now lead nowhere, and are rebuilt, so
    /// that their evaluators can report what is missing. Formulas that name
    /// a removed node still block.
    ///
    /// # Errors
    /// The root or an unknown node; nothing is removed on error.
    pub fn remove_keeping(&mut self, ids: &[NodeId]) -> Result<()> {
        self.remove_subtrees(ids, true)
    }

    fn remove_subtrees(&mut self, ids: &[NodeId], keep_users: bool) -> Result<()> {
        // Collect the subtrees in pre-order without recursion.
        let mut doomed = HashSet::new();
        let mut order = Vec::new();
        for &top in ids {
            self.non_root(top)?;
        }
        let tops: HashSet<NodeId> = ids.iter().copied().collect();
        for &top in ids {
            // A selected node below another selected node goes with it.
            let mut up = self.doc.get(top)?.parent;
            while let Some(p) = up {
                if tops.contains(&p) {
                    break;
                }
                up = self.doc.get(p)?.parent;
            }
            if up.is_some() {
                continue;
            }
            let mut stack = vec![top];
            while let Some(x) = stack.pop() {
                if doomed.insert(x) {
                    order.push(x);
                    stack.extend(self.doc.get(x)?.children.iter().copied());
                }
            }
        }
        // Order dependencies rewire themselves, and an in-work child can be
        // moved on; only references block.
        for &x in &order {
            let users: Vec<NodeId> = self
                .doc
                .graph
                .dependents(x)
                .filter(|d| !doomed.contains(d))
                .filter(|d| {
                    let deps = self.doc.graph.deps(*d);
                    deps.is_none_or(|deps| !deps.soft.contains(&x))
                })
                .filter(|d| {
                    self.doc.nodes.get(d).is_some_and(|n| {
                        let container = self.doc.is_sequence(n.id);
                        n.params
                            .iter()
                            .filter(|&(name, _)| !(container && name == IN_WORK))
                            .any(|(_, p)| p.value.refs().contains(&x))
                    })
                })
                .collect();
            if !keep_users && !users.is_empty() {
                return Err(DocError::HasDependents {
                    node: x,
                    dependents: users,
                });
            }
        }
        self.doc.refuse_removal_of_referenced(&doomed, &order)?;
        self.retarget_in_work(&doomed)?;
        // Children before parents, later siblings before earlier ones.
        for &x in order.iter().rev() {
            self.run(Change::Delete { id: x })?;
        }
        Ok(())
    }

    /// Changes the tree name of a node.
    ///
    /// # Errors
    /// [`DocError::UnknownNode`].
    pub fn rename(&mut self, id: NodeId, name: impl Into<String>) -> Result<()> {
        let name = name.into();
        if self.doc.get(id)?.name == name {
            return Ok(());
        }
        self.keeping_names(None, |tx| tx.run(Change::Rename { id, name }))
    }

    /// Moves a node to position `index` among its siblings (clamped).
    ///
    /// # Errors
    /// Root, unknown node, or cycle with feature order.
    pub fn reorder(&mut self, id: NodeId, index: usize) -> Result<()> {
        let parent = self.non_root(id)?.parent.ok_or(DocError::RootImmutable)?;
        self.reparent(id, parent, Some(index))
    }

    /// Moves a node below a new parent; `None` appends.
    ///
    /// # Errors
    /// Root, unknown node, move into own subtree, or cycle.
    pub fn reparent(&mut self, id: NodeId, parent: NodeId, index: Option<usize>) -> Result<()> {
        let old_parent = self.non_root(id)?.parent;
        let mut up = Some(parent);
        while let Some(x) = up {
            if x == id {
                return Err(DocError::InvalidMove(id));
            }
            up = self.doc.get(x)?.parent;
        }
        let target = self.doc.get(parent)?;
        let same = old_parent == Some(parent);
        let last = target.children.len() - usize::from(same);
        let index = index.unwrap_or(last).min(last);
        if same && target.children.get(index) == Some(&id) {
            return Ok(());
        }
        if !same {
            self.retarget_in_work(&HashSet::from([id]))?;
        }
        self.keeping_names(None, |tx| tx.run(Change::Move { id, parent, index }))
    }

    /// Adds or replaces a parameter.
    ///
    /// # Errors
    /// Invalid value, unknown referenced node, or cycle.
    pub fn set_param(
        &mut self,
        id: NodeId,
        name: impl Into<String>,
        param: impl Into<Param>,
    ) -> Result<()> {
        let (name, param) = (name.into(), param.into());
        self.check_param(&param)?;
        let node = self.doc.get(id)?;
        check_instance_path(&node.kind, &name, &param.value, Some(id))?;
        if node.params.get(&name) == Some(&param) {
            return Ok(());
        }
        let index = node.params.len();
        let renames = name.starts_with(MEMBER_NAME_PREFIX);
        let change = Change::SetParam {
            id,
            name,
            param: Some(param),
            index,
        };
        if renames {
            self.keeping_names(None, |tx| tx.run(change))
        } else {
            self.run(change)
        }
    }

    /// Removes a parameter.
    ///
    /// # Errors
    /// Unknown node or parameter.
    pub fn remove_param(&mut self, id: NodeId, name: &str) -> Result<()> {
        if self.doc.get(id)?.params.get(name).is_none() {
            return Err(DocError::UnknownParam {
                node: id,
                name: name.to_owned(),
            });
        }
        let change = Change::SetParam {
            id,
            name: name.to_owned(),
            param: None,
            index: 0,
        };
        if name.starts_with(MEMBER_NAME_PREFIX) {
            return self.keeping_names(None, |tx| tx.run(change));
        }
        // A driven sketch dimension stays nameable without its parameter.
        if !name.starts_with(MEMBER_PREFIX) {
            self.doc.refuse_removal_of_param(id, name)?;
        }
        self.run(change)
    }

    /// Shows or hides a node.
    ///
    /// # Errors
    /// [`DocError::UnknownNode`].
    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<()> {
        if self.doc.get(id)?.visible == visible {
            return Ok(());
        }
        self.run(Change::SetVisible { id, visible })
    }

    /// Suppresses or reactivates a node (not its children).
    ///
    /// # Errors
    /// Root, unknown node, or cycle with feature order on reactivation.
    pub fn set_suppressed(&mut self, id: NodeId, suppressed: bool) -> Result<()> {
        if self.non_root(id)?.is_suppressed() == suppressed {
            return Ok(());
        }
        self.run(Change::SetSuppressed { id, suppressed })
    }

    /// Renames the document.
    ///
    /// # Errors
    /// None at present.
    pub fn set_document_name(&mut self, name: impl Into<String>) -> Result<()> {
        let name = name.into();
        if self.doc.name == name {
            return Ok(());
        }
        self.run(Change::DocName(name))
    }

    /// Changes the display units.
    ///
    /// # Errors
    /// None at present.
    pub fn set_units(&mut self, units: Units) -> Result<()> {
        if self.doc.units == units {
            return Ok(());
        }
        self.run(Change::DocUnits(units))
    }

    /// Changes the modelling tolerance; every node becomes dirty.
    ///
    /// # Errors
    /// [`DocError::InvalidValue`] unless both are finite and positive.
    pub fn set_tolerance(&mut self, tolerance: Tolerance) -> Result<()> {
        tolerance.validate()?;
        if self.doc.tolerance == tolerance {
            return Ok(());
        }
        self.run(Change::DocTolerance(tolerance))
    }
}
