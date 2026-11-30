//! The rules: what may differ between the signed revision's object and the file's, by the
//! context the object is reached in ([`Ctx`]). Anything a rule does not name is forbidden.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_cos::{Dict, Document as Cos, ObjRef, Object};
use laminapdf_save::FieldLock;
use laminapdf_syntax::text::decode_text_string;

use super::context::{Ctx, is_widget};
use super::{ChangeReason, RevisionChange};

/// The most changes one analysis lists; the rest are counted as `LimitReached`.
pub(super) const MAX_CHANGES: usize = 256;
/// The deepest direct nesting compared; deeper is a change.
const MAX_DEPTH: usize = 48;
/// How far up `/Parent` a field's name and type are read.
const MAX_PARENTS: usize = 32;
/// The `/F` flag bits that hide an annotation: `Hidden` (2) and `NoView` (32).
const HIDDEN: i64 = 2 | 32;

/// What the rules decided so far, and what they read the new file's fields with.
pub(super) struct Judge<'a> {
    /// The signed revision.
    old: &'a Cos,
    /// The file as it is now: fields' names and types are read from it.
    pub(super) new: &'a Cos,
    changes: BTreeSet<RevisionChange>,
    /// Objects already compared with their counterpart where a parent's key points to another
    /// object than it did (a `/Fields` array rewritten as a new object).
    skip: BTreeSet<(u32, Ctx)>,
    /// More changes than [`MAX_CHANGES`] were found.
    pub(super) overflow: bool,
}

impl<'a> Judge<'a> {
    pub(super) const fn new(old: &'a Cos, new: &'a Cos) -> Self {
        Self {
            old,
            new,
            changes: BTreeSet::new(),
            skip: BTreeSet::new(),
            overflow: false,
        }
    }

    pub(super) fn into_changes(self) -> BTreeSet<RevisionChange> {
        self.changes
    }

    pub(super) fn note(&mut self, object: Option<u32>, reason: ChangeReason) {
        if self.changes.len() >= MAX_CHANGES {
            self.overflow = true;
        } else {
            self.changes.insert(RevisionChange::new(object, reason));
        }
    }

    /// Judges object `num` in context `ctx`: `old` is the signed revision's value, `new` the
    /// file's, each `null` where the object does not exist. `locked` says a lock covers the
    /// field that owns it.
    pub(super) fn object(&mut self, ctx: Ctx, locked: bool, num: u32, old: &Object, new: &Object) {
        if same(old, new, 0) || self.skip.contains(&(num, ctx)) {
            return;
        }
        let at = Some(num);
        match (matches!(old, Object::Null), matches!(new, Object::Null)) {
            (true, true) => {}
            (true, false) => self.added(ctx, locked, at, new),
            (false, true) => self.removed(ctx, locked, at, old),
            (false, false) => self.changed(ctx, locked, at, old, new),
        }
    }

    fn added(&mut self, ctx: Ctx, locked: bool, at: Option<u32>, new: &Object) {
        let reason = match ctx {
            Ctx::Free => ChangeReason::ObjectRevived,
            Ctx::Meta => ChangeReason::MetadataChanged,
            Ctx::Catalog => ChangeReason::CatalogChanged,
            Ctx::Dss => ChangeReason::DssData,
            Ctx::Ext => ChangeReason::Extensions,
            Ctx::AcroForm => return self.changed(ctx, locked, at, &Object::Dict(Dict::new()), new),
            Ctx::FieldList | Ctx::AnnotList => {
                return self.changed(ctx, locked, at, &Object::Array(Vec::new()), new);
            }
            Ctx::Field | Ctx::Annot => match new.as_dict().or_else(|| stream_dict(new)) {
                Some(dict) => self.new_annotation_or_field(ctx, dict),
                None => ChangeReason::FormFieldChanged,
            },
            Ctx::PageNode | Ctx::PageKids => ChangeReason::PageTreeChanged,
            Ctx::AnnotData | Ctx::ApAnnot => ChangeReason::AnnotationAdded,
            Ctx::ApForm => ChangeReason::FieldAppearance,
            Ctx::FormDr => ChangeReason::FormSettings,
            Ctx::Value => ChangeReason::FieldValue,
            Ctx::SigValue => signature_reason(new),
        };
        self.note_locked(ctx, locked, at, reason);
    }

