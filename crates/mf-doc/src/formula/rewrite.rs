//! Keeping formulas pointing at the same parameters when names change, and
//! keeping what they point at from being removed.

use std::collections::{HashMap, HashSet};

use mf_expr::{Expr, Options, parse};

use super::index::Rebound;
use crate::document::Document;
use crate::error::{DocError, Result};
use crate::node::NodeId;
use crate::value::Param;

impl Document {
    /// The parameters whose formula text must change so that it means what it
    /// did before the names moved.
    pub(crate) fn rewritten(&self, rebound: &Rebound) -> Result<Vec<(NodeId, String, Param)>> {
        let Some(index) = &self.formulas.index else {
            return Ok(Vec::new());
        };
        let options = Options::default();
        let mut out = Vec::new();
        for (at, refs) in rebound {
            let Some(owner) = index.item(*at) else {
                continue;
            };
            let Some(param) = self.node(owner.node).and_then(|n| n.params.get(&owner.key)) else {
                continue;
            };
            let Some(text) = &param.expr else { continue };
            let mut changes = HashMap::new();
            for (written, &form) in refs {
                if index.item(form.item).is_none() {
                    continue;
                }
                let name = index
                    .name(form)
                    .filter(|n| !n.chars().any(|c| c == '`' || c.is_control()))
                    .ok_or_else(|| {
                        DocError::InvalidValue(format!(
                            "the formula of {} could not name '{written}' any more; names used \
                             in formulas must be unique and without backquotes",
                            self.parameter_path(owner.node, &owner.key)
                        ))
                    })?;
                if &name != written {
                    changes.insert(written.clone(), name);
                }
            }
            if changes.is_empty() {
                continue;
            }
            let Ok(mut expr) = parse(text, &options) else {
                continue;
            };
            replace(&mut expr, &changes);
            let text = expr.to_string();
            if text.len() > options.max_len {
                return Err(DocError::InvalidValue(
                    "a formula would become too long".to_owned(),
                ));
            }
            let mut param = param.clone();
            param.expr = Some(text);
            out.push((owner.node, owner.key.clone(), param));
        }
        out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        Ok(out)
    }

    /// The paths of the formulas using an item, other than its own and those
    /// of nodes in `leaving`.
    fn users_of(&self, at: usize, leaving: &HashSet<NodeId>) -> Vec<String> {
        let Some(index) = &self.formulas.index else {
            return Vec::new();
        };
        let mut users: Vec<String> = index
            .users(at)
            .filter(|&u| u != at)
            .filter_map(|u| index.item(u))
            .filter(|i| !leaving.contains(&i.node))
            .map(|i| self.parameter_path(i.node, &i.key))
            .collect();
        users.sort();
        users.dedup();
        users
    }

    /// The paths of the formulas that use a parameter or quantity.
    pub fn formula_users(&self, node: NodeId, param: &str) -> Vec<String> {
        let at = self
            .formulas
            .index
            .as_ref()
            .and_then(|i| i.find(node, param));
        at.map_or_else(Vec::new, |at| self.users_of(at, &HashSet::new()))
    }

    pub(crate) fn refuse_removal_of_param(&mut self, node: NodeId, param: &str) -> Result<()> {
        self.sync_formulas();
        let users = self.formula_users(node, param);
        if users.is_empty() {
            return Ok(());
        }
        Err(DocError::Referenced {
            what: self.parameter_path(node, param),
            users,
        })
    }

    /// Refuses to remove `doomed` (listed in `order`) while formulas outside
    /// use it.
    pub(crate) fn refuse_removal_of_referenced(
        &mut self,
        doomed: &HashSet<NodeId>,
        order: &[NodeId],
    ) -> Result<()> {
        self.sync_formulas();
        let Some(index) = &self.formulas.index else {
            return Ok(());
        };
        for &node in order {
            let mut users: Vec<String> = index
                .slots(node)
                .flat_map(|at| self.users_of(at, doomed))
                .collect();
            if !users.is_empty() {
                users.sort();
                users.dedup();
                return Err(DocError::Referenced {
                    what: self.get(node)?.name.clone(),
                    users,
                });
            }
        }
        Ok(())
    }
}

/// Renames several names at once, so that swapped names do not run together.
fn replace(expr: &mut Expr, changes: &HashMap<String, String>) {
    // No parsed name holds a control character, so these cannot collide.
    let place = |i: usize| format!("\u{1}{i}");
    let ordered: Vec<(&String, &String)> = changes.iter().collect();
    for (i, (old, _)) in ordered.iter().enumerate() {
        expr.rename(old, &place(i));
    }
    for (i, (_, new)) in ordered.iter().enumerate() {
        expr.rename(&place(i), new);
    }
}
