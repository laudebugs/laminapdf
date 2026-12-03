//! The rules: what may differ between the signed revision's object and the file's, by the
//! context the object is reached in ([`Ctx`]). Anything a rule does not name is forbidden.

use std::cell::RefCell;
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
/// How many kids of a signature field are read for whether one draws.
const MAX_KIDS_READ: usize = 64;
/// The `/F` flag bits that hide an annotation: `Hidden` (2) and `NoView` (32).
const HIDDEN: i64 = 2 | 32;

/// What a signature field's key change is judged against.
#[derive(Debug, Clone, Copy)]
enum Sig {
    /// Not a signature field.
    No,
    /// A signature field that held a signature: nothing about it may change.
    Signed,
    /// A signature field with no signature yet; what it is given: a value that covers its update
    /// (`bound`), and an appearance that shows (`visible`).
    Empty { bound: bool, visible: bool },
}

/// What owns the object judged: the form field whose value or appearance it is.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Owner {
    /// A lock of the signature covers the field.
    pub(super) locked: bool,
    /// The field holds a signature already made: what it shows and holds was signed.
    pub(super) sealed: bool,
}

/// The annotation kinds that draw over the page (ISO 32000-2 Table 171): a stamp, free text, a
/// shape, a redaction.
const COVERING: [&[u8]; 5] = [b"FreeText", b"Stamp", b"Redact", b"Square", b"Circle"];

/// What the rules decided so far, and what they read the new file's fields with.
pub(super) struct Judge<'a> {
    /// The signed revision.
    old: &'a Cos,
    /// The file as it is now: fields' names and types are read from it.
    pub(super) new: &'a Cos,
    changes: BTreeSet<RevisionChange>,
    /// For an object a parent's key now names that it named another object before (a `/Fields`
    /// array rewritten as a new object): the object it replaced, which is what it is compared
    /// with where it is reached.
    counterpart: BTreeMap<(u32, Ctx), Object>,
    /// Where the signed revision ends, and where the file does.
    covers: u64,
    length: u64,
    /// The signature has locks: form-wide settings may restyle the fields they cover.
    has_locks: bool,
    /// Something under the `/DSS` differs: the whole is compared by content afterwards.
    pub(super) dss_touched: bool,
    /// More changes than [`MAX_CHANGES`] were found.
    pub(super) overflow: bool,
    /// The resource names the fields' and the form's `/DA`s use, read once for the analysis.
    da: &'a RefCell<super::defaults::DaCache>,
    /// What reading them may cost.
    da_allowance: u64,
}

