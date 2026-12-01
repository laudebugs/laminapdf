//! The form's default resources (`/DR`): names may be added to a resource category and nothing
//! that exists may be changed. A name added restyles a field only when a `/DA` names it.

use std::collections::BTreeSet;

use laminapdf_cos::{Document as Cos, ObjRef, Object};

use super::judge::{by_key, same};

/// The resource categories (ISO 32000-2 Table 34) whose name maps may be extended.
const CATEGORIES: [&[u8]; 7] = [
    b"Font",
    b"XObject",
    b"ExtGState",
    b"ColorSpace",
    b"Pattern",
    b"Shading",
    b"Properties",
];

/// Whether `new` is `old` with names added: at `level` 0 the resource dictionary, whose categories
/// may be added and whose existing ones may gain names; at 1 a category's name map, whose
/// existing entries are as they were. The names added are pushed to `added`. Nothing deeper may
/// differ: a resource that exists is not extended.
pub(super) fn additions(new_cos: &Cos, old: &Object, new: &Object, level: u8, added: &mut Vec<Vec<u8>>) -> bool {
    let (Object::Dict(before), Object::Dict(now)) = (old, new) else {
        return false;
    };
    let (was, is) = (by_key(before), by_key(now));
    for (key, value) in before.iter() {
        let Some(other) = is.get(key.as_bytes()).copied() else {
            return false;
        };
        // Only a resource category's name map is extended; any other dictionary, direct or not,
        // is a resource that exists.
        let nested = level == 0
            && CATEGORIES.contains(&key.as_bytes())
            && matches!((value, other), (Object::Dict(_), Object::Dict(_)));
        let kept = if nested {
            additions(new_cos, value, other, 1, added)
        } else {
            same(value, other, 0)
        };
        if !kept {
            return false;
        }
    }
    for (key, value) in now.iter() {
        if was.contains_key(key.as_bytes()) {
            continue;
        }
        if level == 1 {
            added.push(key.as_bytes().to_vec());
        } else if CATEGORIES.contains(&key.as_bytes()) {
            // A category added: every name in it is added (an indirect one is read).
            let map = match value {
                Object::Ref(_) => new_cos.deref(value).map_or(Object::Null, |o| (*o).clone()),
                other => other.clone(),
            };
            let Object::Dict(map) = map else {
                return false;
            };
            added.extend(map.iter().map(|(k, _)| k.as_bytes().to_vec()));
        } else {
            return false;
        }
    }
    true
}

/// The resource names the `/DA`s use: `None` when there are too many to tell.
pub(super) type DaNames = Option<BTreeSet<Vec<u8>>>;

/// What reading the resource names the `/DA`s use may cost, in work units.
pub(super) const DA_UNITS: u64 = 200_000;

/// The `/DA` names of the file, read once for all the signatures of an analysis, and what that
/// cost and is not yet charged to the work counter.
#[derive(Default)]
pub(super) struct DaCache {
    names: Option<DaNames>,
    unpaid: u64,
}

impl DaCache {
    /// The names, read within `allowance` units the first time they are asked for.
    pub(super) fn names(&mut self, cos: &Cos, allowance: u64) -> &DaNames {
        self.names.get_or_insert_with(|| {
            let (names, spent) = da_names(cos, allowance);
            self.unpaid = spent;
            names
        })
    }

    /// The cost not yet charged.
    pub(super) const fn take_unpaid(&mut self) -> u64 {
        let unpaid = self.unpaid;
        self.unpaid = 0;
        unpaid
    }
}

