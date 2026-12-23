//! Data describing the action bar: workbenches -> sections -> command ids.

use serde::{Deserialize, Serialize};

/// One tab of the action bar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub label: String,
    /// Command ids, left to right.
    #[serde(default)]
    pub commands: Vec<String>,
}

impl Section {
    pub fn new(id: &str, label: &str, commands: &[&str]) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            commands: commands.iter().map(|c| (*c).to_owned()).collect(),
        }
    }
}

/// A workbench and its sections.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Workbench {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub sections: Vec<Section>,
}

/// The whole action-bar arrangement; users may edit it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActionBarLayout {
    #[serde(default)]
    pub workbenches: Vec<Workbench>,
}

impl ActionBarLayout {
    pub fn workbench(&self, id: &str) -> Option<&Workbench> {
        self.workbenches.iter().find(|w| w.id == id)
    }

    /// Add workbenches present in `factory` but missing here, so that a saved
    /// layout does not hide workbenches introduced by a newer version.
    pub fn merge_missing(&mut self, factory: &Self) {
        for bench in &factory.workbenches {
            if self.workbench(&bench.id).is_none() {
                self.workbenches.push(bench.clone());
            }
        }
    }

    /// Command ids used in the layout for which `known` returns false.
    pub fn unknown_commands(&self, known: impl Fn(&str) -> bool) -> Vec<String> {
        self.workbenches
            .iter()
            .flat_map(|w| &w.sections)
            .flat_map(|s| &s.commands)
            .filter(|c| !known(c))
            .cloned()
            .collect()
    }
}
