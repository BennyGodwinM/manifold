//! Formulas: parameters computed from other parameters.
//!
//! A [`crate::Param`] with `expr` set is driven: its `value` is the last good
//! result. Formulas are solved as the last step of every transaction, so the
//! values they produce are recorded (and undone) with the edit that caused
//! them, and only nodes whose values really changed become dirty. The
//! dependencies are between single parameters, not between nodes: a feature
//! may use a dimension of its own sketch without that being a cycle.
//!
//! A formula that cannot be computed (unknown name, cycle, wrong dimension,
//! out of range) leaves the old value in place and is listed in
//! [`Document::formula_error`]. These states are derived, not stored.
//!
//! Names are CATIA style: `PartBody\Pad.1\length`, the tree path below the
//! root and then the parameter. Leading path segments may be left out while
//! the rest stays unique (`Pad.1\length`), and a parameter of a
//! [`PARAMETERS_KIND`] node may be named alone (`Width`).

mod index;
mod names;
mod rewrite;
mod solve;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use mf_diag::msg::Msg;
use mf_expr::{Dimension, ParamType};

pub(crate) use index::Touch;
use index::{Index, Rebound};

use crate::document::{Document, Tolerance};
use crate::node::{Node, NodeId};
use crate::value::Value;

/// Kind key of a node holding user parameters.
pub const PARAMETERS_KIND: &str = "know.parameters";
/// Start of the parameter that drives a named quantity inside a node's data,
/// such as a sketch dimension: `dim.5`.
pub const MEMBER_PREFIX: &str = "dim.";
/// Start of the parameter that names such a quantity: `dimname.5`.
pub const MEMBER_NAME_PREFIX: &str = "dimname.";

/// A quantity held inside a node's data that formulas can name.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// Name of the parameter that drives it, starting [`MEMBER_PREFIX`].
    pub key: String,
    /// What formulas may call it, the stable name first.
    pub names: Vec<String>,
    /// Its value in the data.
    pub value: Value,
}

/// Knows what is inside the data of nodes, which the document does not.
pub trait FormulaHost: Send + Sync {
    /// Whether nodes of this kind hold quantities.
    fn hosts(&self, kind: &str) -> bool;

    /// The quantities inside `node`.
    fn members(&self, node: &Node) -> Vec<Member>;

    /// Whether the quantity `key` of `node` can take `value`.
    ///
    /// # Errors
    /// Why not.
    fn check(&self, node: &Node, key: &str, value: &Value) -> std::result::Result<(), Msg>;

    /// The parameters of `node` to change so that its data holds these
    /// values; empty if it does already.
    ///
    /// # Errors
    /// Why the data cannot take them.
    fn write(
        &self,
        node: &Node,
        values: &[(String, Value)],
        tolerance: Tolerance,
    ) -> std::result::Result<Vec<(String, Value)>, Msg>;
}

/// One formula, for listing.
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    /// Node holding the driven parameter.
    pub node: NodeId,
    /// Parameter name.
    pub param: String,
    /// Path of the parameter as a formula would write it.
    pub path: String,
    /// The formula as stored.
    pub formula: String,
    /// Its last good value.
    pub value: Value,
    /// Why it is not up to date.
    pub error: Option<String>,
}

/// The formula state of a document.
#[derive(Clone, Default)]
pub(crate) struct Formulas {
    pub(crate) errors: BTreeMap<(NodeId, String), String>,
    host: Option<Arc<dyn FormulaHost>>,
    /// Built once the document has a formula, then kept up to date.
    index: Option<Index>,
    /// Changes the index has not heard of yet.
    log: Vec<Touch>,
    /// A formula arrived while there was no index.
    wanted: bool,
    evaluations: u64,
}

impl Formulas {
    /// Notes a change; `formula` if it may have brought one in.
    pub(crate) fn touch(&mut self, touch: Touch, formula: bool) {
        if self.index.is_some() {
            self.log.push(touch);
        } else {
            self.wanted |= formula;
        }
    }
}

impl fmt::Debug for Formulas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Formulas")
            .field("errors", &self.errors)
            .finish_non_exhaustive()
    }
}

/// The formula type of a stored value; `None` for values formulas cannot use.
pub fn param_type(value: &Value) -> Option<ParamType> {
    Some(match value {
        Value::Length(_) => ParamType::Length,
        Value::Angle(_) => ParamType::Angle,
        Value::Real(_) => ParamType::Real,
        Value::Int(_) => ParamType::Integer,
        Value::Bool(_) => ParamType::Boolean,
        Value::Text(_) => ParamType::String,
        Value::Quantity { dimension, .. } => ParamType::Quantity(Dimension(*dimension)),
        _ => return None,
    })
}

/// The stored value as a formula sees it.
pub fn expr_value(value: &Value) -> Option<mf_expr::Value> {
    Some(match value {
        Value::Length(v) => mf_expr::Value::length(*v),
        Value::Angle(v) => mf_expr::Value::angle(*v),
        Value::Real(v) => mf_expr::Value::real(*v),
        Value::Int(v) => mf_expr::Value::integer(*v),
        Value::Bool(v) => mf_expr::Value::boolean(*v),
        Value::Text(v) => mf_expr::Value::string(v.as_str()),
        Value::Quantity { number, dimension } => {
            mf_expr::Value::quantity(*number, Dimension(*dimension))
        }
        _ => return None,
    })
}