/// The resource names any `/DA` of the form uses: the form's own and every field's (a field a
/// lock does not cover as well: a name that restyles any of them is held back, which is the
/// safe side), read within `allowance` units (a node, and a `/DA`'s bytes 64 to the unit, once
/// for each distinct string). `None` when that is not enough to tell. Also how many were spent.
pub(super) fn da_names(cos: &Cos, allowance: u64) -> (Option<BTreeSet<Vec<u8>>>, u64) {
    #[cfg(test)]
    super::live::da_read();
    let mut reader = Reader {
        cos,
        left: allowance,
        names: BTreeSet::new(),
        seen: BTreeSet::new(),
        read: BTreeSet::new(),
    };
    let form = cos
        .catalog()
        .ok()
        .and_then(|c| c.get("AcroForm").cloned())
        .and_then(|v| cos.deref(&v).ok().map(|o| (*o).clone()));
    let complete = match form {
        Some(Object::Dict(form)) => {
            form.get("DA").is_none_or(|da| reader.da(da)) && form.get("Fields").is_none_or(|f| reader.node(f, 0))
        }
        _ => true,
    };
    let spent = allowance - reader.left;
    (complete.then_some(reader.names), spent)
}

/// The most distinct names kept: a form uses a handful, and more is a flood.
const MAX_NAMES: usize = 4096;

/// The deepest direct nesting of fields followed.
const MAX_DEPTH: usize = 64;

struct Reader<'a> {
    cos: &'a Cos,
    left: u64,
    names: BTreeSet<Vec<u8>>,
    /// The objects followed, arrays too: each is read once.
    seen: BTreeSet<ObjRef>,
    /// The `/DA` strings read.
    read: BTreeSet<ObjRef>,
}

impl Reader<'_> {
    fn charge(&mut self, units: u64) -> bool {
        if let Some(left) = self.left.checked_sub(units) {
            self.left = left;
            true
        } else {
            self.left = 0;
            false
        }
    }

    /// One node of the field tree; `false` when the allowance ran out or it nests too deep.
    fn node(&mut self, item: &Object, depth: usize) -> bool {
        if depth > MAX_DEPTH || !self.charge(1) {
            return false;
        }
        let resolved;
        let object = if let Object::Ref(r) = item {
            if !self.seen.insert(*r) {
                return true;
            }
            let Ok(found) = self.cos.resolve(*r) else {
                return true;
            };
            resolved = found;
            &*resolved
        } else {
            item
        };
        match object {
            Object::Array(items) => items.iter().all(|i| self.node(i, depth + 1)),
            Object::Dict(field) => {
                field.get("DA").is_none_or(|da| self.da(da))
                    && field.get("Kids").is_none_or(|k| self.node(k, depth + 1))
            }
            _ => true,
        }
    }

    /// The names in a `/DA`: a string shared through a reference is read once.
    fn da(&mut self, da: &Object) -> bool {
        let resolved;
        let object = if let Object::Ref(r) = da {
            if !self.read.insert(*r) {
                return true;
            }
            let Ok(found) = self.cos.resolve(*r) else {
                return true;
            };
            resolved = found;
            &*resolved
        } else {
            da
        };
        let Object::String(s) = object else {
            return true;
        };
        if !self.charge(u64::try_from(s.bytes.len() / 64).unwrap_or(u64::MAX).saturating_add(1)) {
            return false;
        }
        names_in(&s.bytes, &mut self.names);
        self.names.len() <= MAX_NAMES
    }
}

/// The names in a default-appearance string: each `/Name` token, `#xx` escapes decoded.
fn names_in(da: &[u8], out: &mut BTreeSet<Vec<u8>>) {
    let mut rest = da.iter().copied().peekable();
    while let Some(b) = rest.next() {
        if b != b'/' {
            continue;
        }
        let mut name = Vec::new();
        while let Some(&b) = rest.peek() {
            if matches!(
                b,
                0 | 9 | 10 | 12 | 13 | 32 | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
            ) {
                break;
            }
            rest.next();
            if b == b'#' {
                let hex: Vec<u8> = rest.clone().take(2).collect();
                let decoded = core::str::from_utf8(&hex)
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                if let (2, Some(decoded)) = (hex.len(), decoded) {
                    rest.next();
                    rest.next();
                    name.push(decoded);
                    continue;
                }
            }
            name.push(b);
        }
        out.insert(name);
        if out.len() > MAX_NAMES {
            return;
        }
    }
}
