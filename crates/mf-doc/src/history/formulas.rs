//! The formula side of a transaction: renaming, rewriting and solving.

use std::collections::BTreeSet;

use super::Transaction;
use crate::document::Change;
use crate::error::{DocError, Result};
use crate::node::NodeId;
use crate::value::Value;

impl Transaction<'_> {
    /// Renames a parameter in place and rewrites the formulas that use it.
    ///
    /// # Errors
    /// Unknown node or parameter, an unusable or taken name, or a formula
    /// that could not name the parameter any more.
    pub fn rename_param(&mut self, id: NodeId, old: &str, new: &str) -> Result<()> {
        let node = self.doc.get(id)?;
        let unknown = || DocError::UnknownParam {
            node: id,
            name: old.to_owned(),
        };
        let index = node.params.index_of(old).ok_or_else(unknown)?;
        let param = node.params.get(old).cloned().ok_or_else(unknown)?;
        if old == new {
            return Ok(());
        }
        if node.params.get(new).is_some() {
            return Err(DocError::InvalidValue(mf_diag::msg!(
                "doc.value.name_taken",
                name = new
            )));
        }
        self.keeping_names(Some((id, old, new)), |tx| {
            tx.run(Change::SetParam {
                id,
                name: old.to_owned(),
                param: None,
                index,
            })?;
            tx.run(Change::SetParam {
                id,
                name: new.to_owned(),
                param: Some(param),
                index,
            })
        })
    }

    /// Runs `edit`, then rewrites every formula whose names it changed.
    /// `renamed` is a parameter the edit gives another name.
    pub(super) fn keeping_names(
        &mut self,
        renamed: Option<(NodeId, &str, &str)>,
        edit: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        self.doc.sync_formulas();
        edit(self)?;
        if let Some((id, old, new)) = renamed {
            self.doc.rekey_formula(id, old, new);
        }
        let rebound = self.doc.sync_formulas();
        for (id, name, param) in self.doc.rewritten(&rebound)? {
            let index = self.doc.get(id)?.params.len();
            self.run(Change::SetParam {
                id,
                name,
                param: Some(param),
                index,
            })?;
        }
        Ok(())
    }

    /// Brings formula-driven values up to date as part of this transaction.
    /// Only the formulas downstream of what changed are computed.
    pub(super) fn settle(&mut self) -> Result<()> {
        self.doc.sync_formulas();
        let mut done = BTreeSet::new();
        // Writing sketch data can move values that other formulas read, so
        // look again; the bound only matters for a chain through many sketches.
        for _ in 0..8 {
            let solved = self.doc.solve_pending(true);
            for (id, name, value) in solved.updates {
                self.drive(id, name, value)?;
            }
            let mut refused = Vec::new();
            for (id, result) in self.doc.member_writes(&solved.members) {
                match result {
                    Ok(params) => {
                        for (name, value) in params {
                            self.drive(id, name, value)?;
                        }
                    }
                    Err((name, message)) => refused.push(((id, name), message)),
                }
            }
            done.extend(solved.formulas);
            self.doc.sync_formulas();
            for (at, why) in refused {
                let text = self.doc.say(&why);
                self.doc.formulas.errors.insert(at, text);
            }
            if !self.doc.has_pending_formulas(&done) {
                break;
            }
        }
        Ok(())
    }

    fn drive(&mut self, id: NodeId, name: String, value: Value) -> Result<()> {
        if let Some(mut param) = self.doc.get(id)?.params.get(&name).cloned() {
            param.value = value;
            self.set_param(id, name, param)?;
        }
        Ok(())
    }
}
