//! `/DSS` data may be added to and never dropped or swapped: the validator reads the evidence
//! from the file as it is now. What the signed revision's `/DSS` holds is compared with the file's
//! by content, not by object number (a tool may write the same arrays again as new objects), and
//! every node read is charged to the work counter, once: shared objects are read once.

use std::collections::BTreeMap;

use laminapdf_cos::{Document as Cos, Object};
use sha2::{Digest, Sha256};

use super::walk::Work;

/// The deepest nesting a value is followed to.
const MAX_DEPTH: usize = 48;

/// What comparing the two `/DSS` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    /// Everything the signed revision's `/DSS` held is still there.
    Yes,
    /// Something was dropped, changed or swapped.
    No,
    /// The work limit was reached before it could be told.
    Limit,
}

type Print = [u8; 32];

/// A document's values by the digest of their content.
struct Prints<'a> {
    cos: &'a Cos,
    memo: BTreeMap<u32, Option<Print>>,
}

impl<'a> Prints<'a> {
    const fn new(cos: &'a Cos) -> Self {
        Self {
            cos,
            memo: BTreeMap::new(),
        }
    }

    /// The digest of `value`, references followed: equal content gives equal digests whatever
    /// objects hold it. `None` when it is too deep, or the limit is reached.
    fn of(&mut self, value: &Object, work: &mut Work, depth: usize) -> Option<Print> {
        if depth > MAX_DEPTH || !work.charge(1) {
            return None;
        }
        let mut hash = Sha256::new();
        match value {
            Object::Ref(r) => {
                if let Some(known) = self.memo.get(&r.num) {
                    return *known;
                }
                // A cycle or an unreadable object has a digest of its own.
                self.memo.insert(r.num, Some([0; 32]));
                let found = match self.cos.resolve(*r) {
                    Ok(target) => self.of(&target, work, depth + 1),
                    Err(_) => Some([1; 32]),
                };
                self.memo.insert(r.num, found);
                return found;
            }
            Object::Array(items) => {
                hash.update(b"[");
                for item in items {
                    hash.update(self.of(item, work, depth + 1)?);
                }
            }
            Object::Dict(d) => {
                hash.update(b"<");
                self.dict(&mut hash, d, work, depth)?;
            }
            Object::Stream(s) => {
                hash.update(b"S");
                self.dict(&mut hash, &s.dict, work, depth)?;
                if !work.charge(u64::try_from(s.data.len() / 64).unwrap_or(u64::MAX)) {
                    return None;
                }
                hash.update(Sha256::digest(&s.data));
            }
            other => {
                hash.update(b"v");
                hash.update(other.to_bytes());
            }
        }
        Some(hash.finalize().into())
    }

    /// A dictionary's entries in key order; a stream's `/Length` is its data's, not its content.
    fn dict(&mut self, hash: &mut Sha256, d: &laminapdf_cos::Dict, work: &mut Work, depth: usize) -> Option<()> {
        let mut entries: Vec<_> = d.iter().filter(|(k, _)| k.as_bytes() != b"Length").collect();
        entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        for (key, value) in entries {
            hash.update(key.as_bytes());
            hash.update(self.of(value, work, depth + 1)?);
        }
        Some(())
    }
}

/// Whether everything the signed revision's `/DSS` holds is in the file's: each dictionary key
/// still there, each array item (by content) still among the array's, each stream the same.
pub(super) fn preserved(old: &Cos, new: &Cos, work: &mut Work) -> Kept {
    let root = |cos: &Cos| {
        cos.catalog()
            .ok()
            .and_then(|c| c.get("DSS").cloned())
            .and_then(|v| cos.deref(&v).ok().map(|r| (*r).clone()))
    };
    let Some(before) = root(old).filter(|v| !matches!(v, Object::Null)) else {
        return Kept::Yes;
    };
    let Some(now) = root(new) else {
        return Kept::No;
    };
    let (mut was, mut is) = (Prints::new(old), Prints::new(new));
    compare(&mut was, &mut is, &before, &now, work, 0)
}

/// `before` against `now`: dictionaries key by key, arrays by the digests of their items,
/// anything else by digest.
fn compare(
    was: &mut Prints<'_>,
    is: &mut Prints<'_>,
    before: &Object,
    now: &Object,
    work: &mut Work,
    depth: usize,
) -> Kept {
    if depth > MAX_DEPTH || !work.charge(1) {
        return Kept::Limit;
    }
    let (Ok(before), Ok(now)) = (was.cos.deref(before), is.cos.deref(now)) else {
        return Kept::No;
    };
    match (&*before, &*now) {
        (Object::Dict(a), Object::Dict(b)) => {
            for (key, value) in a.iter() {
                let Some(other) = b.iter().find(|(k, _)| k.as_bytes() == key.as_bytes()).map(|(_, v)| v) else {
                    return Kept::No;
                };
                match compare(was, is, value, other, work, depth + 1) {
                    Kept::Yes => {}
                    other => return other,
                }
            }
            Kept::Yes
        }
        (Object::Array(a), Object::Array(b)) => {
            let mut have = Vec::with_capacity(b.len());
            for item in b {
                match is.of(item, work, depth + 1) {
                    Some(print) => have.push(print),
                    None => return Kept::Limit,
                }
            }
            have.sort_unstable();
            for item in a {
                let Some(print) = was.of(item, work, depth + 1) else {
                    return Kept::Limit;
                };
                if have.binary_search(&print).is_err() {
                    return Kept::No;
                }
            }
            Kept::Yes
        }
        _ => match (was.of(&before, work, depth + 1), is.of(&now, work, depth + 1)) {
            (Some(a), Some(b)) if a == b => Kept::Yes,
            (Some(_), Some(_)) => Kept::No,
            _ => Kept::Limit,
        },
    }
}