    fn removed(&mut self, ctx: Ctx, locked: bool, at: Option<u32>, old: &Object) {
        let reason = match ctx {
            Ctx::Free => ChangeReason::ObjectFreed,
            Ctx::Meta => ChangeReason::MetadataChanged,
            Ctx::Catalog | Ctx::Ext => ChangeReason::CatalogChanged,
            Ctx::Dss => ChangeReason::DssOverwritten,
            Ctx::AcroForm | Ctx::FieldList | Ctx::Field => ChangeReason::FormFieldChanged,
            Ctx::Annot if old.as_dict().is_some_and(is_widget) => ChangeReason::FormFieldChanged,
            Ctx::Annot => ChangeReason::AnnotationRemoved,
            Ctx::PageNode | Ctx::PageKids => ChangeReason::PageTreeChanged,
            Ctx::AnnotList | Ctx::AnnotData | Ctx::ApAnnot => ChangeReason::AnnotationChanged,
            Ctx::ApForm => ChangeReason::FieldAppearance,
            Ctx::FormDr => ChangeReason::FormSettings,
            Ctx::Value => ChangeReason::FieldValue,
            Ctx::SigValue => ChangeReason::SignatureChanged,
        };
        self.note_locked(ctx, locked, at, reason);
    }

    fn changed(&mut self, ctx: Ctx, locked: bool, at: Option<u32>, old: &Object, new: &Object) {
        match ctx {
            Ctx::Free => self.note(at, ChangeReason::ContentChanged),
            Ctx::Meta => self.note(at, ChangeReason::MetadataChanged),
            Ctx::Catalog => self.keys(ctx, locked, at, old, new, catalog_key),
            Ctx::AcroForm => self.keys(ctx, locked, at, old, new, acroform_key),
            Ctx::PageNode => self.keys(ctx, locked, at, old, new, page_key),
            Ctx::Field => self.keys(ctx, locked, at, old, new, field_key),
            Ctx::Annot if old.as_dict().is_some_and(is_widget) || new.as_dict().is_some_and(is_widget) => {
                self.keys(Ctx::Field, locked, at, old, new, field_key);
            }
            Ctx::PageKids => self.note(at, ChangeReason::PageTreeChanged),
            Ctx::FieldList | Ctx::AnnotList => self.list(ctx, at, old, new),
            Ctx::Dss => self.dss(at, old, new),
            Ctx::Ext => self.note(at, ChangeReason::Extensions),
            Ctx::FormDr => self.note(at, ChangeReason::FormSettings),
            Ctx::Annot | Ctx::AnnotData | Ctx::ApAnnot => self.note(at, ChangeReason::AnnotationChanged),
            Ctx::ApForm => self.note_locked(ctx, locked, at, ChangeReason::FieldAppearance),
            Ctx::Value => self.note_locked(ctx, locked, at, ChangeReason::FieldValue),
            // A signature that exists is never rewritten.
            Ctx::SigValue => self.note(at, ChangeReason::SignatureChanged),
        }
    }

    /// Notes `reason`, or that a lock forbids it when the owning field is locked and the change
    /// is a form change.
    fn note_locked(&mut self, ctx: Ctx, locked: bool, at: Option<u32>, reason: ChangeReason) {
        let form = matches!(ctx, Ctx::ApForm | Ctx::Value | Ctx::SigValue | Ctx::Field);
        if locked && form {
            self.note(at, ChangeReason::FieldLocked);
        } else {
            self.note(at, reason);
        }
    }

