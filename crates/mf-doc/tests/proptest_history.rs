//! Random edit sequences undo and redo exactly.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use mf_doc::*;
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Op {
    Add(usize, usize, bool),
    Remove(usize),
    Rename(usize, u8),
    Reorder(usize, usize),
    Reparent(usize, usize, usize),
    SetNum(usize, u8, i8),
    SetRef(usize, usize),
    RemoveParam(usize, u8),
    Visible(usize, bool),
    Suppress(usize, bool),
}

fn op() -> impl Strategy<Value = Op> {
    let i = || 0usize..64;
    prop_oneof![
        4 => (i(), i(), any::<bool>()).prop_map(|(a, b, c)| Op::Add(a, b, c)),
        1 => i().prop_map(Op::Remove),
        1 => (i(), 0u8..4).prop_map(|(a, b)| Op::Rename(a, b)),
        2 => (i(), i()).prop_map(|(a, b)| Op::Reorder(a, b)),
        1 => (i(), i(), i()).prop_map(|(a, b, c)| Op::Reparent(a, b, c)),
        2 => (i(), 0u8..3, any::<i8>()).prop_map(|(a, b, c)| Op::SetNum(a, b, c)),
        2 => (i(), i()).prop_map(|(a, b)| Op::SetRef(a, b)),
        1 => (i(), 0u8..3).prop_map(|(a, b)| Op::RemoveParam(a, b)),
        1 => (i(), any::<bool>()).prop_map(|(a, b)| Op::Visible(a, b)),
        2 => (i(), any::<bool>()).prop_map(|(a, b)| Op::Suppress(a, b)),
    ]
}

/// Applies an operation; invalid ones are rejected by the document.
fn run(tx: &mut Transaction<'_>, op: &Op) -> Result<()> {
    let ids: Vec<NodeId> = tx.document().nodes().map(|n| n.id).collect();
    let at = |i: usize| ids[i % ids.len()];
    match *op {
        Op::Add(p, index, ordered) => {
            let kind = if ordered { "feat" } else { "f" };
            tx.add(at(p), NodeSpec::new(kind, "n").at(index % 4))?;
            Ok(())
        }
        Op::Remove(a) => tx.remove(at(a)),
        Op::Rename(a, n) => tx.rename(at(a), format!("n{n}")),
        Op::Reorder(a, i) => tx.reorder(at(a), i % 6),
        Op::Reparent(a, p, i) => tx.reparent(at(a), at(p), Some(i % 4)),
        Op::SetNum(a, k, v) => tx.set_param(at(a), format!("p{k}"), Value::Real(v.into())),
        Op::SetRef(a, b) => tx.set_param(at(a), "r", Value::Ref(at(b))),
        Op::RemoveParam(a, k) => tx.remove_param(at(a), &format!("p{k}")),
        Op::Visible(a, v) => tx.set_visible(at(a), v),
        Op::Suppress(a, v) => tx.set_suppressed(at(a), v),
    }
}

/// The incrementally maintained index must match one built from scratch.
fn check_index(doc: &Document) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.mfd");
    save_document(&path, doc, &[]).unwrap();
    let fresh = load_document(&path).unwrap().document;
    assert_eq!(&fresh, doc);
    for n in doc.nodes() {
        assert_eq!(doc.inputs_of(n.id), fresh.inputs_of(n.id), "{}", n.id);
        assert_eq!(doc.dependents_of(n.id), fresh.dependents_of(n.id));
    }
    assert_eq!(doc.topological_order().len(), doc.len());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn undo_all_then_redo_all(
        setup in prop::collection::vec(op(), 0..12),
        steps in prop::collection::vec(prop::collection::vec(op(), 1..4), 1..30),
    ) {
        let mut doc = Document::new(DocKind::Part, "p");
        doc.mark_order_dependent("feat").unwrap();
        for o in &setup {
            let _ = doc.transact("setup", |tx| run(tx, o));
        }
        doc.clear_history();
        doc.set_undo_depth(1000);
        let original = doc.clone();
        let mut reg = EvaluatorRegistry::new();
        reg.register("none", std::sync::Arc::new(Nothing));
        doc.rebuild(&reg);
        for step in &steps {
            // Individual rejected operations leave the rest of the step.
            doc.transact("step", |tx| {
                for o in step {
                    let _ = run(tx, o);
                }
                Ok(())
            }).unwrap();
            doc.rebuild(&reg);
        }
        check_index(&doc);
        let last = doc.clone();
        while doc.undo().is_some() {}
        prop_assert_eq!(&doc, &original);
        check_index(&doc);
        while doc.redo().is_some() {}
        prop_assert_eq!(&doc, &last);
        check_index(&doc);
    }

    #[test]
    fn rolled_back_transactions_change_nothing(
        setup in prop::collection::vec(op(), 0..20),
        doomed in prop::collection::vec(op(), 1..12),
    ) {
        let mut doc = Document::new(DocKind::Part, "p");
        doc.mark_order_dependent("feat").unwrap();
        for o in &setup {
            let _ = doc.transact("setup", |tx| run(tx, o));
        }
        doc.rebuild(&EvaluatorRegistry::new());
        let before = doc.clone();
        let r: Result<()> = doc.transact("doomed", |tx| {
            for o in &doomed {
                let _ = run(tx, o);
            }
            Err(DocError::Aborted(mf_diag::msg::Msg::verbatim("x")))
        });
        prop_assert!(r.is_err());
        prop_assert_eq!(&doc, &before);
        for n in before.nodes() {
            prop_assert_eq!(&doc.node(n.id).unwrap().state, &n.state);
        }
        prop_assert_eq!(doc.dirty_nodes().count(), 0);
        check_index(&doc);
    }
}

struct Nothing;

impl Evaluator for Nothing {
    fn evaluate(&self, _: &Node, _: &Inputs) -> std::result::Result<Output, mf_diag::msg::Msg> {
        Ok(std::sync::Arc::new(()))
    }
}
