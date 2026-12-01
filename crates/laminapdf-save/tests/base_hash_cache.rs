//! A viewer saves a copy at every redraw, and an incremental save hashes its whole base for
//! `/ID[1]`: the hash state is kept per base, so only the first copy of a base reads it (#834),
//! and the bytes are the same as without the cache.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use common::save::{editable, set_title, two_pages};
use laminapdf_cos::{ByteSource, OpenOptions, SourceError};
use laminapdf_save::{Save as _, SaveOptions};

/// A source without an in-memory slice that counts the bytes asked of it.
struct Counting {
    data: Vec<u8>,
    read: AtomicU64,
}

impl ByteSource for Counting {
    fn len(&self) -> u64 {
        u64::try_from(self.data.len()).unwrap()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, SourceError> {
        let n = laminapdf_test_fixtures::read_at(&self.data, offset, buf);
        self.read.fetch_add(u64::try_from(n).unwrap(), Ordering::Relaxed);
        Ok(n)
    }
}

fn copy(doc: &mut laminapdf_ops::Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_copy(&mut out, &SaveOptions::new()).unwrap();
    out
}

#[test]
fn only_the_first_copy_of_a_base_reads_it() {
    let base = two_pages();
    let source = Arc::new(Counting {
        data: base.clone(),
        read: AtomicU64::new(0),
    });
    let mut doc =
        laminapdf_ops::Document::open(Arc::clone(&source) as Arc<dyn ByteSource>, OpenOptions::default()).unwrap();
    set_title(&mut doc, "First");
    let before = source.read.load(Ordering::Relaxed);
    let first = copy(&mut doc);
    let first_reads = source.read.load(Ordering::Relaxed) - before;
    set_title(&mut doc, "Second");
    let before = source.read.load(Ordering::Relaxed);
    let second = copy(&mut doc);
    let second_reads = source.read.load(Ordering::Relaxed) - before;
    // The first copy reads the base to hash it and again to copy it into its output.
    assert!(first_reads >= 2 * u64::try_from(base.len()).unwrap(), "{first_reads}");
    // The second one only copies it.
    assert!(second_reads < first_reads, "{second_reads} vs {first_reads}");
    assert_ne!(first, second);
}

#[test]
fn a_kept_hash_gives_the_bytes_a_fresh_one_does() {
    let base = two_pages();
    let mut kept = editable(&base);
    set_title(&mut kept, "Same");
    copy(&mut kept);
    set_title(&mut kept, "Other");
    // Same changes on a document with its own source: the first copy of that source.
    let mut fresh = editable(&base);
    set_title(&mut fresh, "Same");
    set_title(&mut fresh, "Other");
    assert_eq!(copy(&mut kept), copy(&mut fresh));
}