    /// Judges each key of a dictionary (or stream dictionary) that differs, by `rule`: what the
    /// key's change is, or that it is forbidden; and nested containers by their own context.
    fn keys(
        &mut self,
        ctx: Ctx,
        locked: bool,
        at: Option<u32>,
        old: &Object,
        new: &Object,
        rule: fn(&[u8]) -> KeyRule,
    ) {
        let (Some(old_dict), Some(new_dict)) = (as_dict(old), as_dict(new)) else {
            // The object's type changed (a dictionary became an array, or a stream).
            self.note(at, bad_type(ctx));
            return;
        };
        if matches!(old, Object::Stream(_)) != matches!(new, Object::Stream(_)) {
            self.note(at, bad_type(ctx));
            return;
        }
        let signature = ctx == Ctx::Field && is_signature_field(self.new, new_dict);
        // A field that holds a signature is changed in no key; one that holds none, in its value
        // and appearance only (that is signing it).
        let signed = signature && get(old_dict, b"V").is_some_and(|v| !matches!(v, Object::Null));
        let (before_map, now_map) = (by_key(old_dict), by_key(new_dict));
        for (key, now) in now_map.iter().map(|(k, v)| (*k, *v)) {
            let before = before_map.get(key).copied();
            if before.is_none_or(|b| !same(b, now, 0)) {
                self.key((ctx, locked, at), (key, signature, signed), (before, Some(now)), rule);
            }
        }
        for (key, before) in before_map.iter().map(|(k, v)| (*k, *v)) {
            if !now_map.contains_key(key) {
                self.key((ctx, locked, at), (key, signature, signed), (Some(before), None), rule);
            }
        }
        if let (Object::Stream(a), Object::Stream(b)) = (old, new)
            && a.data != b.data
        {
            self.note(at, bad_type(ctx));
        }
    }

    fn key(
        &mut self,
        (ctx, locked, at): (Ctx, bool, Option<u32>),
        (key, signature, signed): (&[u8], bool, bool),
        (old, new): (Option<&Object>, Option<&Object>),
        rule: fn(&[u8]) -> KeyRule,
    ) {
        if signature && (signed || !matches!(key, b"V" | b"AP")) {
            // What a signature field shows and holds is part of what was signed.
            self.note(at, ChangeReason::SignatureChanged);
            return;
        }
        if signature && key == b"V" {
            // Signing an empty signature field; any other change to a signature is a change.
            let empty = old.is_none_or(|o| matches!(o, Object::Null));
            let reason = match new {
                Some(value) if empty => self.signature_value_reason(value),
                _ => ChangeReason::SignatureChanged,
            };
            self.note_locked(ctx, locked, at, reason);
            return;
        }
        match rule(key) {
            KeyRule::Forbidden(reason) => self.note(at, reason),
            KeyRule::Allowed(reason) => self.note_locked(ctx, locked, at, reason),
            KeyRule::Nested(child) => {
                // A container compared where its parent says it is, whichever object holds it:
                // the file may rewrite `/Fields` as a new object.
                let before = resolved(self.old, old);
                let now = resolved(self.new, new);
                for value in [old, new] {
                    if let Some(Object::Ref(r)) = value {
                        self.skip.insert((r.num, child));
                    }
                }
                self.nested(child, locked, at, &before, &now);
            }
        }
    }

    /// What the value of a signature field is: a timestamp or a signature (resolved).
    fn signature_value_reason(&self, value: &Object) -> ChangeReason {
        signature_reason(&resolved(self.new, Some(value)))
    }

    /// A direct container that differs, judged as an object of context `child`.
    fn nested(&mut self, child: Ctx, locked: bool, at: Option<u32>, old: &Object, new: &Object) {
        match (old, new) {
            (Object::Null, Object::Null) => {}
            (Object::Null, _) => self.added(child, locked, at, new),
            (_, Object::Null) => self.removed(child, locked, at, old),
            _ => self.changed(child, locked, at, old, new),
        }
    }

