//! Computing the formulas that are out of date, in dependency order.

use std::collections::{BTreeSet, HashMap};

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_expr::{Kind, Options, components, cycle_path, evaluate_with};

use super::index::{Index, Item};
use super::{FormulaHost, expr_value, param_type};
use crate::document::Document;
use crate::node::NodeId;
use crate::value::{Param, Value};

#[derive(Default)]
pub(crate) struct Solved {
    /// Parameters whose value changes; empty when only checking.
    pub updates: Vec<(NodeId, String, Value)>,
    /// Formulas that were looked at.
    pub formulas: BTreeSet<usize>,
    /// Nodes with a driven member among them.
    pub members: BTreeSet<NodeId>,
}

/// A formula result as a stored value of the same sort as `old`.
fn stored(old: &Value, value: mf_expr::Value) -> Result<Value, Msg> {
    let number = value.number;
    Ok(match old {
        Value::Length(_) => Value::Length(number),
        Value::Angle(_) => Value::Angle(number),
        Value::Real(_) => Value::Real(number),
        Value::Int(_) => Value::Int(number as i64),
        Value::Bool(_) => Value::Bool(number != 0.0),
        Value::Text(_) if value.kind == Kind::String => Value::Text(value.text.unwrap_or_default()),
        Value::Quantity { dimension, .. } => Value::Quantity {
            number,
            dimension: *dimension,
        },
        _ => return Err(msg!("doc.formula.not_drivable")),
    })
}

/// Longest text a formula may produce.
const MAX_RESULT_TEXT: usize = 4096;

struct Solver<'a> {
    doc: &'a Document,
    index: &'a Index,
    host: Option<&'a dyn FormulaHost>,
    /// Values computed in this run.
    current: HashMap<usize, Value>,
    options: Options,
}

impl Solver<'_> {
    fn param(&self, item: &Item) -> Option<&Param> {
        self.doc.node(item.node)?.params.get(&item.key)
    }

    fn value(&self, at: usize) -> Option<&Value> {
        if let Some(value) = self.current.get(&at) {
            return Some(value);
        }
        let item = self.index.item(at)?;
        self.param(item).map(|p| &p.value).or(item.held.as_ref())
    }

    fn evaluate(&self, item: &Item, param: &Param) -> Result<Value, Msg> {
        let formula = item
            .formula
            .as_ref()
            .ok_or_else(|| msg!("doc.formula.none"))?;
        let expr = formula.parsed.as_ref().as_ref().map_err(Clone::clone)?;
        let lookup = |name: &str| {
            let form = formula.refs.get(name)?;
            expr_value(self.value(form.item)?)
        };
        let result = evaluate_with(expr, &lookup, &self.options).map_err(|e| e.msg())?;
        let ty = param_type(&param.value).ok_or_else(|| msg!("doc.formula.not_drivable"))?;
        let leaf = item
            .leaves
            .first()
            .map_or(item.key.as_str(), String::as_str);
        let result = ty
            .accept(leaf, result, &self.options)
            .map_err(|e| e.msg())?;
        let value = stored(&param.value, result)?;
        if let Some(v) = value.as_number() {
            let typed = |v: f64| match value {
                Value::Length(_) => Arg::Length(v),
                Value::Angle(_) => Arg::Angle(v),
                _ => Arg::Number(v),
            };
            if let Some(min) = param.min.filter(|&m| v < m) {
                return Err(msg!(
                    "doc.formula.below",
                    value = typed(v),
                    limit = typed(min)
                ));
            }
            if let Some(max) = param.max.filter(|&m| v > m) {
                return Err(msg!(
                    "doc.formula.above",
                    value = typed(v),
                    limit = typed(max)
                ));
            }
        }
        if let Value::Text(t) = &value
            && t.len() > MAX_RESULT_TEXT
        {
            return Err(msg!("doc.formula.text_long"));
        }
        if item.member
            && let (Some(host), Some(node)) = (self.host, self.doc.node(item.node))
        {
            host.check(node, &item.key, &value)?;
        }
        Ok(value)
    }
}

