//! Scoped timers for the kernel benchmarks. Off unless [`enable`] is called; a
//! scope then costs one relaxed atomic load when off.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

static ON: AtomicBool = AtomicBool::new(false);
static TOTALS: Mutex<BTreeMap<&'static str, (Duration, u64)>> = Mutex::new(BTreeMap::new());

/// Switches the timers on or off for the whole process.
pub fn enable(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Time and calls per scope since the last call, and forgets them.
pub fn take() -> Vec<(&'static str, Duration, u64)> {
    let mut map = TOTALS.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut *map)
        .into_iter()
        .map(|(k, (d, n))| (k, d, n))
        .collect()
}

/// Times from its creation until it is dropped.
#[derive(Debug)]
pub struct Scope(Option<(&'static str, Instant)>);

/// A timer named `name`. Scopes may nest: each counts its whole time.
#[must_use]
pub fn scope(name: &'static str) -> Scope {
    Scope(ON.load(Ordering::Relaxed).then(|| (name, Instant::now())))
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some((name, start)) = self.0 {
            let mut map = TOTALS.lock().unwrap_or_else(PoisonError::into_inner);
            let e = map.entry(name).or_default();
            e.0 += start.elapsed();
            e.1 += 1;
        }
    }
}