impl<'a> Judge<'a> {
    pub(super) const fn new(
        old: &'a Cos,
        new: &'a Cos,
        (covers, length): (u64, u64),
        has_locks: bool,
        (da, da_allowance): (&'a RefCell<super::defaults::DaCache>, u64),
    ) -> Self {
        Self {
            old,
            new,
            changes: BTreeSet::new(),
            counterpart: BTreeMap::new(),
            covers,
            length,
            has_locks,
            dss_touched: false,
            overflow: false,
            da,
            da_allowance,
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
    pub(super) fn object(&mut self, ctx: Ctx, locked: Owner, num: u32, old: &Object, new: &Object) {
        // Where a parent's key moved to this object from another, it is the other one it replaces:
        // an object the signed revision held is judged against what it held. (One parent's, the
        // last: each parent's own list is compared where its key is, so a second parent redirecting
        // here is judged there; keeping every one made judging cubic.)
        let replaced = if matches!(old, Object::Null) {
            self.counterpart.get(&(num, ctx)).cloned()
        } else {
            None
        };
        self.object_against(ctx, locked, num, replaced.as_ref().unwrap_or(old), new);
    }

    fn object_against(&mut self, ctx: Ctx, locked: Owner, num: u32, old: &Object, new: &Object) {
        #[cfg(test)]
        if ctx == Ctx::FieldList && !same(old, new, 0) {
            super::live::list_judged();
        }
        if same(old, new, 0) {
            return;
        }
        let at = Some(num);
        self.dss_touched |= ctx == Ctx::Dss;
        match (matches!(old, Object::Null), matches!(new, Object::Null)) {
            (true, true) => {}
            (true, false) => self.added(ctx, locked, at, new),
            (false, true) => self.removed(ctx, locked, at, old),
            (false, false) => self.changed(ctx, locked, at, old, new),
        }
    }

    fn added(&mut self, ctx: Ctx, locked: Owner, at: Option<u32>, new: &Object) {
        let reason = match ctx {
            Ctx::Free | Ctx::Ancestor | Ctx::FieldParent | Ctx::PageParent | Ctx::AnnotParent => {
                ChangeReason::ObjectRevived
            }
            Ctx::Meta => ChangeReason::MetadataChanged,
            Ctx::Catalog => ChangeReason::CatalogChanged,
            Ctx::Dss => ChangeReason::DssData,
            Ctx::Ext => ChangeReason::Extensions,
            Ctx::AcroForm => return self.changed(ctx, locked, at, &Object::Dict(Dict::new()), new),
            Ctx::FieldList | Ctx::AnnotList => {
                return self.changed(ctx, locked, at, &Object::Array(Vec::new()), new);
            }
            Ctx::Field | Ctx::Annot => {
                for reason in match as_dict(new) {
                    Some(dict) => self.new_annotation_or_field(ctx, at, dict),
                    None => vec![ChangeReason::FormFieldChanged],
                } {
                    self.note_locked(ctx, locked, at, reason);
                }
                return;
            }
            Ctx::PageNode | Ctx::PageKids => ChangeReason::PageTreeChanged,
            Ctx::AnnotData | Ctx::ApAnnot => ChangeReason::AnnotationAdded,
            Ctx::ApForm => ChangeReason::FieldAppearance,
            Ctx::FormDr | Ctx::FormDrCategory | Ctx::FormDrResource => ChangeReason::FormSettings,
            Ctx::Value => ChangeReason::FieldValue,
            Ctx::SigValue => signature_reason(new),
        };
        self.note_locked(ctx, locked, at, reason);
    }

    /// What a change of the form's default resources is: names added to a category are form
    /// settings, unless a lock is in force and a `/DA` names one (it restyles what the lock covers);
    /// anything else restyles what the lock covers.
    fn defaults_reason(&mut self, old: &Object, new: &Object, level: u8) -> ChangeReason {
        let mut added = Vec::new();
        let pure = super::defaults::additions(self.new, old, new, level, &mut added);
        let named = self.has_locks && {
            let mut cache = self.da.borrow_mut();
            let used = cache.names(self.new, self.da_allowance);
            used.as_ref().is_none_or(|used| added.iter().any(|n| used.contains(n)))
        };
        if pure && !named {
            ChangeReason::FormSettings
        } else {
            self.form_default()
        }
    }

    /// A change of the form's defaults: it restyles locked fields when there are locks.
    const fn form_default(&self) -> ChangeReason {
        if self.has_locks {
            ChangeReason::FieldLocked
        } else {
            ChangeReason::FormSettings
        }
    }

    fn removed(&mut self, ctx: Ctx, locked: Owner, at: Option<u32>, old: &Object) {
        let reason = match ctx {
            Ctx::Free | Ctx::Ancestor | Ctx::FieldParent | Ctx::PageParent | Ctx::AnnotParent => {
                ChangeReason::ObjectFreed
            }
            Ctx::Meta => ChangeReason::MetadataChanged,
            Ctx::Catalog | Ctx::Ext => ChangeReason::CatalogChanged,
            Ctx::Dss => ChangeReason::DssOverwritten,
            Ctx::AcroForm | Ctx::FieldList | Ctx::Field => ChangeReason::FormFieldChanged,
            Ctx::Annot if old.as_dict().is_some_and(is_widget) => ChangeReason::FormFieldChanged,
            Ctx::Annot => ChangeReason::AnnotationRemoved,
            Ctx::PageNode | Ctx::PageKids => ChangeReason::PageTreeChanged,
            Ctx::AnnotList | Ctx::AnnotData | Ctx::ApAnnot => ChangeReason::AnnotationChanged,
            Ctx::ApForm => ChangeReason::FieldAppearance,
            Ctx::FormDr | Ctx::FormDrCategory | Ctx::FormDrResource => self.form_default(),
            Ctx::Value => ChangeReason::FieldValue,
            Ctx::SigValue => ChangeReason::SignatureChanged,
        };
        self.note_locked(ctx, locked, at, reason);
    }

    fn changed(&mut self, ctx: Ctx, locked: Owner, at: Option<u32>, old: &Object, new: &Object) {
        match ctx {
            Ctx::Free | Ctx::Ancestor | Ctx::FieldParent | Ctx::PageParent | Ctx::AnnotParent => {
                self.note(at, ChangeReason::ContentChanged);
            }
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
            Ctx::FormDr | Ctx::FormDrCategory => {
                let reason = self.defaults_reason(old, new, u8::from(ctx == Ctx::FormDrCategory));
                self.note(at, reason);
            }
            Ctx::FormDrResource => self.note(at, self.form_default()),
            Ctx::Annot => {
                for reason in annotation_reasons(ChangeReason::AnnotationChanged, as_dict(new).unwrap_or(&Dict::new()))
                {
                    self.note(at, reason);
                }
            }
            Ctx::AnnotData | Ctx::ApAnnot => self.note(at, ChangeReason::AnnotationChanged),
            Ctx::ApForm => self.note_locked(ctx, locked, at, ChangeReason::FieldAppearance),
            Ctx::Value => self.note_locked(ctx, locked, at, ChangeReason::FieldValue),
            // A signature that exists is never rewritten.
            Ctx::SigValue => self.note(at, ChangeReason::SignatureChanged),
        }
    }

    /// Notes `reason`, or that a signature is changed when the owning field holds one, or that a
    /// lock forbids it when the owning field is locked and the change is a form change.
    fn note_locked(&mut self, ctx: Ctx, locked: Owner, at: Option<u32>, reason: ChangeReason) {
        let form = matches!(ctx, Ctx::ApForm | Ctx::Value | Ctx::SigValue | Ctx::Field);
        if locked.sealed && form && !matches!(reason, ChangeReason::SignatureChanged) {
            self.note(at, ChangeReason::SignatureChanged);
        } else if locked.locked && form {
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
        locked: Owner,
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
        let sig = if !signature {
            Sig::No
        } else if inherited(self.old, old_dict, "V").is_some_and(|v| !matches!(v, Object::Null)) {
            Sig::Signed
        } else {
            // A kid widget holds no value of its own: its field's is the one it shows.
            let raw = inherited_raw(self.new, new_dict, "V");
            let value = resolved(self.new, raw.as_ref());
            Sig::Empty {
                bound: as_dict(&value).is_some() && self.bound(at, raw.as_ref().and_then(Object::as_ref), &value),
                visible: self.field_shows(new_dict),
            }
        };
        let (before_map, now_map) = (by_key(old_dict), by_key(new_dict));
        for (key, now) in now_map.iter().map(|(k, v)| (*k, *v)) {
            let before = before_map.get(key).copied();
            if before.is_none_or(|b| !same(b, now, 0)) {
                self.key((ctx, locked, at), (key, sig), (before, Some(now)), rule);
            }
        }
        for (key, before) in before_map.iter().map(|(k, v)| (*k, *v)) {
            if !now_map.contains_key(key) {
                self.key((ctx, locked, at), (key, sig), (Some(before), None), rule);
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
        (ctx, locked, at): (Ctx, Owner, Option<u32>),
        (key, sig): (&[u8], Sig),
        (old, new): (Option<&Object>, Option<&Object>),
        rule: fn(&[u8]) -> KeyRule,
    ) {
        match sig {
            Sig::No => {}
            // What a signature field shows and holds is part of what was signed.
            Sig::Signed => return self.note(at, ChangeReason::SignatureChanged),
            Sig::Empty { .. } if !matches!(key, b"V" | b"AP") => {
                return self.note(at, ChangeReason::SignatureChanged);
            }
            Sig::Empty { bound, visible } => {
                // Signing an empty signature field: its value must be a signature over this
                // update, and an appearance without one is a field that draws and holds nothing.
                let empty = old.is_none_or(|o| matches!(o, Object::Null));
                let reasons = match (key, new) {
                    (b"V", Some(value)) if empty => self.signing(value, bound, visible),
                    (b"V", _) => vec![ChangeReason::SignatureChanged],
                    _ if bound || !visible => vec![ChangeReason::FieldAppearance],
                    _ => vec![ChangeReason::UnsignedFieldAppearance],
                };
                for reason in reasons {
                    self.note_locked(ctx, locked, at, reason);
                }
                return;
            }
        }
        // The catalog's metadata entries are metadata only for what they may hold.
        if ctx == Ctx::Catalog {
            match key {
                b"Version" => return self.note(at, super::metadata::version_reason(self.old, old, new)),
                b"Metadata" => return self.note(at, super::metadata::metadata_entry_reason(new)),
                _ => {}
            }
        }
        match rule(key) {
            KeyRule::Forbidden(reason) => self.note(at, reason),
            KeyRule::Allowed(reason) => {
                // The form's defaults draw every field that has no appearance of its own,
                // locked ones included.
                // Names added to the default resources restyle nothing that exists.
                let adds_only = key == b"DR"
                    && self.defaults_reason(&resolved(self.old, old), &resolved(self.new, new), 0)
                        == ChangeReason::FormSettings;
                let restyles = ctx == Ctx::AcroForm && reason == ChangeReason::FormSettings && !adds_only;
                if restyles && self.has_locks {
                    self.note(at, ChangeReason::FieldLocked);
                } else {
                    self.note_locked(ctx, locked, at, reason);
                }
            }
            KeyRule::Nested(child) => {
                // A container compared where its parent says it is, whichever object holds it:
                // the file may rewrite `/Fields` as a new object.
                let before = resolved(self.old, old);
                let now = resolved(self.new, new);
                if let Some(Object::Ref(r)) = new
                    && !matches!(before, Object::Null)
                    && old.and_then(Object::as_ref) != Some(*r)
                {
                    self.counterpart.insert((r.num, child), before.clone());
                }
                self.nested(child, locked, at, &before, &now);
            }
        }
    }

    /// What a value given to a signature field is: a timestamp or a signature when its byte range
    /// covers the update, and named when it draws on the page; otherwise it signs nothing.
    fn signing(&self, value: &Object, bound: bool, visible: bool) -> Vec<ChangeReason> {
        if !bound {
            return vec![ChangeReason::SignatureNotBound];
        }
        let mut out = vec![signature_reason(&resolved(self.new, Some(value)))];
        if visible {
            out.push(ChangeReason::VisibleSignature);
        }
        out
    }

    /// A direct container that differs, judged as an object of context `child`.
    fn nested(&mut self, child: Ctx, locked: Owner, at: Option<u32>, old: &Object, new: &Object) {
        self.dss_touched |= child == Ctx::Dss;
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
            let reasons = match item {
                Object::Ref(r) => self.added_item(fields, *r),
                _ if fields => vec![ChangeReason::FormFieldChanged],
                _ => vec![ChangeReason::AnnotationAdded],
            };
            for reason in reasons {
                self.note(at, reason);
            }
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
    fn added_item(&self, fields: bool, item: ObjRef) -> Vec<ChangeReason> {
        let Ok(object) = self.new.resolve(item) else {
            return vec![ChangeReason::Unreadable];
        };
        let Some(dict) = as_dict(&object) else {
            return vec![if fields {
                ChangeReason::FormFieldChanged
            } else {
                ChangeReason::AnnotationAdded
            }];
        };
        if fields || is_widget(dict) {
            self.new_annotation_or_field(Ctx::Field, Some(item.num), dict)
        } else {
            annotation_reasons(ChangeReason::AnnotationAdded, dict)
        }
    }

    /// What a field or widget that did not exist is: a signature field (signed, a timestamp, or
    /// empty, and then plain or with an appearance), or a field of another kind. A value on a
    /// signature field makes it signed only when its byte range covers the update that added it,
    /// and what a signature shows is named whatever the field holds.
    fn new_annotation_or_field(&self, ctx: Ctx, owner: Option<u32>, dict: &Dict) -> Vec<ChangeReason> {
        if !is_signature_field(self.new, dict) {
            return if ctx == Ctx::Annot && !is_widget(dict) {
                annotation_reasons(ChangeReason::AnnotationAdded, dict)
            } else {
                vec![ChangeReason::FieldCreated]
            };
        }
        let visible = self.field_shows(dict);
        let raw = inherited_raw(self.new, dict, "V");
        let value = resolved(self.new, raw.as_ref());
        if as_dict(&value).is_some() {
            let bound = self.bound(owner, raw.as_ref().and_then(Object::as_ref), &value);
            return self.signing(&value, bound, visible);
        }
        vec![if visible {
            ChangeReason::UnsignedFieldAppearance
        } else {
            ChangeReason::SignatureFieldAdded
        }]
    }

    /// Whether the signature dictionary's `/ByteRange` is `[0 b c d]` with `b <= c`, ends past the
    /// signed revision and within the file, and, when the dictionary is an object of the file, that
    /// object lies before `b` and the range ends where the revision that holds it does: a signature
    /// over what it was added with, and no range copied from another.
    fn bound(&self, owner: Option<u32>, at: Option<ObjRef>, value: &Object) -> bool {
        let Some(range) = as_dict(value)
            .and_then(|d| d.get("ByteRange"))
            .and_then(Object::as_array)
        else {
            return false;
        };
        let number = |i: usize| {
            range
                .get(i)
                .and_then(Object::as_int)
                .and_then(|n| u64::try_from(n).ok())
        };
        let (4, Some(0), Some(first), Some(start), Some(length)) =
            (range.len(), number(0), number(1), number(2), number(3))
        else {
            return false;
        };
        let end = start.saturating_add(length);
        if first > start || end <= self.covers || end > self.length {
            return false;
        }
        // A signature value is an object of its own: a direct one has no place to bind to.
        let Some(r) = at else {
            return false;
        };
        let Some(laminapdf_cos::ObjectLocation::Offset { offset, .. }) = self.new.object_location(r.num) else {
            return false;
        };
        // The end of the revision whose bytes hold an object.
        let Ok(ends) = self.new.revision_ends() else {
            return false;
        };
        let holder = |offset: u64| ends.iter().copied().find(|e| *e > offset);
        // What the signature is for (the field or kid widget that shows it) was written in the
        // same update: a kid given its box or appearance, or added, after the signature is not
        // what the signature covers.
        let owner_in_place = owner.is_none_or(|num| {
            // An object packed in an object stream was written with the stream that holds it.
            let written = match self.new.object_location(num) {
                Some(laminapdf_cos::ObjectLocation::Offset { offset, .. }) => Some(offset),
                Some(laminapdf_cos::ObjectLocation::ObjectStream { stream, .. }) => {
                    match self.new.object_location(stream) {
                        Some(laminapdf_cos::ObjectLocation::Offset { offset, .. }) => Some(offset),
                        _ => None,
                    }
                }
                _ => None,
            };
            written.is_some_and(|offset| holder(offset) == Some(end))
        });
        owner_in_place && offset < first && holder(offset) == Some(end)
    }

    /// Whether a signature field draws on the page: it does itself, or a kid widget does.
    fn field_shows(&self, dict: &Dict) -> bool {
        shows_something(self.new, dict)
            || resolved(self.new, dict.get("Kids")).as_array().is_some_and(|kids| {
                kids.iter().take(MAX_KIDS_READ).any(|kid| {
                    owned(self.new, kid)
                        .as_ref()
                        .and_then(as_dict)
                        .is_some_and(|k| shows_something(self.new, k))
                })
            })
    }

    /// `/DSS` data: validation data may be added to; a stream that exists may not be rewritten or
    /// removed. Whether everything the signed revision's `/DSS` held is still reached is judged
    /// once, by content, for the whole (`dss::preserved`).
    fn dss(&mut self, at: Option<u32>, old: &Object, new: &Object) {
        self.dss_touched = true;
        let overwritten = matches!((old, new), (Object::Stream(_), _) | (_, Object::Stream(_)));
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

/// `base`, and that the annotation draws over the page when it is of a kind that does.
fn annotation_reasons(base: ChangeReason, annotation: &Dict) -> Vec<ChangeReason> {
    let mut out = vec![base];
    if annotation.get_name("Subtype").is_some_and(|t| COVERING.contains(&t)) {
        out.push(ChangeReason::CoveringAnnotation);
    }
    out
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
        | Ctx::Ancestor
        | Ctx::FieldParent
        | Ctx::PageParent
        | Ctx::AnnotParent
        | Ctx::Ext
        | Ctx::FormDr
        | Ctx::FormDrCategory
        | Ctx::FormDrResource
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
        // Metadata, the class of `/Info` (#894), for what they may hold (`metadata`).
        b"Version" | b"Metadata" => KeyRule::Allowed(ChangeReason::MetadataChanged),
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
        // Not `/F` (hiding a field) or `/DA` and `/Q` (how it is drawn): those are not filling it in.
        b"V" | b"AS" | b"Ff" => KeyRule::Allowed(ChangeReason::FieldValue),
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

/// A dictionary's entries by key, so that comparing two of any size is not quadratic.
pub(super) fn by_key(dict: &Dict) -> BTreeMap<&[u8], &Object> {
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
    inherited_raw(cos, dict, key).and_then(|value| owned(cos, &value))
}

/// [`inherited`] as it is written, a reference unfollowed.
fn inherited_raw(cos: &Cos, dict: &Dict, key: &str) -> Option<Object> {
    let mut current = dict.clone();
    for _ in 0..MAX_PARENTS {
        if let Some(value) = current.get(key) {
            return Some(value.clone());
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
    locks.iter().any(|lock| lock.covers_subtree(name.as_deref()))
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
