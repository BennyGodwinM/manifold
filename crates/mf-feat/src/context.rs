//! Settings that evaluators see besides the document: what a session takes from
//! the user's settings. Shared with the registry, so that a change reaches the
//! evaluators already handed out.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{PoisonError, RwLock};

use mf_ops::BooleanOptions;

use crate::pattern::DEFAULT_MAX_PATTERN_INSTANCES;
use crate::range::DEFAULT_MODELLING_RANGE;
use crate::refs::DEFAULT_REFERENCE_MARGIN;
use crate::tools::Tools;

#[derive(Debug)]
pub(crate) struct Context {
    /// Bits of the re-attach ratio of sub-shape references.
    margin: AtomicU64,
    boolean: RwLock<BooleanOptions>,
    /// Most instances one pattern may have.
    max_instances: AtomicUsize,
    /// Bits of the half extent of the modelling range.
    range: AtomicU64,
    /// The solids of features, for patterns and mirrors.
    pub(crate) tools: Tools,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            margin: AtomicU64::new(DEFAULT_REFERENCE_MARGIN.to_bits()),
            boolean: RwLock::new(BooleanOptions {
                merge_faces: true,
                ..BooleanOptions::default()
            }),
            max_instances: AtomicUsize::new(DEFAULT_MAX_PATTERN_INSTANCES),
            range: AtomicU64::new(DEFAULT_MODELLING_RANGE.to_bits()),
            tools: Tools::default(),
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

    pub(crate) fn max_instances(&self) -> usize {
        self.max_instances.load(Ordering::Relaxed)
    }

    pub(crate) fn set_max_instances(&self, max: usize) {
        self.max_instances.store(max, Ordering::Relaxed);
    }

    pub(crate) fn range(&self) -> f64 {
        f64::from_bits(self.range.load(Ordering::Relaxed))
    }

    pub(crate) fn set_range(&self, range: f64) {
        if range > 0.0 {
            self.range.store(range.to_bits(), Ordering::Relaxed);
        }
    }

    pub(crate) fn boolean(&self) -> BooleanOptions {
        *self.boolean.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set_boolean(&self, options: BooleanOptions) {
        *self.boolean.write().unwrap_or_else(PoisonError::into_inner) = options;
    }
}
