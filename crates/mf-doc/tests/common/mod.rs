#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use mf_doc::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Sums its own "x" and the results of its inputs; fails on negative "x".
#[derive(Default)]
pub struct Sum {
    pub calls: AtomicUsize,
    pub seen: Mutex<Vec<NodeId>>,
}

impl Evaluator for Sum {
    fn evaluate(
        &self,
        node: &Node,
        inputs: &Inputs,
    ) -> std::result::Result<Output, mf_diag::msg::Msg> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.seen.lock().unwrap().push(node.id);
        let x = node
            .params
            .value("x")
            .and_then(Value::as_number)
            .unwrap_or(0.0);
        if x < 0.0 {
            return Err(mf_diag::msg::Msg::verbatim("negative"));
        }
        let total: f64 = x + inputs
            .ids()
            .filter_map(|i| inputs.get_as::<f64>(i))
            .sum::<f64>();
        Ok(Arc::new(total))
    }
}

impl Sum {
    pub fn take(&self) -> Vec<NodeId> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

pub fn registry() -> (EvaluatorRegistry, Arc<Sum>) {
    let sum = Arc::new(Sum::default());
    let mut r = EvaluatorRegistry::new();
    r.register("f", sum.clone());
    r.register("feat", sum.clone());
    (r, sum)
}

pub fn part() -> Document {
    Document::new(DocKind::Part, "p")
}

pub fn add(doc: &mut Document, kind: &str, x: f64, refs: &[NodeId]) -> NodeId {
    let root = doc.root();
    let mut spec = NodeSpec::new(kind, "n").with_param("x", Value::Real(x));
    if !refs.is_empty() {
        spec = spec.with_param("in", Value::RefList(refs.to_vec()));
    }
    doc.transact("add", |tx| tx.add(root, spec)).unwrap()
}

pub fn set_x(doc: &mut Document, id: NodeId, x: f64) {
    doc.transact("x", |tx| tx.set_param(id, "x", Value::Real(x)))
        .unwrap();
}

pub fn out(doc: &Document, id: NodeId) -> f64 {
    *doc.output_as::<f64>(id).unwrap()
}

pub fn error_of(doc: &Document, id: NodeId) -> String {
    match &doc.node(id).unwrap().state {
        NodeState::Error(m) => m.clone(),
        other => panic!("not an error: {other:?}"),
    }
}
