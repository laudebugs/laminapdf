//! What the cross-reference structure itself says: a file whose structure cannot be trusted is
//! never classified as allowed.

use std::collections::BTreeSet;
use std::rc::Rc;

use laminapdf_cos::{Document as Cos, ObjectLocation};

use super::walk::Work;
use super::{ChangeReason, RevisionChange};

/// The most appended bytes scanned for object bodies.
const MAX_SCAN: usize = 64 << 20;
/// The most object headers read in the appended bytes.
const MAX_HEADERS: usize = 100_000;
/// The most earlier revisions read as files of their own to find where their sections put objects.
const MAX_PREFIXES: usize = 256;

/// Where an earlier revision's own section puts the objects whose headers a scan of that
/// revision's bytes meets: all that is kept of the file as it ended there, so what is cached is
/// bounded by the headers in the file's bytes, never by what an index lists.
pub(super) struct Section {
    /// `(number, offset)` of each header the scan meets that the section puts where it is.
    in_place: BTreeSet<(u32, u64)>,
    /// How many cross-reference sections the file as it ended there chains through.
    chain: usize,
    /// The highest object number it lists.
    max_object: u32,
}

impl Section {
    /// How many objects it holds.
    #[cfg(test)]
    pub(super) fn entries(&self) -> usize {
        self.in_place.len()
    }

    /// What `prefix` (a file read as it ended at `end`) says of the headers in `bytes[start..end]`.
    pub(super) fn of(prefix: &Cos, bytes: &[u8], start: usize, end: usize) -> Self {
        let in_place = headers(bytes, start, end)
            .take(MAX_HEADERS)
            .filter(|(at, num)| {
                matches!(
                    prefix.object_location(*num),
                    Some(ObjectLocation::Offset { offset, .. }) if usize::try_from(offset) == Ok(*at)
                )
            })
            .filter_map(|(at, num)| Some((num, u64::try_from(at).ok()?)))
            .collect();
        Self {
            in_place,
            chain: prefix.xref_section_offsets().len(),
            max_object: prefix.max_object_number().unwrap_or(0),
        }
    }
}

/// How earlier revisions are read as files of their own: whether one is read already (then it
/// costs nothing again), and reading it (the end of the revision and where its bytes start).
pub(super) struct Opener<'a> {
    pub(super) known: &'a dyn Fn(usize) -> bool,
    pub(super) open: &'a dyn Fn(usize, usize) -> Option<Rc<Section>>,
}

/// What the structure says wrong of `new` (the whole file) with `old` (the signed revision, the
/// first `covers` bytes): damage repaired, a `/Prev` chain that skips the signed revision, and
/// object bodies appended that no cross-reference section lists.
pub(super) fn findings(
    old: &Cos,
    new: &Cos,
    bytes: &[u8],
    covers: usize,
    work: &mut Work,
    opener: &Opener<'_>,
) -> Vec<RevisionChange> {
    findings_with(old, new, bytes, covers, work, opener, MAX_HEADERS)
}

