//! Tree operations, transactions and history.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use mf_doc::*;

fn spec(name: &str) -> NodeSpec {
    NodeSpec::new("f", name)
}

fn abc() -> (Document, [NodeId; 3]) {
    let mut d = part();
    let root = d.root();
    let ids = d
        .transact("abc", |tx| {
            Ok([
                tx.add(root, spec("a"))?,
                tx.add(root, spec("b"))?,
                tx.add(root, spec("c"))?,
            ])
        })
        .unwrap();
    (d, ids)
}

fn kids(d: &Document, id: NodeId) -> Vec<NodeId> {
    d.node(id).unwrap().children.clone()
}

#[test]
fn new_document_has_only_root() {
    let d = Document::new(DocKind::Product, "asm");
    assert_eq!(d.len(), 1);
    assert_eq!(d.node(d.root()).unwrap().kind, "product");
    assert_eq!(d.revision(), 0);
    assert_eq!(d.tolerance().linear, 1e-5);
}

#[test]
fn add_at_index_and_names() {
    let (mut d, [a, b, c]) = abc();
    let root = d.root();
    let e = d.transact("e", |tx| tx.add(root, spec("e").at(1))).unwrap();
    assert_eq!(kids(&d, root), vec![a, e, b, c]);
    assert_eq!(d.undo_stack_names(), vec!["e", "abc"]);
}

#[test]
fn add_to_unknown_parent_fails() {
    let mut d = part();
    let r = d.transact("x", |tx| tx.add(NodeId(99), spec("a")));
    assert!(matches!(r, Err(DocError::UnknownNode(NodeId(99)))));
    assert_eq!(d.revision(), 0);
}

#[test]
fn ids_are_never_reused() {
    let (mut d, [_, _, c]) = abc();
    d.undo();
    let root = d.root();
    let n = d.transact("n", |tx| tx.add(root, spec("n"))).unwrap();
    assert!(n > c);
}

#[test]
fn remove_subtree_and_undo() {
    let (mut d, [a, b, _]) = abc();
    let child = d.transact("child", |tx| tx.add(a, spec("k"))).unwrap();
    d.transact("ref", |tx| tx.set_param(child, "r", Value::Ref(a)))
        .unwrap();
    let before = d.clone();
    d.transact("rm", |tx| tx.remove(a)).unwrap();
    assert!(d.node(a).is_none() && d.node(child).is_none() && d.node(b).is_some());
    d.undo();
    assert_eq!(d, before);
    assert_eq!(d.dependents_of(a), vec![child]);
}

