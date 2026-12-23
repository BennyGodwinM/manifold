//! The solid each solid feature built before it joined the body, kept for
//! patterns and mirrors, which apply it again elsewhere.
//!
//! Evaluators see only the results of their inputs, so a record is found by the
//! result it belongs to. It lives as long as that result does.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use mf_doc::NodeId;
use mf_topo::Body;

use crate::combine::CombineMode;

/// Records kept before the dead ones are first swept out.
const FIRST_SWEEP: usize = 64;

#[derive(Debug)]
struct Record {
    result: Weak<Body>,
    node: NodeId,
    /// `None` where the result is the tool itself (the first feature of a
    /// body), which must not keep itself alive.
    tool: Option<Arc<Body>>,
    mode: CombineMode,
}

#[derive(Debug, Default)]
struct Table {
    records: HashMap<usize, Record>,
    sweep_at: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Tools(Mutex<Table>);

impl Tools {
    pub(crate) fn record(
        &self,
        result: &Arc<Body>,
        node: NodeId,
        tool: &Arc<Body>,
        mode: CombineMode,
    ) {
        let mut table = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if table.records.len() >= table.sweep_at.max(FIRST_SWEEP) {
            table.records.retain(|_, r| r.result.strong_count() > 0);
            table.sweep_at = 2 * table.records.len();
        }
        table.records.insert(
            Arc::as_ptr(result).addr(),
            Record {
                result: Arc::downgrade(result),
                node,
                tool: (!Arc::ptr_eq(result, tool)).then(|| tool.clone()),
                mode,
            },
        );
    }

    /// The tool and sense of the feature `node` whose result is `result`.
    pub(crate) fn find(
        &self,
        result: &Arc<Body>,
        node: NodeId,
    ) -> Option<(Arc<Body>, CombineMode)> {
        let table = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let record = table.records.get(&Arc::as_ptr(result).addr())?;
        let same = record
            .result
            .upgrade()
            .is_some_and(|r| Arc::ptr_eq(&r, result));
        (same && record.node == node).then(|| {
            let tool = record.tool.clone().unwrap_or_else(|| result.clone());
            (tool, record.mode)
        })
    }
}
