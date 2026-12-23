//! Upgrading documents written with older schema versions.
//!
//! A migration step receives the stored data as
//! `{"manifest": {...}, "tree": {...}}` and returns it in the next version's
//! shape. Steps are chained until the current version is reached.

use crate::error::{DocError, Result};
use serde_json::Value as Json;
use std::collections::BTreeMap;

/// Schema version written by this build.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Upgrades stored data by exactly one schema version.
pub type Migration = fn(Json) -> Result<Json>;

/// A chain of migration steps ending at a target version.
#[derive(Debug, Clone)]
pub struct Migrations {
    steps: BTreeMap<u32, Migration>,
    target: u32,
}

impl Default for Migrations {
    /// The chain shipped with this build. Version 1 is the first released
    /// schema, so there are no steps yet.
    fn default() -> Self {
        Self::new(CURRENT_SCHEMA_VERSION)
    }
}

impl Migrations {
    /// An empty chain leading to `target`.
    pub fn new(target: u32) -> Self {
        Self {
            steps: BTreeMap::new(),
            target,
        }
    }

    /// Adds the step from version `from` to `from + 1`.
    #[must_use]
    pub fn with_step(mut self, from: u32, step: Migration) -> Self {
        self.steps.insert(from, step);
        self
    }

    /// Version the chain leads to.
    pub fn target(&self) -> u32 {
        self.target
    }

    /// Brings `data` from version `from` to the target version.
    ///
    /// # Errors
    /// [`DocError::NewerSchema`], [`DocError::NoMigration`] or a step's error.
    pub fn apply(&self, from: u32, mut data: Json) -> Result<Json> {
        if from > self.target {
            return Err(DocError::NewerSchema {
                found: from,
                supported: self.target,
            });
        }
        for version in from..self.target {
            let step = self
                .steps
                .get(&version)
                .ok_or(DocError::NoMigration(version))?;
            data = step(data)?;
        }
        Ok(data)
    }
}