#[test]
fn remove_with_outside_dependent_is_rejected() {
    let (mut d, [a, b, _]) = abc();
    d.transact("ref", |tx| tx.set_param(b, "r", Value::Ref(a)))
        .unwrap();
    let before = d.clone();
    match d.transact("rm", |tx| tx.remove(a)) {
        Err(DocError::HasDependents { node, dependents }) => {
            assert_eq!((node, dependents), (a, vec![b]));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(d, before);
}

#[test]
fn remove_many_allows_references_among_the_set() {
    let (mut d, [a, b, c]) = abc();
    d.transact("ref", |tx| {
        tx.set_param(b, "r", Value::Ref(a))?;
        tx.set_param(a, "r", Value::Ref(c))
    })
    .unwrap();
    d.transact("rm", |tx| tx.remove_many(&[a, b, c])).unwrap();
    assert_eq!(d.len(), 1);
    d.undo();
    assert_eq!(d.len(), 4);
}

#[test]
fn root_is_immutable() {
    let mut d = part();
    let root = d.root();
    for r in [
        d.transact("rm", |tx| tx.remove(root)),
        d.transact("sup", |tx| tx.set_suppressed(root, true)),
        d.transact("mv", |tx| tx.reorder(root, 0)),
    ] {
        assert!(matches!(r, Err(DocError::RootImmutable)));
    }
}

#[test]
fn rename_and_visibility_are_undoable() {
    let (mut d, [a, ..]) = abc();
    d.transact("edit", |tx| {
        tx.rename(a, "Pad.1")?;
        tx.set_visible(a, false)
    })
    .unwrap();
    assert_eq!(d.node(a).unwrap().name, "Pad.1");
    assert!(!d.node(a).unwrap().visible);
    assert_eq!(d.undo(), Some("edit".into()));
    assert_eq!(d.node(a).unwrap().name, "a");
    assert!(d.node(a).unwrap().visible);
    assert_eq!(d.redo(), Some("edit".into()));
    assert_eq!(d.node(a).unwrap().name, "Pad.1");
}

#[test]
fn reorder_moves_and_clamps() {
    let (mut d, [a, b, c]) = abc();
    d.transact("r", |tx| tx.reorder(a, 99)).unwrap();
    assert_eq!(kids(&d, d.root()), vec![b, c, a]);
    d.transact("r", |tx| tx.reorder(a, 0)).unwrap();
    assert_eq!(kids(&d, d.root()), vec![a, b, c]);
}

#[test]
fn reparent_and_undo() {
    let (mut d, [a, b, c]) = abc();
    let before = d.clone();
    d.transact("m", |tx| tx.reparent(c, a, None)).unwrap();
    assert_eq!(kids(&d, a), vec![c]);
    assert_eq!(d.node(c).unwrap().parent, Some(a));
    assert_eq!(kids(&d, d.root()), vec![a, b]);
    d.undo();
    assert_eq!(d, before);
}

#[test]
fn reparent_into_own_subtree_is_rejected() {
    let (mut d, [a, b, _]) = abc();
    d.transact("m", |tx| tx.reparent(b, a, None)).unwrap();
    for target in [a, b] {
        let r = d.transact("m", |tx| tx.reparent(a, target, None));
        assert!(matches!(r, Err(DocError::InvalidMove(_))));
    }
}

#[test]
fn params_keep_insertion_order_through_undo() {
    let (mut d, [a, ..]) = abc();
    d.transact("p", |tx| {
        tx.set_param(a, "z", Value::Int(1))?;
        tx.set_param(a, "m", Value::Bool(true))?;
        tx.set_param(a, "a", Value::Text("t".into()))
    })
    .unwrap();
    d.transact("rm", |tx| tx.remove_param(a, "m")).unwrap();
    d.undo();
    let names: Vec<_> = d.node(a).unwrap().params.iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["z", "m", "a"]);
}

#[test]
fn param_validation() {
    let (mut d, [a, ..]) = abc();
    let bad = [
        Param::new(Value::Real(f64::NAN)),
        Param::new(Value::Point([0.0, f64::INFINITY, 0.0])),
        Param::new(Value::Real(1.0)).with_limits(Some(2.0), Some(1.0)),
    ];
    for p in bad {
        let r = d.transact("p", |tx| tx.set_param(a, "v", p));
        assert!(matches!(r, Err(DocError::InvalidValue(_))));
    }
    let p = Param::new(Value::Length(5.0)).with_limits(Some(0.0), Some(1.0));
    let r = d.transact("p", |tx| tx.set_param(a, "v", p));
    assert!(matches!(r, Err(DocError::OutOfRange { .. })));
    let r = d.transact("p", |tx| tx.set_param(a, "v", Value::Ref(NodeId(77))));
    assert!(matches!(r, Err(DocError::UnknownNode(_))));
    let r = d.transact("p", |tx| tx.remove_param(a, "nope"));
    assert!(matches!(r, Err(DocError::UnknownParam { .. })));
}

#[test]
fn expression_text_is_kept() {
    let (mut d, [a, ..]) = abc();
    let p = Param::new(Value::Length(2.0)).with_expr("width / 2");
    d.transact("p", |tx| tx.set_param(a, "h", p.clone()))
        .unwrap();
    assert_eq!(d.node(a).unwrap().params.get("h"), Some(&p));
}

#[test]
fn failed_transaction_leaves_document_unchanged() {
    let (mut d, [a, b, c]) = abc();
    let (reg, sum) = registry();
    d.rebuild(&reg);
    sum.take();
    let before = d.clone();
    let root = d.root();
    let r: Result<()> = d.transact("boom", |tx| {
        tx.add(root, spec("new"))?;
        tx.rename(a, "zz")?;
        tx.set_param(a, "x", Value::Real(3.0))?;
        tx.reorder(c, 0)?;
        tx.set_suppressed(b, true)?;
        tx.remove(c)?;
        tx.set_document_name("other")?;
        Err(DocError::Aborted(mf_diag::msg::Msg::verbatim("no")))
    });
    assert!(matches!(r, Err(DocError::Aborted(_))));
    assert_eq!(d, before);
    assert_eq!(d.revision(), before.revision());
    assert_eq!(d.undo_stack_names(), before.undo_stack_names());
    // Nothing needs recomputing after a rollback.
    assert_eq!(d.dirty_nodes().count(), 0);
    d.rebuild(&reg);
    assert!(sum.take().is_empty());
}

#[test]
fn empty_transaction_is_not_recorded() {
    let (mut d, [a, ..]) = abc();
    let rev = d.revision();
    d.transact("noop", |tx| {
        tx.rename(a, "a")?;
        tx.reorder(a, 0)?;
        tx.set_visible(a, true)
    })
    .unwrap();
    assert_eq!((d.revision(), d.undo_stack_names().len()), (rev, 1));
}

#[test]
fn new_commit_clears_redo() {
    let (mut d, [a, ..]) = abc();
    d.transact("r", |tx| tx.rename(a, "q")).unwrap();
    d.undo();
    assert_eq!(d.redo_stack_names(), vec!["r"]);
    d.transact("s", |tx| tx.rename(a, "w")).unwrap();
    assert!(d.redo_stack_names().is_empty());
    assert_eq!(d.redo(), None);
}

#[test]
fn undo_depth_limit() {
    let (mut d, [a, ..]) = abc();
    assert_eq!(d.undo_depth(), DEFAULT_UNDO_DEPTH);
    d.set_undo_depth(2);
    for i in 0..5 {
        d.transact(format!("r{i}"), |tx| tx.rename(a, format!("{i}")))
            .unwrap();
    }
    assert_eq!(d.undo_stack_names(), vec!["r4", "r3"]);
    d.set_undo_depth(0);
    d.transact("z", |tx| tx.rename(a, "z")).unwrap();
    assert_eq!(d.undo(), None);
}

#[test]
fn revision_counts_commits_undo_redo() {
    let (mut d, _) = abc();
    assert_eq!(d.revision(), 1);
    d.undo();
    d.redo();
    assert_eq!(d.revision(), 3);
}

#[test]
fn document_settings_are_undoable() {
    let mut d = part();
    let units = Units {
        length: LengthUnit::In,
        ..Units::default()
    };
    let tol = Tolerance {
        linear: 1e-3,
        angular: 1e-6,
    };
    d.transact("s", |tx| {
        tx.set_units(units)?;
        tx.set_tolerance(tol)
    })
    .unwrap();
    assert_eq!((d.units(), d.tolerance()), (units, tol));
    d.undo();
    assert_eq!(d.units(), Units::default());
    let zero = Tolerance {
        linear: 0.0,
        angular: 1.0,
    };
    assert!(d.transact("s", |tx| tx.set_tolerance(zero)).is_err());
}

#[test]
fn deep_tree_needs_no_recursion() {
    let mut d = part();
    let root = d.root();
    d.transact("deep", |tx| {
        let mut p = root;
        for _ in 0..50_000 {
            p = tx.add(p, spec("k"))?;
        }
        Ok(())
    })
    .unwrap();
    let top = d.node(root).unwrap().children[0];
    d.transact("rm", |tx| tx.remove(top)).unwrap();
    assert_eq!(d.len(), 1);
    d.undo();
    assert_eq!(d.len(), 50_001);
}

#[test]
fn types_are_send_sync_clone() {
    fn check<T: Send + Sync + Clone + PartialEq>() {}
    check::<Document>();
    check::<Value>();
    check::<Param>();
    check::<Node>();
    check::<Units>();
    check::<Tolerance>();
}