    /// An array of fields or annotations: what was there stays in order; what was added is
    /// judged by what it is.
    fn list(&mut self, ctx: Ctx, at: Option<u32>, old: &Object, new: &Object) {
        let (Some(old_items), Some(new_items)) = (old.as_array(), new.as_array()) else {
            self.note(at, bad_type(ctx));
            return;
        };
        let fields = ctx == Ctx::FieldList;
        let keys = |items: &[Object]| -> BTreeSet<Vec<u8>> { items.iter().map(Object::to_bytes).collect() };
        let (old_keys, new_keys) = (keys(old_items), keys(new_items));
        if !is_subsequence(old_items, new_items) {
            let removed: Vec<&Object> = old_items.iter().filter(|o| !new_keys.contains(&o.to_bytes())).collect();
            let reason = if fields {
                ChangeReason::FormFieldChanged
            } else if removed.is_empty() {
                ChangeReason::AnnotationChanged
            } else if removed.iter().any(|o| self.is_widget_ref(o)) {
                ChangeReason::FormFieldChanged
            } else {
                ChangeReason::AnnotationRemoved
            };
            self.note(at, reason);
        }
        for item in new_items.iter().filter(|n| !old_keys.contains(&n.to_bytes())) {
            let reason = match item {
                Object::Ref(r) => self.added_item(fields, *r),
                _ if fields => ChangeReason::FormFieldChanged,
                _ => ChangeReason::AnnotationAdded,
            };
            self.note(at, reason);
        }
    }

    /// Whether an annotation removed from a list was a widget: a form field's. One that cannot be
    /// read counts as one.
    fn is_widget_ref(&self, item: &Object) -> bool {
        let Object::Ref(r) = item else { return false };
        match self.old.resolve(*r) {
            Ok(object) => as_dict(&object).is_none_or(is_widget),
            Err(_) => true,
        }
    }

    /// What an item added to a field list or an annotation list is.
    fn added_item(&self, fields: bool, item: ObjRef) -> ChangeReason {
        let Ok(object) = self.new.resolve(item) else {
            return ChangeReason::Unreadable;
        };
        let Some(dict) = as_dict(&object) else {
            return if fields {
                ChangeReason::FormFieldChanged
            } else {
                ChangeReason::AnnotationAdded
            };
        };
        if fields || is_widget(dict) {
            self.new_annotation_or_field(Ctx::Field, dict)
        } else {
            ChangeReason::AnnotationAdded
        }
    }

    /// What a field or widget that did not exist is: a signature field (signed, a timestamp, or
    /// empty, and then plain or with an appearance), or a field of another kind.
    fn new_annotation_or_field(&self, ctx: Ctx, dict: &Dict) -> ChangeReason {
        if !is_signature_field(self.new, dict) {
            return if ctx == Ctx::Annot && !is_widget(dict) {
                ChangeReason::AnnotationAdded
            } else {
                ChangeReason::FieldCreated
            };
        }
        match dict.get("V").map(|v| resolved(self.new, Some(v))) {
            Some(value) if as_dict(&value).is_some() => signature_reason(&value),
            _ if shows_something(self.new, dict) => ChangeReason::UnsignedFieldAppearance,
            _ => ChangeReason::SignatureFieldAdded,
        }
    }

    /// `/DSS` data: what is there may be added to, never overwritten or removed.
    fn dss(&mut self, at: Option<u32>, old: &Object, new: &Object) {
        let overwritten = match (old, new) {
            (Object::Dict(a), Object::Dict(b)) => a.iter().any(|(k, _)| get(b, k.as_bytes()).is_none()),
            (Object::Array(a), Object::Array(b)) => !is_subsequence(a, b),
            _ => true,
        };
        self.note(
            at,
            if overwritten {
                ChangeReason::DssOverwritten
            } else {
                ChangeReason::DssData
            },
        );
    }
}

/// What a key of a dictionary may do when it changes.
#[derive(Clone, Copy)]
pub(super) enum KeyRule {
    /// The change is this, and it is not allowed.
    Forbidden(ChangeReason),
    /// The change is this.
    Allowed(ChangeReason),
    /// The value is a container, judged as an object of this context.
    Nested(Ctx),
}

