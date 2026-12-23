//! Settings that evaluators see besides the document: what a session takes from
//! the user's settings. Shared with the registry, so that a change reaches the
//! evaluators already handed out.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

use mf_ops::BooleanOptions;

use crate::refs::DEFAULT_REFERENCE_MARGIN;

#[derive(Debug)]
pub(crate) struct Context {
    /// Bits of the re-attach ratio of sub-shape references.
    margin: AtomicU64,
    boolean: RwLock<BooleanOptions>,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            margin: AtomicU64::new(DEFAULT_REFERENCE_MARGIN.to_bits()),
            boolean: RwLock::default(),
        }
    }
}

impl Context {
    pub(crate) fn reference_margin(&self) -> f64 {
        f64::from_bits(self.margin.load(Ordering::Relaxed))
    }

    /// Values below 1 count as 1.
    pub(crate) fn set_reference_margin(&self, margin: f64) {
        self.margin
            .store(margin.max(1.0).to_bits(), Ordering::Relaxed);
    }

    pub(crate) fn boolean(&self) -> BooleanOptions {
        *self.boolean.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set_boolean(&self, options: BooleanOptions) {
        *self.boolean.write().unwrap_or_else(PoisonError::into_inner) = options;
    }
}