impl Document {
    /// Tells the document what is inside the data of its nodes, and checks
    /// the formulas again. A setup step, not an edit.
    pub fn set_formula_host(&mut self, host: Arc<dyn FormulaHost>) {
        self.formulas.host = Some(host);
        self.check_formulas();
    }

    /// How many formulas have been evaluated since the document was opened.
    pub fn formula_evaluations(&self) -> u64 {
        self.formulas.evaluations
    }

    /// Every formula that is not up to date, in node order.
    pub fn formula_errors(&self) -> impl Iterator<Item = (NodeId, &str, &str)> {
        self.formulas
            .errors
            .iter()
            .map(|((id, name), why)| (*id, name.as_str(), why.as_str()))
    }

    /// Why the formula of a parameter is not up to date.
    pub fn formula_error(&self, node: NodeId, param: &str) -> Option<&str> {
        self.formulas
            .errors
            .get(&(node, param.to_owned()))
            .map(String::as_str)
    }

    /// The first formula error of a node, in parameter order of the names.
    pub fn node_formula_error(&self, node: NodeId) -> Option<&str> {
        self.formulas
            .errors
            .range((node, String::new())..)
            .next()
            .filter(|((id, _), _)| *id == node)
            .map(|(_, m)| m.as_str())
    }

    /// Every formula below (and on) `under`, in node and parameter order.
    pub fn relations(&self, under: NodeId) -> Vec<Relation> {
        let mut inside = BTreeSet::new();
        let mut stack = vec![under];
        while let Some(id) = stack.pop() {
            if let Some(node) = self.node(id) {
                inside.insert(id);
                stack.extend(node.children.iter().copied());
            }
        }
        let mut out = Vec::new();
        for node in inside.iter().filter_map(|&id| self.node(id)) {
            for (name, param) in node.params.iter() {
                let Some(formula) = &param.expr else { continue };
                out.push(Relation {
                    node: node.id,
                    param: name.to_owned(),
                    path: self.parameter_path(node.id, name),
                    formula: formula.clone(),
                    value: param.value.clone(),
                    error: self.formula_error(node.id, name).map(str::to_owned),
                });
            }
        }
        out
    }

    /// Recomputes which formulas are in error, leaving every value alone.
    pub(crate) fn check_formulas(&mut self) {
        self.formulas.index = None;
        self.formulas.log.clear();
        self.formulas.errors.clear();
        self.formulas.wanted = self
            .nodes
            .values()
            .any(|n| n.params.iter().any(|(_, p)| p.expr.is_some()));
        self.sync_formulas();
        self.solve_pending(false);
    }

    /// Checks the formulas downstream of what was just put back.
    pub(crate) fn recheck_formulas(&mut self) {
        self.sync_formulas();
        self.solve_pending(false);
    }

    /// Takes the changes made so far into the name table; says which
    /// formulas now read their names differently.
    pub(crate) fn sync_formulas(&mut self) -> Rebound {
        let mut rebound = Vec::new();
        let host = self.formulas.host.clone();
        let mut index = match self.formulas.index.take() {
            Some(mut index) => {
                if !self.formulas.log.is_empty() {
                    let log = std::mem::take(&mut self.formulas.log);
                    rebound = index.update(self, host.as_deref(), log);
                }
                index
            }
            None if self.formulas.wanted => {
                self.formulas.wanted = false;
                Index::build(self, host.as_deref())
            }
            None => return rebound,
        };
        for (node, key, at) in index.relabelled.drain(..) {
            if self.formulas.errors.remove(&(node, key)).is_some() {
                index.pending.insert(at);
            }
        }
        for key in index.cleared.drain(..) {
            self.formulas.errors.remove(&key);
        }
        self.formulas.index = Some(index);
        rebound
    }

    /// Whether anything outside `done` waits to be solved; what is inside it
    /// is dropped, having just been computed.
    pub(crate) fn has_pending_formulas(&mut self, done: &BTreeSet<usize>) -> bool {
        self.formulas.index.as_mut().is_some_and(|index| {
            index.pending.retain(|at| !done.contains(at));
            !index.pending.is_empty()
        })
    }

    /// Follows a parameter that changed its name.
    pub(crate) fn rekey_formula(&mut self, node: NodeId, old: &str, new: &str) {
        if let Some(index) = &mut self.formulas.index {
            index.rekey(node, old, new);
        }
    }

    /// The parameter changes each of these nodes needs for its driven
    /// quantities, or the quantity and reason it cannot take them.
    #[allow(clippy::type_complexity)]
    pub(crate) fn member_writes(
        &self,
        nodes: &BTreeSet<NodeId>,
    ) -> Vec<(
        NodeId,
        std::result::Result<Vec<(String, Value)>, (String, Msg)>,
    )> {
        let Some(host) = &self.formulas.host else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for node in nodes.iter().filter_map(|&id| self.node(id)) {
            let values: Vec<(String, Value)> = node
                .params
                .iter()
                .filter(|(name, p)| name.starts_with(MEMBER_PREFIX) && p.expr.is_some())
                .map(|(name, p)| (name.to_owned(), p.value.clone()))
                .collect();
            let Some((first, _)) = values.first() else {
                continue;
            };
            match host.write(node, &values, self.tolerance) {
                Ok(params) if params.is_empty() => {}
                Ok(params) => out.push((node.id, Ok(params))),
                Err(message) => out.push((node.id, Err((first.clone(), message)))),
            }
        }
        out
    }
}
