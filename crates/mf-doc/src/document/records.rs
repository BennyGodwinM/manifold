//! What the document keeps as it changes, so that no command has to walk
//! every node, and how its evaluation cache is set up.

use std::collections::BTreeSet;

use super::Document;
use crate::node::NodeId;
use crate::rebuild::Evaluation;

impl Document {
    /// `base.n` with the smallest `n` no node is called, in constant time.
    pub fn unique_name(&self, base: &str) -> String {
        self.records.unique_name(base)
    }

    /// The nodes in an error state, in id order.
    pub fn errored_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.records.errored.iter().copied()
    }

    /// The nodes with a parameter that names sub-shapes, in id order.
    pub fn sub_shape_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.records.sub_shapes.iter().copied()
    }

    /// The nodes added, removed, changed or re-evaluated since the last call:
    /// what a view of the document has to look at again.
    pub fn take_touched(&mut self) -> BTreeSet<NodeId> {
        std::mem::take(&mut self.records.touched)
    }

    /// Identity of a node's current result: equal stamps mean equal results.
    /// `None` without a result or with an evaluator that is not cached.
    pub fn result_stamp(&self, id: NodeId) -> Option<u128> {
        self.outputs.get(&id)?;
        self.keys.get(&id).map(|k| k.stamp)
    }

    /// Bytes of results the evaluation cache may hold; 0 switches it off.
    pub fn set_cache_budget(&mut self, bytes: usize) {
        self.memo.set_budget(bytes);
    }

    /// Entries in the evaluation cache and the bytes counted for them.
    pub fn cache_size(&self) -> (usize, usize) {
        self.memo.size()
    }

    /// The evaluator calls of the latest rebuild and why each was made.
    pub fn last_rebuild(&self) -> &[Evaluation] {
        &self.evaluations
    }
}
