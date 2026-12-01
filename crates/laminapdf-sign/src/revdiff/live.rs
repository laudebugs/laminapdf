//! How many documents are open at once, for the tests that hold the analysis to a few.

use std::cell::Cell;

thread_local! {
    static LIVE: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
    static LISTS: Cell<usize> = const { Cell::new(0) };
    static DA_READS: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn reset() {
    LIVE.with(|c| c.set(0));
    PEAK.with(|c| c.set(0));
    LISTS.with(|c| c.set(0));
    DA_READS.with(|c| c.set(0));
}

/// How many times the form's `/DA` names were read since `reset`.
pub(super) fn da_reads() -> usize {
    DA_READS.with(Cell::get)
}

pub(super) fn da_read() {
    DA_READS.with(|c| c.set(c.get() + 1));
}

/// How many arrays of fields were judged since `reset`.
pub(super) fn lists_judged() -> usize {
    LISTS.with(Cell::get)
}

pub(super) fn list_judged() {
    LISTS.with(|c| c.set(c.get() + 1));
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
