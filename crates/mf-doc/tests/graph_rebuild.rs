//! Dependencies, cycles and incremental rebuild.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use mf_doc::*;
use std::sync::atomic::Ordering;

/// a -> b -> c and an unrelated d.
fn chain() -> (Document, [NodeId; 4]) {
    let mut d = part();
    let a = add(&mut d, "f", 1.0, &[]);
    let b = add(&mut d, "f", 2.0, &[a]);
    let c = add(&mut d, "f", 4.0, &[b]);
    let e = add(&mut d, "f", 8.0, &[]);
    (d, [a, b, c, e])
}

fn built() -> (
    Document,
    [NodeId; 4],
    EvaluatorRegistry,
    std::sync::Arc<Sum>,
) {
    let (mut d, ids) = chain();
    let (reg, sum) = registry();
    d.rebuild(&reg);
    sum.take();
    (d, ids, reg, sum)
}

#[test]
fn first_rebuild_evaluates_all_in_order() {
    let (mut d, [a, b, c, e]) = chain();
    let (reg, sum) = registry();
    let r = d.rebuild(&reg);
    assert_eq!((r.evaluated, r.passive, r.failed), (4, 1, 0));
    let seen = sum.take();
    let pos = |i| seen.iter().position(|&x| x == i).unwrap();
    assert!(pos(a) < pos(b) && pos(b) < pos(c));
    assert_eq!((out(&d, c), out(&d, e)), (7.0, 8.0));
}

#[test]
fn second_rebuild_does_nothing() {
    let (mut d, _, reg, sum) = built();
    assert_eq!(d.rebuild(&reg), RebuildReport::default());
    assert!(sum.take().is_empty());
}

#[test]
fn change_evaluates_exactly_the_downstream_set() {
    let (mut d, [a, b, c, e], reg, sum) = built();
    let calls = sum.calls.load(Ordering::SeqCst);
    set_x(&mut d, b, 10.0);
    assert_eq!(d.dirty_nodes().collect::<Vec<_>>(), vec![b, c]);
    d.rebuild(&reg);
    assert_eq!(sum.calls.load(Ordering::SeqCst), calls + 2);
    assert_eq!(sum.take(), vec![b, c]);
    assert_eq!(out(&d, c), 15.0);
    set_x(&mut d, e, 1.0);
    d.rebuild(&reg);
    assert_eq!(sum.take(), vec![e]);
    set_x(&mut d, a, 5.0);
    d.rebuild(&reg);
    assert_eq!(sum.take(), vec![a, b, c]);
}

#[test]
fn rename_and_hide_do_not_dirty() {
    let (mut d, [a, ..], ..) = built();
    d.transact("e", |tx| {
        tx.rename(a, "q")?;
        tx.set_visible(a, false)
    })
    .unwrap();
    assert_eq!(d.dirty_nodes().count(), 0);
}

#[test]
fn failure_marks_dependents_and_recovers() {
    let (mut d, [a, b, c, e], reg, sum) = built();
    set_x(&mut d, a, -1.0);
    let r = d.rebuild(&reg);
    assert_eq!((r.failed, r.skipped, r.evaluated), (1, 2, 0));
    assert_eq!(sum.take(), vec![a]);
    assert_eq!(error_of(&d, a), "negative");
    assert!(error_of(&d, b).contains("depends on failed"));
    assert!(error_of(&d, c).contains("depends on failed"));
    assert!(d.output(c).is_none() && d.output(e).is_some());
    set_x(&mut d, a, 1.0);
    d.rebuild(&reg);
    assert_eq!(out(&d, c), 7.0);
}

#[test]
fn new_dependent_of_failed_node_is_skipped() {
    let (mut d, [a, ..], reg, _) = built();
    set_x(&mut d, a, -1.0);
    d.rebuild(&reg);
    let n = add(&mut d, "f", 1.0, &[a]);
    let r = d.rebuild(&reg);
    assert_eq!(r.skipped, 1);
    assert!(error_of(&d, n).contains("depends on failed"));
}

#[test]
fn suppression_blocks_dependents_until_reactivated() {
    let (mut d, [a, b, c, _], reg, sum) = built();
    d.transact("s", |tx| tx.set_suppressed(b, true)).unwrap();
    d.rebuild(&reg);
    assert!(sum.take().is_empty());
    assert!(error_of(&d, c).contains("suppressed"));
    assert!(d.output(b).is_none() && d.output(a).is_some());
    d.undo();
    d.rebuild(&reg);
    assert_eq!(sum.take(), vec![b, c]);
    assert_eq!(out(&d, c), 7.0);
}

#[test]
fn cycle_is_rejected_and_document_unchanged() {
    let (mut d, [a, _, c, _], reg, sum) = built();
    let before = d.clone();
    let rev = d.revision();
    let r = d.transact("cyc", |tx| tx.set_param(a, "in", Value::Ref(c)));
    assert!(matches!(r, Err(DocError::Cycle { from, to }) if from == a && to == c));
    assert_eq!(d, before);
    assert_eq!(d.revision(), rev);
    assert!(d.inputs_of(a).is_empty());
    assert_eq!(d.dirty_nodes().count(), 0);
    d.rebuild(&reg);
    assert!(sum.take().is_empty());
}

#[test]
fn self_reference_is_a_cycle() {
    let (mut d, [a, ..]) = chain();
    let r = d.transact("cyc", |tx| tx.set_param(a, "in", Value::Ref(a)));
    assert!(matches!(r, Err(DocError::Cycle { .. })));
}

