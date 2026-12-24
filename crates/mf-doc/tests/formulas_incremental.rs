//! The name table is kept up to date edit by edit; after any run of edits it
//! must say what one built afresh says.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use mf_doc::{
    DocKind, Document, FormulaHost, Member, Node, NodeId, NodeSpec, PARAMETERS_KIND, Param,
    Tolerance, Value,
};
use proptest::prelude::*;

/// Holds nothing; setting it makes the document index itself from nothing.
struct NoMembers;

impl FormulaHost for NoMembers {
    fn hosts(&self, _: &str) -> bool {
        false
    }
    fn members(&self, _: &Node) -> Vec<Member> {
        Vec::new()
    }
    fn check(&self, _: &Node, _: &str, _: &Value) -> Result<(), mf_diag::msg::Msg> {
        Ok(())
    }
    fn write(
        &self,
        _: &Node,
        _: &[(String, Value)],
        _: Tolerance,
    ) -> Result<Vec<(String, Value)>, mf_diag::msg::Msg> {
        Ok(Vec::new())
    }
}

const PARAMS: [&str; 4] = ["a", "b", "c", "d"];
const NODES: [&str; 3] = ["N", "M", "Parameters"];
const USED: [&str; 9] = [
    "a",
    "b",
    "c",
    "d",
    r"N\a",
    r"M\b",
    r"Parameters\c",
    r"N\d",
    "nothing",
];

#[derive(Debug, Clone)]
enum Op {
    Value(usize, usize, u8),
    Formula(usize, usize, usize, usize),
    Remove(usize, usize),
    Rename(usize, usize, usize),
    Name(usize, usize),
    Add(usize),
    Delete(usize),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    let at = || 0..8usize;
    prop_oneof![
        2 => (at(), 0..4usize, 0..9u8).prop_map(|(n, p, v)| Op::Value(n, p, v)),
        6 => (at(), 0..4usize, 0..9usize, 0..9usize)
            .prop_map(|(n, p, x, y)| Op::Formula(n, p, x, y)),
        1 => (at(), 0..4usize).prop_map(|(n, p)| Op::Remove(n, p)),
        1 => (at(), 0..4usize, 0..4usize).prop_map(|(n, p, q)| Op::Rename(n, p, q)),
        1 => (at(), 0..3usize).prop_map(|(n, to)| Op::Name(n, to)),
        1 => (0..3usize).prop_map(Op::Add),
        1 => at().prop_map(Op::Delete),
        1 => Just(Op::Undo),
        1 => Just(Op::Redo),
    ]
}

fn spec(name: usize) -> NodeSpec {
    let kind = if name == 2 { PARAMETERS_KIND } else { "test" };
    NodeSpec::new(kind, NODES[name])
}

fn apply(doc: &mut Document, op: &Op) {
    let root = doc.root();
    let nodes: Vec<NodeId> = doc.nodes().map(|n| n.id).filter(|&n| n != root).collect();
    let pick = |i: usize| nodes.get(i % nodes.len().max(1)).copied().unwrap_or(root);
    match *op {
        Op::Undo => {
            doc.undo();
        }
        Op::Redo => {
            doc.redo();
        }
        // Refusals (a name in use, a value still referenced) are expected.
        _ => {
            let _ = doc.transact("edit", |tx| match *op {
                Op::Value(n, p, v) => tx.set_param(pick(n), PARAMS[p], Value::Length(f64::from(v))),
                Op::Formula(n, p, x, y) => {
                    let text = format!("`{}` + `{}` + 1mm", USED[x], USED[y]);
                    let param = Param::new(Value::Length(0.0)).with_expr(text);
                    tx.set_param(pick(n), PARAMS[p], param)
                }
                Op::Remove(n, p) => tx.remove_param(pick(n), PARAMS[p]),
                Op::Rename(n, p, q) => tx.rename_param(pick(n), PARAMS[p], PARAMS[q]),
                Op::Name(n, to) => tx.rename(pick(n), NODES[to]),
                Op::Add(name) => tx.add(root, spec(name)).map(drop),
                Op::Delete(n) => tx.remove(pick(n)),
                Op::Undo | Op::Redo => Ok(()),
            });
        }
    }
}

fn errors(doc: &Document) -> Vec<(NodeId, String, String)> {
    let mut out: Vec<_> = doc
        .formula_errors()
        .map(|(id, p, why)| (id, p.to_owned(), why.to_owned()))
        .collect();
    out.sort();
    out
}

fn values(doc: &Document) -> Vec<(String, Value)> {
    doc.relations(doc.root())
        .into_iter()
        .map(|r| (r.path, r.value))
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    #[test]
    fn edit_by_edit_matches_from_scratch(ops in proptest::collection::vec(op(), 1..40)) {
        let mut doc = Document::new(DocKind::Part, "p");
        let root = doc.root();
        doc.transact("nodes", |tx| {
            for name in 0..3 {
                tx.add(root, spec(name))?;
            }
            Ok(())
        })
        .unwrap();
        for (step, op) in ops.iter().enumerate() {
            apply(&mut doc, op);
            let mut fresh = doc.clone();
            fresh.set_formula_host(Arc::new(NoMembers));
            prop_assert_eq!(errors(&doc), errors(&fresh), "after step {}: {:?}", step, op);
            // Solving every formula again changes nothing.
            let relations = doc.relations(root);
            fresh
                .transact("all again", |tx| {
                    for r in &relations {
                        let params = &tx.document().get(r.node)?.params;
                        let Some(mut param) = params.get(&r.param).cloned() else {
                            continue;
                        };
                        param.comment = Some("again".to_owned());
                        tx.set_param(r.node, r.param.as_str(), param)?;
                    }
                    Ok(())
                })
                .unwrap();
            prop_assert_eq!(values(&doc), values(&fresh), "after step {}: {:?}", step, op);
        }
    }
}
