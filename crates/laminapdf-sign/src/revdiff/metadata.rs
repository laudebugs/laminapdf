//! The document's metadata: the document information (the trailer's `/Info`), the XMP stream the
//! catalog's `/Metadata` names, and the catalog's `/Version`. A change confined to them is
//! permitted at every level, `/P 1` included (decided by the owner, #894); these rules keep it
//! confined:
//!
//! * only the document information dictionary and the XMP stream are metadata: an object they
//!   name is judged as anything else a viewer follows (pyHanko reads it so too), and so is a root
//!   that is reached any other way too (a page, a font, a content stream, a field);
//! * a metadata root that is moved or rewritten must name what it is for (the document
//!   information a dictionary, the XMP a stream whose bytes are written as they are or deflated
//!   once, an identity crypt filter allowed first) and nothing reached otherwise: anything else
//!   is a catalog change;
//! * a `/Version` may be raised to a version that exists, never lowered, removed or garbled.
//!
//! Nothing here decodes a stream or runs anything an XMP packet holds: its bytes are compared.

use std::collections::BTreeSet;

use laminapdf_cos::{Dict, Document as Cos, ObjRef, Object};

use super::analyse::identical;
use super::context::Ctx;
use super::walk::{Walked, Work};
use super::{ChangeReason, RevisionChange};

/// The PDF versions there are (ISO 32000-2 §7.2.3 and Table 29), oldest first.
const VERSIONS: [&[u8]; 9] = [b"1.0", b"1.1", b"1.2", b"1.3", b"1.4", b"1.5", b"1.6", b"1.7", b"2.0"];

/// The stream dictionary keys that put an XMP stream's bytes in another file.
const ELSEWHERE: [&str; 3] = ["F", "FFilter", "FDecodeParms"];

/// Where `version` stands among [`VERSIONS`]; `None` when it is none of them.
fn rank(version: &[u8]) -> Option<usize> {
    VERSIONS.iter().position(|v| *v == version)
}

/// A `/Version` value's rank: a name written in place, and a version there is.
fn rank_of(value: Option<&Object>) -> Option<usize> {
    match value {
        Some(Object::Name(n)) => rank(n.as_bytes()),
        _ => None,
    }
}

/// What a change of the catalog's `/Version` from `old` to `new` is: metadata when the new value
/// is a version name, written in place, no lower than what the signed file declared (its
/// header's version, or its own `/Version` when that is higher); a catalog change when it is
/// lowered, removed, or anything else.
pub(super) fn version_reason(signed: &Cos, old: Option<&Object>, new: Option<&Object>) -> ChangeReason {
    let header = signed.header_version().and_then(|h| rank(h.as_bytes()));
    let declared = header.max(rank_of(old));
    match rank_of(new) {
        Some(now) if declared.is_none_or(|was| now >= was) => ChangeReason::MetadataChanged,
        _ => ChangeReason::CatalogChanged,
    }
}

/// What a change of the catalog's `/Metadata` entry is: metadata when it is removed or names an
/// object (what that object is, [`findings`] judges); a direct value is no stream.
pub(super) const fn metadata_entry_reason(new: Option<&Object>) -> ChangeReason {
    match new {
        None | Some(Object::Ref(_)) => ChangeReason::MetadataChanged,
        Some(_) => ChangeReason::CatalogChanged,
    }
}

/// A metadata root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    /// The trailer's `/Info`.
    Info,
    /// The catalog's `/Metadata`.
    Xmp,
}

/// The object `kind` names in `cos`.
fn root(cos: &Cos, kind: Root) -> Option<ObjRef> {
    match kind {
        Root::Info => cos.trailer().get("Info").and_then(Object::as_ref),
        Root::Xmp => cos.catalog().ok()?.get("Metadata").and_then(Object::as_ref),
    }
}

/// The objects the metadata roots of `old` and `new` name.
pub(super) fn roots(old: &Cos, new: &Cos) -> Vec<u32> {
    [Root::Info, Root::Xmp]
        .into_iter()
        .flat_map(|kind| [root(old, kind), root(new, kind)])
        .flatten()
        .map(|r| r.num)
        .collect()
}

