//! What the cross-reference structure itself says: a file whose structure cannot be trusted is
//! never classified as allowed.

use laminapdf_cos::{Document as Cos, ObjectLocation};

use super::walk::Work;
use super::{ChangeReason, RevisionChange};

/// The most appended bytes scanned for object bodies.
const MAX_SCAN: usize = 64 << 20;
/// The most object headers read in the appended bytes.
const MAX_HEADERS: usize = 100_000;
/// The most earlier revisions read as files of their own to find where their sections put objects.
const MAX_PREFIXES: usize = 64;

/// What the structure says wrong of `new` (the whole file) with `old` (the signed revision, the
/// first `covers` bytes): damage repaired, a `/Prev` chain that skips the signed revision, and
/// object bodies appended that no cross-reference section lists.
pub(super) fn findings(
    old: &Cos,
    new: &Cos,
    bytes: &[u8],
    covers: usize,
    work: &mut Work,
    opener: &dyn Fn(usize) -> Option<Cos>,
) -> Vec<RevisionChange> {
    let mut out = Vec::new();
    if old.was_repaired() || new.was_repaired() {
        out.push(RevisionChange::new(None, ChangeReason::Repaired));
        // Where a revision ends is a guess: nothing below can be relied on.
        return out;
    }
    let chain = new.xref_section_offsets();
    if old
        .xref_section_offsets()
        .iter()
        .any(|section| !chain.contains(section))
    {
        out.push(RevisionChange::new(None, ChangeReason::PrevSkipsSignedRevision));
    }
    out.extend(unlisted(new, bytes, covers, work, opener));
    out
}

/// Object bodies (`n g obj` at the start of a line) in the appended bytes that the revision they
/// sit in does not list, and, in the newest revision, that are not where the section puts the
/// object. A viewer that rebuilds a damaged file's index by scanning takes the last body it
/// finds, so an unlisted one is how content shows that the index does not.
fn unlisted(
    new: &Cos,
    bytes: &[u8],
    covers: usize,
    work: &mut Work,
    opener: &dyn Fn(usize) -> Option<Cos>,
) -> Vec<RevisionChange> {
    let Ok(revisions) = new.revision_index() else {
        return vec![RevisionChange::new(None, ChangeReason::Unreadable)];
    };
    if revisions.is_empty() {
        return vec![RevisionChange::new(None, ChangeReason::Unreadable)];
    }
    // Reading the revision index is work: one unit for each 16 objects it lists.
    let listed: usize = revisions.iter().map(|r| r.in_use.len()).sum();
    if !work.charge(u64::try_from(listed / 16 + revisions.len()).unwrap_or(u64::MAX)) {
        return vec![RevisionChange::new(None, ChangeReason::LimitReached)];
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut scanned = 0usize;
    let mut prefixes = 0usize;
    let last = revisions.len().saturating_sub(1);
    for (index, revision) in revisions.iter().enumerate() {
        let end = usize::try_from(revision.end).unwrap_or(usize::MAX).min(bytes.len());
        let from = start.max(covers);
        start = end;
        if end <= from {
            continue;
        }
        scanned = scanned.saturating_add(end - from);
        if scanned > MAX_SCAN || !work.charge(u64::try_from((end - from) / 64).unwrap_or(u64::MAX)) {
            out.push(RevisionChange::new(None, ChangeReason::LimitReached));
            break;
        }
        // Where this revision's own section puts each object: the newest revision's is the
        // file's; an earlier one's is read from the file as it ended there.
        let earlier = if index == last {
            None
        } else if prefixes < MAX_PREFIXES
            && work.charge(u64::try_from(revision.in_use.len() / 16 + 1).unwrap_or(u64::MAX))
        {
            prefixes += 1;
            opener(end)
        } else {
            out.push(RevisionChange::new(None, ChangeReason::LimitReached));
            continue;
        };
        let section = earlier.as_ref().unwrap_or(new);
        for (at, num) in headers(bytes, from, end).take(MAX_HEADERS) {
            let listed = revision.in_use.binary_search(&num).is_ok();
            let in_place = matches!(
                section.object_location(num),
                Some(ObjectLocation::Offset { offset, .. }) if usize::try_from(offset) == Ok(at)
            );
            if !listed || !in_place {
                out.push(RevisionChange::new(Some(num), ChangeReason::UnlistedObject));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The `(offset, number)` of each `n g obj` header that starts a line in `bytes[from..end]`.
fn headers(bytes: &[u8], from: usize, end: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
    let region = bytes.get(from..end).unwrap_or_default();
    region.windows(3).enumerate().filter_map(move |(i, w)| {
        if w != b"obj" {
            return None;
        }
        let at = from + i;
        // Backwards from `obj`: white space, the generation, white space, the number, the start
        // of the line.
        let ws_gen = trailing(bytes.get(..at)?, is_space);
        let gen_end = at.checked_sub(ws_gen)?;
        let gen_digits = trailing(bytes.get(..gen_end)?, |b| b.is_ascii_digit());
        let ws_end = gen_end.checked_sub(gen_digits)?;
        let ws = trailing(bytes.get(..ws_end)?, is_space);
        let num_end = ws_end.checked_sub(ws)?;
        let num_digits = trailing(bytes.get(..num_end)?, |b| b.is_ascii_digit());
        if ws_gen == 0 || gen_digits == 0 || ws == 0 || num_digits == 0 || num_digits > 10 {
            return None;
        }
        let start = num_end - num_digits;
        let line_start = start == 0 || bytes.get(start - 1).is_some_and(|b| is_space(*b));
        if !line_start || start < from {
            return None;
        }
        let num: u32 = core::str::from_utf8(bytes.get(start..num_end)?).ok()?.parse().ok()?;
        Some((start, num))
    })
}

/// How many bytes at the end of `bytes` satisfy `keep`.
fn trailing(bytes: &[u8], keep: impl Fn(u8) -> bool) -> usize {
    bytes.iter().rev().take_while(|b| keep(**b)).count()
}

/// PDF white space (ISO 32000-2 §7.2.3), which a reader that rebuilds the index skips before a header.
const fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