/// The start of a formula, for messages.
fn shown(text: &str) -> String {
    const MOST: usize = 120;
    match text.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

impl Document {
    /// Solves the pending formulas and everything downstream of them. With
    /// `apply`, later formulas see the new values of earlier ones and the
    /// changes are returned; without, stored values are used throughout.
    pub(crate) fn solve_pending(&mut self, apply: bool) -> Solved {
        let mut solved = Solved::default();
        let Some(mut index) = self.formulas.index.take() else {
            return solved;
        };
        let mut stack: Vec<usize> = std::mem::take(&mut index.pending).into_iter().collect();
        let mut affected = BTreeSet::new();
        let mut seen = BTreeSet::new();
        while let Some(at) = stack.pop() {
            if seen.insert(at) {
                if index.item(at).is_some_and(|i| i.formula.is_some()) {
                    affected.insert(at);
                }
                stack.extend(index.users(at));
            }
        }
        // Node and parameter order, so that messages do not depend on history.
        let mut order: Vec<(NodeId, usize, usize)> = affected
            .iter()
            .filter_map(|&at| {
                let item = index.item(at)?;
                let params = &self.node(item.node)?.params;
                Some((item.node, params.index_of(&item.key)?, at))
            })
            .collect();
        order.sort_unstable();
        let order: Vec<usize> = order.into_iter().map(|o| o.2).collect();
        let number: HashMap<usize, usize> =
            order.iter().enumerate().map(|(n, &at)| (at, n)).collect();
        let mut errors = std::mem::take(&mut self.formulas.errors);
        for item in order.iter().filter_map(|&at| index.item(at)) {
            errors.remove(&(item.node, item.key.clone()));
        }
        let deps: Vec<Vec<usize>> = order
            .iter()
            .map(|&at| {
                let formula = index.item(at).and_then(|i| i.formula.as_ref());
                let mut d: Vec<usize> = formula.map_or_else(Vec::new, |f| {
                    f.refs
                        .values()
                        .filter_map(|r| number.get(&r.item).copied())
                        .collect()
                });
                d.sort_unstable();
                d.dedup();
                d
            })
            .collect();
        let mut evaluations = 0;
        let mut failures = Vec::new();
        let mut solver = Solver {
            doc: self,
            index: &index,
            host: self.formulas.host.as_deref(),
            current: HashMap::new(),
            options: Options::default(),
        };
        for component in components(&deps) {
            let cyclic =
                component.len() > 1 || component.first().is_some_and(|&v| deps[v].contains(&v));
            let cycle = cyclic.then(|| {
                let path = cycle_path(&deps, &component);
                let mut names: Vec<String> = path
                    .iter()
                    .take(8)
                    .map(|&f| index.label(order[f]))
                    .collect();
                if path.len() > 8 {
                    names.push("...".to_owned());
                }
                names.extend(path.first().map(|&f| index.label(order[f])));
                msg!("doc.formula.cycle", cycle = names.join(" -> "))
            });
            for &f in &component {
                let at = order[f];
                let Some(item) = index.item(at) else { continue };
                let (Some(formula), Some(param)) = (&item.formula, solver.param(item)) else {
                    continue;
                };
                // The first failed formula this one reads, in the same order.
                let blocked = || {
                    formula
                        .refs
                        .values()
                        .filter_map(|r| {
                            let used = index.item(r.item)?;
                            used.formula.as_ref()?;
                            let params = &self.node(used.node)?.params;
                            errors
                                .contains_key(&(used.node, used.key.clone()))
                                .then_some((used.node, params.index_of(&used.key), r.item))
                        })
                        .min()
                        .map(|(.., d)| msg!("doc.formula.failed_dependency", path = index.label(d)))
                };
                let result = if item.leaves.is_empty() {
                    Err(msg!("doc.formula.no_dimension"))
                } else if let Some(why) = formula.broken.as_ref().or(cycle.as_ref()) {
                    Err(why.clone())
                } else if let Some(why) = blocked() {
                    Err(why)
                } else {
                    evaluations += 1;
                    solver.evaluate(item, param)
                };
                if item.member {
                    solved.members.insert(item.node);
                }
                match result {
                    Ok(value) => {
                        if apply && value != param.value {
                            solved
                                .updates
                                .push((item.node, item.key.clone(), value.clone()));
                            solver.current.insert(at, value);
                        }
                    }
                    Err(why) => {
                        let text = param.expr.as_deref().unwrap_or_default();
                        let why = msg!(
                            "doc.formula.of",
                            path = index.label(at),
                            formula = shown(text),
                            cause = why
                        );
                        // Recorded at once for the formulas that read this one,
                        // and remembered below.
                        errors.insert(
                            (item.node, item.key.clone()),
                            why.render(&self.units.number_format()),
                        );
                        failures.push(why);
                    }
                }
            }
        }
        for why in &failures {
            self.say(why);
        }
        self.formulas.errors = errors;
        self.formulas.evaluations += evaluations;
        self.formulas.index = Some(index);
        solved.formulas = affected;
        solved
    }
}