/// Of the objects `walks` reach through the metadata, and of `roots`, the ones they also reach
/// in another context, or name through an edge they do not follow (the form's `/CO`): those are
/// not metadata. Reading the pairs again is charged, one unit for
/// each 64.
pub(super) fn shared(walks: &[&Walked], roots: &[u32], work: &mut Work) -> BTreeSet<u32> {
    let reached = || walks.iter().flat_map(|w| w.reached.iter());
    let meta: BTreeSet<u32> = reached()
        .filter(|i| i.ctx == Ctx::Meta)
        .map(|i| i.num)
        .chain(roots.iter().copied())
        .collect();
    if meta.is_empty() {
        return meta;
    }
    let pairs: usize = walks.iter().map(|w| w.reached.len() + w.unfollowed.len()).sum();
    work.charge(u64::try_from(pairs / 64).unwrap_or(u64::MAX).saturating_add(1));
    let unfollowed = walks.iter().flat_map(|w| w.unfollowed.iter().copied());
    reached()
        .filter(|i| i.ctx != Ctx::Meta)
        .map(|i| i.num)
        .chain(unfollowed)
        .filter(|num| meta.contains(num))
        .collect()
}

/// Whether `object` is what a `kind` root names: the document information a dictionary; the
/// XMP a stream held in the file whose bytes are as written or deflated once ([`plain`]).
fn fits(kind: Root, object: &Object) -> bool {
    match (kind, object) {
        (Root::Info, Object::Dict(_)) => true,
        (Root::Xmp, Object::Stream(s)) => plain(&s.dict) && !ELSEWHERE.iter().any(|k| s.dict.contains_key(k)),
        _ => false,
    }
}

/// Whether a stream's filters leave its bytes as written or deflate them once: no filter, or
/// `/FlateDecode` with no parameters, each after an optional identity crypt filter (`/Crypt`
/// whose parameters name `/Identity` or no filter; pyHanko writes it on the XMP of an encrypted
/// file whose metadata is in the clear).
fn plain(dict: &Dict) -> bool {
    let list = |value: Option<&Object>| -> Vec<Object> {
        match value {
            None => Vec::new(),
            Some(Object::Array(items)) => items.clone(),
            Some(one) => vec![one.clone()],
        }
    };
    let (filters, parms) = (list(dict.get("Filter")), list(dict.get("DecodeParms")));
    let is = |o: &Object, filter: &[u8]| matches!(o, Object::Name(n) if n.as_bytes() == filter);
    let none = |i: usize| parms.get(i).is_none_or(|p| matches!(p, Object::Null));
    let identity = |i: usize| none(i) || parms.get(i).is_some_and(identity_crypt);
    if parms.len() > filters.len() {
        return false;
    }
    match filters.as_slice() {
        [] => true,
        [one] if is(one, b"FlateDecode") => none(0),
        [one] if is(one, b"Crypt") => identity(0),
        [crypt, flate] if is(crypt, b"Crypt") && is(flate, b"FlateDecode") => identity(0) && none(1),
        _ => false,
    }
}

/// Whether `parms`, a crypt filter's decode parameters, name the identity filter: no keys but
/// `/Type /CryptFilterDecodeParms` and `/Name /Identity`, each optional (`/Identity` is the
/// default).
fn identity_crypt(parms: &Object) -> bool {
    let Object::Dict(d) = parms else { return false };
    d.iter().all(|(key, value)| match (key.as_bytes(), value) {
        (b"Type", Object::Name(n)) => n.as_bytes() == b"CryptFilterDecodeParms",
        (b"Name", Object::Name(n)) => n.as_bytes() == b"Identity",
        _ => false,
    })
}

/// What the metadata roots say, for each one the file moved or whose object changed: a catalog
/// change where it names what is not of its kind, or what is reached another way too; and where
/// the trailer's `/Info` was moved or dropped (no object of the file changes for that), that the
/// metadata changed. The catalog's `/Metadata` entry is judged where the catalog is.
pub(super) fn findings(old: &Cos, new: &Cos, shared: &BTreeSet<u32>, work: &mut Work) -> Vec<RevisionChange> {
    let mut out = Vec::new();
    for kind in [Root::Info, Root::Xmp] {
        let (before, now) = (root(old, kind), root(new, kind));
        let moved = before != now;
        let Some(now) = now else {
            if moved && kind == Root::Info {
                out.push(RevisionChange::new(
                    before.map(|r| r.num),
                    ChangeReason::MetadataChanged,
                ));
            }
            continue;
        };
        if !moved && identical(old, new, now.num) {
            continue;
        }
        if !work.charge(1) {
            out.push(RevisionChange::new(None, ChangeReason::LimitReached));
            break;
        }
        let well_formed = new.resolve(now).is_ok_and(|object| fits(kind, &object));
        if !well_formed || shared.contains(&now.num) {
            out.push(RevisionChange::new(Some(now.num), ChangeReason::CatalogChanged));
        } else if moved && kind == Root::Info {
            out.push(RevisionChange::new(Some(now.num), ChangeReason::MetadataChanged));
        }
    }
    out
}
