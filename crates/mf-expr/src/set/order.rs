//! Dependency order and circular definitions.

use super::{Cycle, ParameterSet};
use crate::graph;
use std::collections::HashMap;
use std::sync::Arc;

impl ParameterSet {
    /// The given parameters as a graph: their ids and, by position in that list,
    /// which of them each depends on.
    pub(super) fn graph(&self, ids: &[usize]) -> Vec<Vec<usize>> {
        let position: HashMap<usize, usize> =
            ids.iter().enumerate().map(|(at, &id)| (id, at)).collect();
        ids.iter()
            .map(|&id| {
                let Some(Some(entry)) = self.slots.get(id) else {
                    return Vec::new();
                };
                entry
                    .references
                    .iter()
                    .filter_map(|n| position.get(self.ids.get(n)?).copied())
                    .collect()
            })
            .collect()
    }

    fn name_of(&self, id: usize) -> String {
        match self.slots.get(id) {
            Some(Some(entry)) => entry.name.clone(),
            _ => String::new(),
        }
    }

    /// The cycle of a component, if it is one.
    pub(super) fn cycle_of(
        &self,
        ids: &[usize],
        deps: &[Vec<usize>],
        component: &[usize],
    ) -> Option<Cycle> {
        let cyclic = component.len() > 1
            || component
                .first()
                .is_some_and(|&v| deps.get(v).is_some_and(|d| d.contains(&v)));
        cyclic.then(|| {
            let path = graph::cycle_path(deps, component);
            Cycle(Arc::new(
                path.iter()
                    .filter_map(|&at| ids.get(at))
                    .map(|&id| self.name_of(id))
                    .collect(),
            ))
        })
    }

    /// Names in an order in which each follows everything it uses, or the first
    /// circular definition found.
    pub fn order(&self) -> Result<Vec<&str>, Cycle> {
        let ids: Vec<usize> = (0..self.slots.len())
            .filter(|&id| matches!(self.slots.get(id), Some(Some(_))))
            .collect();
        let deps = self.graph(&ids);
        let mut out = Vec::with_capacity(ids.len());
        for component in graph::components(&deps) {
            if let Some(cycle) = self.cycle_of(&ids, &deps, &component) {
                return Err(cycle);
            }
            out.extend(component.iter().filter_map(|&at| {
                let entry = self.slots.get(*ids.get(at)?)?.as_ref()?;
                Some(entry.name.as_str())
            }));
        }
        Ok(out)
    }
}