const fn bad_type(ctx: Ctx) -> ChangeReason {
    match ctx {
        Ctx::Dss => ChangeReason::DssOverwritten,
        Ctx::Meta => ChangeReason::MetadataChanged,
        Ctx::Catalog => ChangeReason::CatalogChanged,
        Ctx::PageNode | Ctx::PageKids => ChangeReason::PageTreeChanged,
        Ctx::AcroForm | Ctx::FieldList | Ctx::Field => ChangeReason::FormFieldChanged,
        Ctx::SigValue => ChangeReason::SignatureChanged,
        Ctx::Free
        | Ctx::Ext
        | Ctx::FormDr
        | Ctx::Value
        | Ctx::AnnotList
        | Ctx::Annot
        | Ctx::AnnotData
        | Ctx::ApForm
        | Ctx::ApAnnot => ChangeReason::ContentChanged,
    }
}

fn catalog_key(key: &[u8]) -> KeyRule {
    match key {
        b"DSS" => KeyRule::Nested(Ctx::Dss),
        b"Extensions" => KeyRule::Allowed(ChangeReason::Extensions),
        b"AcroForm" => KeyRule::Nested(Ctx::AcroForm),
        _ => KeyRule::Forbidden(ChangeReason::CatalogChanged),
    }
}

fn acroform_key(key: &[u8]) -> KeyRule {
    match key {
        b"Fields" => KeyRule::Nested(Ctx::FieldList),
        b"SigFlags" => KeyRule::Allowed(ChangeReason::SignatureFlags),
        b"NeedAppearances" | b"DA" | b"Q" | b"DR" => KeyRule::Allowed(ChangeReason::FormSettings),
        _ => KeyRule::Forbidden(ChangeReason::FormFieldChanged),
    }
}

fn page_key(key: &[u8]) -> KeyRule {
    match key {
        b"Annots" => KeyRule::Nested(Ctx::AnnotList),
        b"Contents" | b"Resources" | b"MediaBox" | b"CropBox" | b"Rotate" | b"Group" => {
            KeyRule::Forbidden(ChangeReason::ContentChanged)
        }
        _ => KeyRule::Forbidden(ChangeReason::PageTreeChanged),
    }
}

fn field_key(key: &[u8]) -> KeyRule {
    match key {
        b"AP" => KeyRule::Allowed(ChangeReason::FieldAppearance),
        b"V" | b"AS" | b"Ff" | b"F" | b"DA" | b"Q" => KeyRule::Allowed(ChangeReason::FieldValue),
        b"Kids" => KeyRule::Nested(Ctx::FieldList),
        _ => KeyRule::Forbidden(ChangeReason::FormFieldChanged),
    }
}

/// Whether every item of `old` is in `new`, in the same order.
fn is_subsequence(old: &[Object], new: &[Object]) -> bool {
    let mut rest = new.iter();
    old.iter().all(|o| rest.by_ref().any(|n| same(o, n, 0)))
}

