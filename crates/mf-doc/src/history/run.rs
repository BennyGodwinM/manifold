//! Running, undoing and redoing transactions.

use super::{Entry, Transaction};
use crate::document::{Change, Document, NewEdges};
use crate::error::Result;
use crate::node::NodeId;
use crate::value::Value;

impl Document {
    /// Runs `f` as one undoable step called `name`.
    ///
    /// A transaction that changes nothing is not recorded.
    ///
    /// # Errors
    /// Whatever `f` returns; the document is then as it was before.
    pub fn transact<T>(
        &mut self,
        name: impl Into<String>,
        f: impl FnOnce(&mut Transaction<'_>) -> Result<T>,
    ) -> Result<T> {
        self.cache_log = Some(Vec::new());
        let mut tx = Transaction {
            doc: self,
            inverses: Vec::new(),
        };
        let mut result = f(&mut tx);
        if result.is_ok()
            && !tx.inverses.is_empty()
            && let Err(e) = tx.settle()
        {
            result = Err(e);
        }
        let inverses = std::mem::take(&mut tx.inverses);
        match &result {
            Ok(_) if !inverses.is_empty() => {
                self.history.redo.clear();
                self.history.push_undo(Entry {
                    name: name.into(),
                    inverses,
                });
                self.revision += 1;
            }
            Ok(_) => {}
            Err(_) => {
                self.revert(inverses);
                self.restore_cache(0);
                self.recheck_formulas();
            }
        }
        self.cache_log = None;
        result
    }

    /// Applies inverses newest first and returns their inverses in turn.
    fn revert(&mut self, inverses: Vec<Change>) -> Vec<Change> {
        let mut edges = NewEdges::new();
        inverses
            .into_iter()
            .rev()
            .map(|c| {
                edges.clear();
                self.apply(c, &mut edges)
            })
            .collect()
    }

    /// Undoes the latest step and returns its name.
    pub fn undo(&mut self) -> Option<String> {
        let entry = self.history.undo.pop_back()?;
        let inverses = self.revert(entry.inverses);
        self.history.redo.push(Entry {
            name: entry.name.clone(),
            inverses,
        });
        self.recheck_formulas();
        self.revision += 1;
        Some(entry.name)
    }

    /// Redoes the latest undone step and returns its name.
    pub fn redo(&mut self) -> Option<String> {
        let entry = self.history.redo.pop()?;
        let inverses = self.revert(entry.inverses);
        self.history.push_undo(Entry {
            name: entry.name.clone(),
            inverses,
        });
        self.recheck_formulas();
        self.revision += 1;
        Some(entry.name)
    }

    /// Writes new position hints into sub-shape references, after a rebuild
    /// found where the sub-shapes now are. A hint only chooses between
    /// candidates, and the new one lies on the sub-shape just chosen, so no
    /// node becomes dirty. With `join_last_step` the change belongs to the
    /// latest undo step, so that undoing that step restores the old hint; it
    /// is never a step of its own. Each update names a node, a parameter, the
    /// index of the reference in a list (0 for a single one) and the hint.
    pub fn refresh_hints(
        &mut self,
        updates: &[(NodeId, String, usize, [f64; 3])],
        join_last_step: bool,
    ) {
        let mut inverses = Vec::new();
        for (id, name, item, hint) in updates {
            if !hint.iter().all(|v| v.is_finite()) {
                continue;
            }
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            let Some(index) = node.params.index_of(name) else {
                continue;
            };
            let Some(old) = node.params.get(name).cloned() else {
                continue;
            };
            let mut new = old.clone();
            match &mut new.value {
                Value::SubShape(r) => r.hint = *hint,
                Value::SubShapes(list) | Value::ValuedSubShapes { list, .. } => {
                    list.set_hint(*item, *hint);
                }
                _ => continue,
            }
            node.params.insert(name.clone(), new);
            self.records.touched.insert(*id);
            self.rekey_result(*id);
            inverses.push(Change::SetParam {
                id: *id,
                name: name.clone(),
                param: Some(old),
                index,
            });
        }
        if join_last_step && let Some(entry) = self.history.undo.back_mut() {
            entry.inverses.extend(inverses);
        }
    }

    /// Names of the steps that can be undone, most recent first.
    pub fn undo_stack_names(&self) -> Vec<&str> {
        self.history
            .undo
            .iter()
            .rev()
            .map(|e| e.name.as_str())
            .collect()
    }

    /// Names of the steps that can be redone, next one first.
    pub fn redo_stack_names(&self) -> Vec<&str> {
        self.history
            .redo
            .iter()
            .rev()
            .map(|e| e.name.as_str())
            .collect()
    }

    /// Maximum number of undo steps kept.
    pub fn undo_depth(&self) -> usize {
        self.history.depth
    }

    /// Sets the undo depth limit; the oldest steps beyond it are dropped.
    /// Zero disables undo.
    pub fn set_undo_depth(&mut self, depth: usize) {
        self.history.depth = depth;
        while self.history.undo.len() > depth {
            self.history.undo.pop_front();
        }
    }

    /// Forgets all undo and redo steps.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }
}
