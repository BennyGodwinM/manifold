//! The evaluation cache: results by a hash of everything an evaluator can see.
//!
//! A result is found again whenever a node is asked to compute something it has
//! computed before: undo and redo, a value set back, suppression switched off
//! again, a feature moved there and back. The cache is bounded by the bytes its
//! results are estimated to take; the least recently used go first, and a miss
//! only means computing again.

use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hasher};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::rebuild::Output;
use mf_diag::msg::Msg;

/// Default bytes of cached results kept per document.
pub const DEFAULT_CACHE_BUDGET: usize = 512 << 20;
/// Bytes counted for an entry besides its result.
const ENTRY_BYTES: usize = 128;

/// Two independent hashes side by side: 128 bits.
struct Hash128(DefaultHasher, DefaultHasher);

impl io::Write for Hash128 {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf);
        self.1.write(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Hash of the JSON form of a value; `None` if it cannot be written.
pub(crate) fn hash_of<T: Serialize + ?Sized>(value: &T) -> Option<u128> {
    let mut second = DefaultHasher::new();
    second.write_u8(1);
    let mut h = io::BufWriter::new(Hash128(DefaultHasher::new(), second));
    serde_json::to_writer(&mut h, value).ok()?;
    let h = h.into_inner().ok()?;
    Some((u128::from(h.0.finish()) << 64) | u128::from(h.1.finish()))
}

/// What a lookup finds.
#[derive(Clone)]
pub(crate) struct Cached {
    pub result: Result<Output, Msg>,
    /// Identity of the result: what dependents hash in place of it.
    pub stamp: u128,
}

struct Entry {
    cached: Cached,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
struct Table {
    entries: HashMap<u128, Entry>,
    /// Keys by when they were last used.
    ages: BTreeMap<u64, u128>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

impl Table {
    fn trim(&mut self) {
        while self.bytes > self.budget {
            let Some((_, key)) = self.ages.pop_first() else {
                break;
            };
            if let Some(e) = self.entries.remove(&key) {
                self.bytes -= e.bytes;
            }
        }
    }
}

/// The cache of one document, shared with its clones: entries are found by
/// content, so they are right for any of them.
#[derive(Clone)]
pub(crate) struct EvalCache(Arc<Mutex<Table>>);

impl Default for EvalCache {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Table {
            budget: DEFAULT_CACHE_BUDGET,
            ..Table::default()
        })))
    }
}

impl EvalCache {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, key: u128) -> Option<Cached> {
        let mut t = self.table();
        let t = &mut *t;
        t.clock += 1;
        let entry = t.entries.get_mut(&key)?;
        t.ages.remove(&entry.used);
        entry.used = t.clock;
        t.ages.insert(t.clock, key);
        Some(entry.cached.clone())
    }

    /// Adds a result that takes about `weight` bytes.
    pub fn put(&self, key: u128, cached: Cached, weight: usize) {
        let mut t = self.table();
        t.clock += 1;
        let used = t.clock;
        let bytes = weight.saturating_add(ENTRY_BYTES);
        if let Some(old) = t.entries.remove(&key) {
            t.bytes -= old.bytes;
            t.ages.remove(&old.used);
        }
        if bytes > t.budget {
            return;
        }
        t.bytes += bytes;
        t.ages.insert(used, key);
        t.entries.insert(
            key,
            Entry {
                cached,
                bytes,
                used,
            },
        );
        t.trim();
    }

    pub fn set_budget(&self, bytes: usize) {
        let mut t = self.table();
        t.budget = bytes;
        t.trim();
    }

    pub fn clear(&self) {
        let mut t = self.table();
        t.entries.clear();
        t.ages.clear();
        t.bytes = 0;
    }

    /// Entries held and the bytes counted for them.
    pub fn size(&self) -> (usize, usize) {
        let t = self.table();
        (t.entries.len(), t.bytes)
    }
}