fn as_dict(object: &Object) -> Option<&Dict> {
    match object {
        Object::Dict(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn stream_dict(object: &Object) -> Option<&Dict> {
    match object {
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn get<'d>(dict: &'d Dict, key: &[u8]) -> Option<&'d Object> {
    dict.iter().find(|(k, _)| k.as_bytes() == key).map(|(_, v)| v)
}

/// A dictionary's entries by key, so that comparing two of any size is not quadratic.
fn by_key(dict: &Dict) -> BTreeMap<&[u8], &Object> {
    dict.iter().map(|(k, v)| (k.as_bytes(), v)).collect()
}

/// Whether two objects are the same value, dictionaries without regard to key order. Past the
/// depth a direct value can be nested to, they are not.
pub(super) fn same(a: &Object, b: &Object, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    match (a, b) {
        (Object::Dict(x), Object::Dict(y)) => same_dict(x, y, depth),
        (Object::Array(x), Object::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q, depth + 1))
        }
        (Object::Stream(x), Object::Stream(y)) => same_dict(&x.dict, &y.dict, depth) && x.data == y.data,
        _ => a == b,
    }
}

fn same_dict(x: &Dict, y: &Dict, depth: usize) -> bool {
    if x.len() != y.len() {
        return false;
    }
    let other = by_key(y);
    x.iter()
        .all(|(k, v)| other.get(k.as_bytes()).is_some_and(|w| same(v, w, depth + 1)))
}

/// A signature dictionary's reason: a timestamp or a signature.
fn signature_reason(object: &Object) -> ChangeReason {
    if as_dict(object).and_then(|d| d.get_name("Type")) == Some(b"DocTimeStamp") {
        ChangeReason::DocumentTimestamp
    } else {
        ChangeReason::SignatureAdded
    }
}

/// A value, followed through a reference, owned; `null` where it is absent or cannot be read.
fn resolved(cos: &Cos, value: Option<&Object>) -> Object {
    match value {
        Some(Object::Ref(r)) => cos.resolve(*r).map_or(Object::Null, |o| o.as_ref().clone()),
        Some(other) => other.clone(),
        None => Object::Null,
    }
}

/// A value read through `cos`, owned.
fn owned(cos: &Cos, value: &Object) -> Option<Object> {
    cos.deref(value).ok().map(|v| (*v).clone())
}

/// An inherited attribute of a field: its own, or its nearest ancestor's.
pub(super) fn inherited(cos: &Cos, dict: &Dict, key: &str) -> Option<Object> {
    let mut current = dict.clone();
    for _ in 0..MAX_PARENTS {
        if let Some(value) = current.get(key) {
            return owned(cos, value);
        }
        let parent = current.get("Parent")?;
        current = owned(cos, parent)?.as_dict()?.clone();
    }
    None
}

/// Whether the field `dict` is a signature field (its `/FT`, own or inherited, is `/Sig`).
pub(super) fn is_signature_field(cos: &Cos, dict: &Dict) -> bool {
    matches!(inherited(cos, dict, "FT"), Some(Object::Name(n)) if n.as_bytes() == b"Sig")
}

/// The field's fully qualified name, read from `/T` up the `/Parent` chain; `None` when it
/// cannot be read, which every lock covers.
pub(super) fn qualified_name(cos: &Cos, dict: &Dict) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = dict.clone();
    for _ in 0..MAX_PARENTS {
        if let Some(t) = current.get("T") {
            match owned(cos, t)? {
                Object::String(s) => parts.push(decode_text_string(&s.bytes)),
                _ => return None,
            }
        }
        let Some(parent) = current.get("Parent") else {
            parts.reverse();
            return Some(parts.join("."));
        };
        current = owned(cos, parent)?.as_dict()?.clone();
    }
    None
}

/// Whether any of `locks` covers the field `dict`.
pub(super) fn covered(cos: &Cos, locks: &[&FieldLock], dict: &Dict) -> bool {
    if locks.is_empty() {
        return false;
    }
    let name = qualified_name(cos, dict);
    locks.iter().any(|lock| lock.covers(name.as_deref()))
}

/// Whether a signature field's widget shows something: an appearance stream and a box with an
/// area, not hidden.
fn shows_something(cos: &Cos, dict: &Dict) -> bool {
    let flags = dict.get_int("F").unwrap_or(0);
    if flags & HIDDEN != 0 {
        return false;
    }
    let area = dict
        .get("Rect")
        .and_then(|r| owned(cos, r))
        .and_then(|r| r.as_array().map(<[Object]>::to_vec))
        .map_or(0.0, |r| {
            let n = |i: usize| r.get(i).and_then(Object::as_f64).unwrap_or(0.0);
            ((n(2) - n(0)) * (n(3) - n(1))).abs()
        });
    area > 0.0
        && dict
            .get("AP")
            .and_then(|ap| owned(cos, ap))
            .and_then(|ap| ap.as_dict().and_then(|d| d.get("N").cloned()))
            .is_some()
}
