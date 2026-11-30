//! How many documents are open at once, for the tests that hold the analysis to a few.

use std::cell::Cell;

thread_local! {
    static LIVE: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn reset() {
    LIVE.with(|c| c.set(0));
    PEAK.with(|c| c.set(0));
}

pub(super) fn peak() -> usize {
    PEAK.with(Cell::get)
}

pub(super) fn opened() {
    let now = LIVE.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    PEAK.with(|p| p.set(p.get().max(now)));
}

pub(super) fn closed() {
    LIVE.with(|c| c.set(c.get().saturating_sub(1)));
}
