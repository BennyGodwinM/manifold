//! Which way the last operation of this thread went, for tests.

use std::cell::Cell;

thread_local! {
    static LAST: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Records that an operation was done locally (`None`), or why the whole of it
/// had to run.
pub(crate) fn note(whole: Option<&'static str>) {
    LAST.set(whole);
}

/// Why the last operation of this thread was not done locally; `None` where it
/// was.
pub fn last() -> Option<&'static str> {
    LAST.get()
}