#[test]
fn ignored_cycle_error_keeps_other_edits() {
    let (mut d, [a, _, c, _]) = chain();
    d.transact("t", |tx| {
        tx.rename(a, "kept")?;
        assert!(tx.set_param(a, "in", Value::Ref(c)).is_err());
        Ok(())
    })
    .unwrap();
    assert_eq!(d.node(a).unwrap().name, "kept");
    assert!(d.node(a).unwrap().params.get("in").is_none());
}

#[test]
fn inputs_are_unique_and_topological_order_is_complete() {
    let (mut d, [a, b, c, e]) = chain();
    d.transact("p", |tx| {
        tx.set_param(e, "in", Value::RefList(vec![c, a, c]))?;
        tx.set_param(e, "again", Value::Ref(a))
    })
    .unwrap();
    assert_eq!(d.inputs_of(e), [c, a]);
    assert_eq!(d.topological_order(), vec![d.root(), a, b, c, e]);
}

fn features(n: usize) -> (Document, Vec<NodeId>) {
    let mut d = part();
    d.mark_order_dependent("feat").unwrap();
    let ids = (0..n)
        .map(|i| add(&mut d, "feat", f64::from(1 << i), &[]))
        .collect();
    (d, ids)
}

#[test]
fn ordered_features_chain_to_previous() {
    let (mut d, ids) = features(3);
    let (reg, sum) = registry();
    d.rebuild(&reg);
    assert_eq!(sum.take(), ids);
    assert_eq!(d.inputs_of(ids[2]), [ids[1]]);
    assert_eq!(out(&d, ids[2]), 7.0);
}

#[test]
fn suppressed_feature_is_skipped_in_the_chain() {
    let (mut d, ids) = features(3);
    let (reg, sum) = registry();
    d.rebuild(&reg);
    sum.take();
    d.transact("s", |tx| tx.set_suppressed(ids[1], true))
        .unwrap();
    d.rebuild(&reg);
    assert_eq!(sum.take(), vec![ids[2]]);
    assert_eq!(out(&d, ids[2]), 5.0);
    d.undo();
    d.rebuild(&reg);
    assert_eq!(out(&d, ids[2]), 7.0);
}

#[test]
fn reorder_rewires_the_chain() {
    let (mut d, ids) = features(4);
    let (reg, sum) = registry();
    d.rebuild(&reg);
    sum.take();
    let [a, b, c, e] = [ids[0], ids[1], ids[2], ids[3]];
    d.transact("r", |tx| tx.reorder(c, 1)).unwrap();
    assert_eq!(d.inputs_of(c), [a]);
    assert_eq!(d.inputs_of(b), [c]);
    assert_eq!(d.inputs_of(e), [b]);
    d.rebuild(&reg);
    assert_eq!(sum.take(), vec![c, b, e]);
    d.transact("r", |tx| tx.reorder(c, 2)).unwrap();
    assert_eq!(d.inputs_of(b), [a]);
    assert_eq!(d.inputs_of(c), [b]);
    assert_eq!(d.inputs_of(e), [c]);
}

#[test]
fn removing_a_feature_rewires_and_insert_splices() {
    let (mut d, ids) = features(3);
    d.transact("rm", |tx| tx.remove(ids[1])).unwrap();
    assert_eq!(d.inputs_of(ids[2]), [ids[0]]);
    let root = d.root();
    let n = d
        .transact("in", |tx| tx.add(root, NodeSpec::new("feat", "n").at(1)))
        .unwrap();
    assert_eq!(d.inputs_of(n), [ids[0]]);
    assert_eq!(d.inputs_of(ids[2]), [n]);
    d.undo();
    d.undo();
    assert_eq!(d.inputs_of(ids[2]), [ids[1]]);
}

#[test]
fn reorder_against_a_reference_is_a_cycle() {
    let (mut d, ids) = features(3);
    d.transact("p", |tx| tx.set_param(ids[2], "in", Value::Ref(ids[0])))
        .unwrap();
    let before = d.clone();
    let r = d.transact("r", |tx| tx.reorder(ids[2], 0));
    assert!(matches!(r, Err(DocError::Cycle { .. })));
    assert_eq!(d, before);
    assert_eq!(d.inputs_of(ids[2]), [ids[1], ids[0]]);
}

#[test]
fn unsuppress_that_would_cycle_is_rejected() {
    let (mut d, ids) = features(3);
    d.transact("s", |tx| {
        tx.set_suppressed(ids[1], true)?;
        tx.set_param(ids[1], "in", Value::Ref(ids[2]))
    })
    .unwrap();
    let r = d.transact("u", |tx| tx.set_suppressed(ids[1], false));
    assert!(matches!(r, Err(DocError::Cycle { .. })));
    assert!(d.node(ids[1]).unwrap().is_suppressed());
}

#[test]
fn marking_a_kind_that_contradicts_references_fails() {
    let mut d = part();
    let a = add(&mut d, "feat", 1.0, &[]);
    let b = add(&mut d, "feat", 1.0, &[]);
    d.transact("p", |tx| tx.set_param(a, "in", Value::Ref(b)))
        .unwrap();
    assert!(matches!(
        d.mark_order_dependent("feat"),
        Err(DocError::Cycle { .. })
    ));
    assert_eq!(d.order_dependent_kinds().count(), 0);
    assert!(d.inputs_of(b).is_empty());
}

#[test]
fn invalidate_and_tolerance_change_force_evaluation() {
    let (mut d, [a, ..], reg, sum) = built();
    d.invalidate(a).unwrap();
    d.rebuild(&reg);
    assert_eq!(sum.take().len(), 3);
    let t = Tolerance {
        linear: 1.0,
        angular: 1.0,
    };
    d.transact("t", |tx| tx.set_tolerance(t)).unwrap();
    d.rebuild(&reg);
    assert_eq!(sum.take().len(), 4);
}
