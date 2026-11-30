//! The form's default resources (`/DR`): names may be added to a resource category and nothing
//! that exists may be changed. A name added restyles a field only when a `/DA` names it.

use std::collections::BTreeSet;

use laminapdf_cos::{Document as Cos, Object};

use super::judge::{by_key, inherited, same};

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

/// The most fields read for the names their `/DA`s use.
const MAX_FIELDS: usize = 100_000;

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
        let nested = level == 0 && matches!((value, other), (Object::Dict(_), Object::Dict(_)));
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

/// The resource names the form's own `/DA` and its fields' name (`/Name` operands), or `None`
/// when there are too many fields to tell.
pub(super) fn da_names(cos: &Cos) -> Option<BTreeSet<Vec<u8>>> {
    let mut names = BTreeSet::new();
    let form = cos
        .catalog()
        .ok()
        .and_then(|c| c.get("AcroForm").cloned())
        .and_then(|v| cos.deref(&v).ok().map(|o| (*o).clone()));
    let Some(Object::Dict(form)) = form else {
        return Some(names);
    };
    if let Some(da) = inherited(cos, &form, "DA") {
        names_in(&da, &mut names);
    }
    let mut seen = BTreeSet::new();
    let mut stack: Vec<Object> = form.get("Fields").cloned().into_iter().collect();
    while let Some(item) = stack.pop() {
        let Ok(object) = cos.deref(&item) else {
            continue;
        };
        if let Object::Array(items) = &*object {
            stack.extend(items.iter().cloned());
            continue;
        }
        if let Object::Ref(r) = item
            && !seen.insert(r.num)
        {
            continue;
        }
        if seen.len() > MAX_FIELDS {
            return None;
        }
        if let Object::Dict(field) = &*object {
            if let Some(da) = field.get("DA") {
                let da = cos.deref(da).map_or(Object::Null, |o| (*o).clone());
                names_in(&da, &mut names);
            }
            stack.extend(field.get("Kids").cloned());
        }
    }
    Some(names)
}

/// The names in a default-appearance string: each `/Name` token, `#xx` escapes decoded.
fn names_in(da: &Object, out: &mut BTreeSet<Vec<u8>>) {
    let Object::String(s) = da else {
        return;
    };
    let mut rest = s.bytes.iter().copied().peekable();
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
    }
}