/// [`findings`] reading at most `max_headers` object headers in each revision.
pub(super) fn findings_with(
    old: &Cos,
    new: &Cos,
    bytes: &[u8],
    covers: usize,
    work: &mut Work,
    opener: &Opener<'_>,
    max_headers: usize,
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
    out.extend(unlisted(new, bytes, covers, work, opener, max_headers));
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
    opener: &Opener<'_>,
    max_headers: usize,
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
        let region = start;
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
        let earlier: Option<Rc<Section>> = if index == last {
            None
        } else if (opener.known)(end) {
            (opener.open)(end, region)
        } else if prefixes < MAX_PREFIXES && work.charge(u64::try_from(end / 4096 + 1).unwrap_or(u64::MAX)) {
            prefixes += 1;
            let read = (opener.open)(end, region);
            // Reading the chain of sections costs a unit for each section and one for each 16
            // objects they list.
            let (sections, listed) = read.as_ref().map_or((0, 0), |p| (p.chain, p.max_object));
            if !work.charge(
                u64::try_from(sections)
                    .unwrap_or(u64::MAX)
                    .saturating_add(u64::from(listed) / 16 + 1),
            ) {
                out.push(RevisionChange::new(None, ChangeReason::LimitReached));
                break;
            }
            read
        } else {
            out.push(RevisionChange::new(None, ChangeReason::LimitReached));
            continue;
        };
        // A revision whose file cannot be read as it ended there says nothing of where it put its
        // objects: that is not the newest revision's answer.
        if index != last && earlier.is_none() {
            out.push(RevisionChange::new(None, ChangeReason::Unreadable));
            continue;
        }
        let mut met = headers(bytes, from, end)
            .take(max_headers.saturating_add(1))
            .collect::<Vec<_>>();
        if met.len() > max_headers {
            // The rest is not read: that is said, not left out.
            met.truncate(max_headers);
            out.push(RevisionChange::new(None, ChangeReason::LimitReached));
        }
        for (at, num) in met {
            let listed = revision.in_use.binary_search(&num).is_ok();
            let in_place = match &earlier {
                Some(section) => section.in_place.contains(&(num, at as u64)),
                None => matches!(
                    new.object_location(num),
                    Some(ObjectLocation::Offset { offset, .. }) if usize::try_from(offset) == Ok(at)
                ),
            };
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
        // Backwards from `obj`: white space (a comment is white space too), the generation,
        // white space, the number, the start of the line.
        let ws_gen = gap(bytes.get(..at)?);
        let gen_end = at.checked_sub(ws_gen)?;
        let gen_digits = trailing(bytes.get(..gen_end)?, |b| b.is_ascii_digit());
        let ws_end = gen_end.checked_sub(gen_digits)?;
        let ws = gap(bytes.get(..ws_end)?);
        let num_end = ws_end.checked_sub(ws)?;
        let num_digits = trailing(bytes.get(..num_end)?, |b| b.is_ascii_digit());
        if ws_gen == 0 || gen_digits == 0 || ws == 0 || num_digits == 0 {
            return None;
        }
        let start = num_end - num_digits;
        // Leading zeros are no part of the number: `0000000000005` is object 5.
        let significant = bytes.get(start..num_end)?.iter().skip_while(|b| **b == b'0').count();
        if significant > 10 {
            return None;
        }
        let line_start = start == 0 || bytes.get(start - 1).is_some_and(|b| is_boundary(*b));
        if !line_start || start < from {
            return None;
        }
        let num: u32 = core::str::from_utf8(bytes.get(start..num_end)?).ok()?.parse().ok()?;
        Some((start, num))
    })
}

/// How many bytes at the end of `bytes` are white space or comments: a `%` to the end of its
/// line is white space to a reader, so `5 %x` then a line break and `0 obj` is a header.
fn gap(bytes: &[u8]) -> usize {
    let mut end = bytes.len();
    loop {
        let before = bytes.get(..end).unwrap_or_default();
        let spaces = trailing(before, is_space);
        let text = before.get(..end - spaces).unwrap_or_default();
        let broke_line = before
            .get(end - spaces..)
            .is_some_and(|gap| gap.iter().any(|b| matches!(b, b'\n' | b'\r')));
        end -= spaces;
        if !broke_line {
            return bytes.len() - end;
        }
        // The line before the break may end in a comment.
        let line = text
            .iter()
            .rposition(|b| matches!(b, b'\n' | b'\r'))
            .map_or(0, |p| p + 1);
        match text.get(line..).and_then(|l| l.iter().position(|b| *b == b'%')) {
            Some(percent) => end = line + percent,
            None => return bytes.len() - end,
        }
    }
}

/// How many bytes at the end of `bytes` satisfy `keep`.
fn trailing(bytes: &[u8], keep: impl Fn(u8) -> bool) -> usize {
    bytes.iter().rev().take_while(|b| keep(**b)).count()
}

/// What may come before a header for a reader that rebuilds the index: PDF white space and the
/// delimiters that end a token (ISO 32000-2 §7.2.3), `%` aside (it starts a comment).
const fn is_boundary(b: u8) -> bool {
    matches!(
        b,
        0 | 9 | 10 | 12 | 13 | 32 | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/'
    )
}

/// PDF white space.
const fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
