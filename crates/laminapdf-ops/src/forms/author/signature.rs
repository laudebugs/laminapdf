//! What a new signature field says before anyone signs it: the `/Lock` and `/SV` it carries, as
//! the ops take them and as the file holds them ([E9 plan §2.2]).
//!
//! [E9 plan §2.2]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#22-signature-fields

use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{LockAction, SeedEntry, SignatureLock, SignatureSeed, partial_names};
use serde::{Deserialize, Serialize};

use super::create::{dict_of, text_object};
use crate::annot::object_dict;
use crate::error::{Error, Result};

/// The fields signing a signature field locks (`/Lock`, ISO 32000-2 §12.7.5.5, Table 236). The
/// lock binds nothing until the field is signed: the signature's `FieldMDP` transform is what
/// the save planner enforces.
///
/// On the wire: `{ "action": "include", "fields": ["name", "address.city"], "permission": 2 }`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct LockSpec {
    /// Which fields it locks: `all`, `include` (the ones `fields` lists) or `exclude` (every one
    /// but those).
    #[serde(with = "action")]
    #[cfg_attr(feature = "tsify", tsify(type = "\"all\" | \"include\" | \"exclude\""))]
    pub action: LockAction,
    /// Fully qualified names; none for `all`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub fields: Vec<String>,
    /// `/P` (PDF 2.0): 1, 2 or 3 (`DocMDP`'s values), the changes a later revision may make once
    /// the field is signed. It limits an approval signature too; when the signature certifies,
    /// the stricter of it and the certification's level is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub permission: Option<u8>,
}

impl LockSpec {
    /// A lock on every field.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn all() -> Self {
        Self {
            action: LockAction::All,
            fields: Vec::new(),
            permission: None,
        }
    }

    /// A lock on the fields `fields` names.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn include<I: IntoIterator<Item = S>, S: Into<String>>(fields: I) -> Self {
        Self {
            action: LockAction::Include,
            fields: fields.into_iter().map(Into::into).collect(),
            permission: None,
        }
    }

    /// A lock on every field but the ones `fields` names.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn exclude<I: IntoIterator<Item = S>, S: Into<String>>(fields: I) -> Self {
        Self {
            action: LockAction::Exclude,
            fields: fields.into_iter().map(Into::into).collect(),
            permission: None,
        }
    }

    /// The same lock also limiting later changes to those `permission` (1, 2 or 3) allows.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn certifying(mut self, permission: u8) -> Self {
        self.permission = Some(permission);
        self
    }

    /// Refuses a lock the standard doesn't describe: names with a period problem, a list on
    /// `all`, or a permission other than 1 to 3.
    pub(crate) fn check(&self) -> Result<()> {
        if self.action == LockAction::All && !self.fields.is_empty() {
            return Err(Error::InvalidOp("a lock on every field names no fields"));
        }
        if self.fields.iter().any(|name| partial_names(name).is_err()) {
            return Err(Error::InvalidOp("a locked field's name isn't a fully qualified name"));
        }
        if self.permission.is_some_and(|p| !(1..=3).contains(&p)) {
            return Err(Error::InvalidOp("a lock's permission is 1, 2 or 3"));
        }
        Ok(())
    }

    /// The transform parameters of the `FieldMDP` signature reference that makes this lock bind
    /// (§12.8.2.4, Table 258): the action and the field names, without the `/P` a `/Lock` may
    /// also hold.
    pub(crate) fn transform_params(&self) -> Dict {
        let mut d = dict_of([
            ("Type", Object::name("TransformParams")),
            ("Action", Object::name(self.action.pdf_name())),
            ("V", Object::name("1.2")),
        ]);
        if self.action != LockAction::All {
            d.insert(
                "Fields",
                Object::Array(self.fields.iter().map(|f| text_object(f)).collect()),
            );
        }
        d
    }

    /// The `/Lock` dictionary.
    pub(crate) fn dict(&self) -> Dict {
        let mut d = dict_of([
            ("Type", Object::name("SigFieldLock")),
            ("Action", Object::name(self.action.pdf_name())),
        ]);
        if self.action != LockAction::All {
            d.insert(
                "Fields",
                Object::Array(self.fields.iter().map(|f| text_object(f)).collect()),
            );
        }
        if let Some(p) = self.permission {
            d.insert("P", Object::Integer(i64::from(p)));
        }
        d
    }
}

impl From<&SignatureLock> for LockSpec {
    fn from(lock: &SignatureLock) -> Self {
        Self {
            action: lock.action,
            fields: lock.fields.clone(),
            permission: lock.permission,
        }
    }
}

/// The seed values of a signature field (`/SV`, §12.7.5.5, Table 234): what a signer is asked to
/// use, and with `required` must use. The signing flow follows them; the library only writes
/// and reads them.
///
/// On the wire: `{ "filter": "Adobe.PPKLite", "subFilters": ["ETSI.CAdES.detached"], "reasons":
/// ["I approve"], "mdp": 2, "required": ["subFilter"] }`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SeedValue {
    /// `/Filter`: the signature handler's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub filter: Option<String>,
    /// `/SubFilter`: the signature formats allowed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub sub_filters: Vec<String>,
    /// `/Reasons`: the reasons for signing the signer may give.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub reasons: Vec<String>,
    /// `/MDP /P`: 0 for an ordinary signature, 1 to 3 for a certification with that `DocMDP`
    /// permission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub mdp: Option<u8>,
    /// The entries the signer must follow (`/Ff`); the others are hints.
    #[serde(default, with = "entries", skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "tsify",
        tsify(optional, type = "(\"filter\" | \"subFilter\" | \"reasons\")[]")
    )]
    pub required: Vec<SeedEntry>,
}

impl SeedValue {
    /// Seed values that ask for nothing yet; the `with_` methods add what they ask.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            filter: None,
            sub_filters: Vec::new(),
            reasons: Vec::new(),
            mdp: None,
            required: Vec::new(),
        }
    }

    /// The same seed values asking for signature handler `filter`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_filter(mut self, filter: impl Into<String>) -> Self {
        self.filter = Some(filter.into());
        self
    }

    /// The same seed values allowing the signature formats `sub_filters`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_sub_filters<I: IntoIterator<Item = S>, S: Into<String>>(mut self, sub_filters: I) -> Self {
        self.sub_filters = sub_filters.into_iter().map(Into::into).collect();
        self
    }

    /// The same seed values offering the reasons `reasons`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_reasons<I: IntoIterator<Item = S>, S: Into<String>>(mut self, reasons: I) -> Self {
        self.reasons = reasons.into_iter().map(Into::into).collect();
        self
    }

    /// The same seed values asking for the `DocMDP` permission `mdp` (0 for none).
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_mdp(mut self, mdp: u8) -> Self {
        self.mdp = Some(mdp);
        self
    }

    /// The same seed values requiring `entry`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn requiring(mut self, entry: SeedEntry) -> Self {
        if !self.required.contains(&entry) {
            self.required.push(entry);
        }
        self
    }

    /// Refuses seed values that can't be followed: a name that is empty, a permission above 3, or
    /// a required entry with nothing to require.
    pub(super) fn check(&self) -> Result<()> {
        let invalid = |why: &'static str| Err(Error::InvalidOp(why));
        if self.filter.as_deref().is_some_and(str::is_empty) || self.sub_filters.iter().any(String::is_empty) {
            return invalid("a seed value's filter and sub-filters are names, not empty");
        }
        if self.mdp.is_some_and(|p| p > 3) {
            return invalid("a seed value's mdp is 0 to 3");
        }
        for entry in &self.required {
            let given = match entry {
                SeedEntry::Filter => self.filter.is_some(),
                SeedEntry::SubFilter => !self.sub_filters.is_empty(),
                SeedEntry::Reasons => !self.reasons.is_empty(),
                // An entry this version doesn't know can't be checked: refuse it.
                _ => false,
            };
            if !given {
                return invalid("a required seed value needs a value to require");
            }
        }
        Ok(())
    }

    /// The `/SV` dictionary.
    fn dict(&self) -> Dict {
        // `/V` is the least version of the seed value parser the entries need (§12.7.5.5,
        // Table 234): 1 for the PDF 1.5 entries, 2 once `/MDP` (PDF 1.6) is there. It only binds
        // the signer when `/Ff` bit 3 asks for it, which isn't set here.
        let version = if self.mdp.is_some() { 2 } else { 1 };
        let mut d = dict_of([("Type", Object::name("SV")), ("V", Object::Integer(version))]);
        if let Some(filter) = &self.filter {
            d.insert("Filter", Object::name(filter));
        }
        if !self.sub_filters.is_empty() {
            d.insert(
                "SubFilter",
                Object::Array(self.sub_filters.iter().map(|s| Object::name(s)).collect()),
            );
        }
        if !self.reasons.is_empty() {
            d.insert(
                "Reasons",
                Object::Array(self.reasons.iter().map(|r| text_object(r)).collect()),
            );
        }
        if let Some(p) = self.mdp {
            d.insert("MDP", Object::Dict(dict_of([("P", Object::Integer(i64::from(p)))])));
        }
        let flags = self.required.iter().fold(0_u32, |acc, e| acc | e.flag());
        if flags != 0 {
            d.insert("Ff", Object::Integer(i64::from(flags)));
        }
        d
    }
}

impl From<&SignatureSeed> for SeedValue {
    fn from(seed: &SignatureSeed) -> Self {
        Self {
            filter: seed.filter.clone(),
            sub_filters: seed.sub_filters.clone(),
            reasons: seed.reasons.clone(),
            mdp: seed.mdp,
            required: seed.required.clone(),
        }
    }
}

/// The two entries of a signature field that are objects of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    /// `/Lock`.
    Lock,
    /// `/SV`.
    Seed,
}

impl Entry {
    /// The key in the field's dictionary.
    const fn key(self) -> &'static str {
        match self {
            Self::Lock => "Lock",
            Self::Seed => "SV",
        }
    }

    /// The `/Type` the dictionary has, and the keys it may have without one.
    const fn shape(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Lock => ("SigFieldLock", &["Type", "Action", "Fields", "P"]),
            Self::Seed => (
                "SV",
                &[
                    "Type",
                    "Ff",
                    "Filter",
                    "SubFilter",
                    "DigestMethod",
                    "V",
                    "Cert",
                    "Reasons",
                    "MDP",
                    "TimeStamp",
                    "LegalAttestation",
                    "AddRevInfo",
                    "LockDocument",
                    "AppearanceFilter",
                ],
            ),
        }
    }
}

/// The `/Lock` and `/SV` objects of a field that it may overwrite or free: found once per op.
///
/// An object is the field's own when it is that kind of dictionary (by its `/Type`, or by its
/// keys when it has none) and the field's entry is the only reference to it anywhere in the file:
/// not another field, a parent, a widget, a signature dictionary, an array, the trailer or the
/// field's other entry. A file can point `/Lock` at any object, such as the catalog or a page, or
/// share one dictionary, so anything else is left alone and the op writes a new object beside it.
/// When the references can't be listed, nothing is owned.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Owned {
    lock: Option<ObjRef>,
    seed: Option<ObjRef>,
}

impl Owned {
    /// What `field` owns. The references are listed once, by reading every object, and only when
    /// the field has an entry that may qualify.
    pub(super) fn of(doc: &laminapdf_model::Document, field: ObjRef) -> Result<Self> {
        let held = object_dict(doc, field)?.unwrap_or_default();
        let mut candidates: Vec<(Entry, ObjRef)> = Vec::new();
        for entry in [Entry::Lock, Entry::Seed] {
            if let Some(Object::Ref(r)) = held.get(entry.key())
                && is_kind(doc, *r, entry)?
            {
                candidates.push((entry, *r));
            }
        }
        if candidates.is_empty() {
            return Ok(Self::default());
        }
        let Ok(index) = doc.reference_index() else {
            return Ok(Self::default());
        };
        let mut owned = Self::default();
        for (entry, r) in candidates {
            let Ok(referrers) = doc.referrers(&index, r.num) else {
                continue;
            };
            let only_here = matches!(
                referrers.as_slice(),
                [one] if one.from.is_some_and(|f| f.num == field.num) && one.path == format!("/{}", entry.key())
            );
            if only_here {
                match entry {
                    Entry::Lock => owned.lock = Some(r),
                    Entry::Seed => owned.seed = Some(r),
                }
            }
        }
        Ok(owned)
    }

    const fn get(&self, entry: Entry) -> Option<ObjRef> {
        match entry {
            Entry::Lock => self.lock,
            Entry::Seed => self.seed,
        }
    }
}

/// Whether object `r` is a dictionary of `entry`'s kind.
fn is_kind(doc: &laminapdf_model::Document, r: ObjRef, entry: Entry) -> Result<bool> {
    let Some(target) = object_dict(doc, r)? else {
        return Ok(false);
    };
    let (kind, keys) = entry.shape();
    Ok(match target.get_name("Type") {
        Some(t) => t == kind.as_bytes(),
        None => target
            .iter()
            .all(|(k, _)| keys.iter().any(|allowed| k.as_bytes() == allowed.as_bytes())),
    })
}

/// Writes `dict` as an object of its own (§12.7.5.5 asks for an indirect reference): over the
/// object `owned` has for `entry`, else as a new one. Returns the reference the field holds.
fn write_entry(doc: &mut laminapdf_model::Document, owned: &Owned, entry: Entry, dict: Dict) -> Result<Object> {
    let at: ObjRef = match owned.get(entry) {
        Some(r) => {
            doc.cos_mut().edit().set(r, Object::Dict(dict))?;
            r
        }
        None => doc.cos_mut().edit().create(Object::Dict(dict))?,
    };
    Ok(Object::Ref(at))
}

/// Writes `/Lock`; `owned` is empty for a field being made.
pub(super) fn write_lock(doc: &mut laminapdf_model::Document, owned: &Owned, lock: &LockSpec) -> Result<Object> {
    write_entry(doc, owned, Entry::Lock, lock.dict())
}

/// Writes the `/Lock` of a field that has none, as an object of its own (the signing flow's way
/// into this writer).
pub(crate) fn write_new_lock(doc: &mut laminapdf_model::Document, lock: &LockSpec) -> Result<Object> {
    write_lock(doc, &Owned::default(), lock)
}

/// Writes `/SV`; `owned` is empty for a field being made.
pub(super) fn write_seed(doc: &mut laminapdf_model::Document, owned: &Owned, seed: &SeedValue) -> Result<Object> {
    write_entry(doc, owned, Entry::Seed, seed.dict())
}

/// Frees the object `owned` has for `entry`, before the entry is removed: nothing else refers to
/// it, so the save wouldn't otherwise drop it from an incremental update. An object that isn't
/// proven unreferenced is never deleted.
pub(super) fn release(doc: &mut laminapdf_model::Document, owned: &Owned, entry: Entry) -> Result<()> {
    if let Some(r) = owned.get(entry) {
        doc.cos_mut().edit().delete(r)?;
    }
    Ok(())
}

/// Refuses seed values that ask for a certification (`/MDP /P` of 1 to 3) in a file that is
/// certified already or holds any signature: a certification signature is the first and the only
/// one (ISO 32000-2 §12.8.2.2). A lock's `/P` is no certification and is never refused here: it
/// limits an approval signature too.
pub(super) fn check_certification(
    doc: &laminapdf_model::Document,
    form: &laminapdf_model::Form,
    seed: Option<&SeedValue>,
) -> Result<()> {
    if seed.is_none_or(|s| s.mdp.is_none_or(|p| p == 0)) {
        return Ok(());
    }
    if has_signature(doc, form)? {
        return Err(Error::InvalidOp(
            "a certification signature is the first and only one: this file is certified or signed already",
        ));
    }
    Ok(())
}

/// `/Lock`'s action on the wire: its binding name.
mod action {
    use laminapdf_model::LockAction;
    use serde::{Deserialize, Deserializer, Serializer};

    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde's `with` passes a reference")]
    pub(super) fn serialize<S: Serializer>(action: &LockAction, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(action.as_str())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<LockAction, D::Error> {
        let name = String::deserialize(d)?;
        LockAction::from_name(&name).ok_or_else(|| {
            let listed = LockAction::ALL.map(LockAction::as_str).join(", ");
            serde::de::Error::custom(format!("unknown lock action `{name}`, expected one of {listed}"))
        })
    }
}

/// The required seed entries on the wire: their binding names.
mod entries {
    use laminapdf_model::SeedEntry;
    use serde::{Deserialize, Deserializer, Serializer, ser::SerializeSeq};

    pub(super) fn serialize<S: Serializer>(entries: &[SeedEntry], s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(entries.len()))?;
        for entry in entries {
            seq.serialize_element(entry.as_str())?;
        }
        seq.end()
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<SeedEntry>, D::Error> {
        let names = Vec::<String>::deserialize(d)?;
        names
            .iter()
            .map(|name| {
                SeedEntry::from_name(name).ok_or_else(|| {
                    let listed = SeedEntry::ALL.map(SeedEntry::as_str).join(", ");
                    serde::de::Error::custom(format!("unknown seed entry `{name}`, expected one of {listed}"))
                })
            })
            .collect()
    }
}

/// Whether the file holds a signature or a certification already: a signed signature field, or
/// a `/Perms` entry for a certification (`/DocMDP`) or usage rights (`/UR3`, the older `/UR`).
pub(crate) fn has_signature(doc: &laminapdf_model::Document, form: &laminapdf_model::Form) -> Result<bool> {
    let perms = doc
        .catalog()?
        .get("Perms")
        .and_then(|p| laminapdf_cos::tolerant(doc.deref(p)).ok().flatten())
        .and_then(|p| p.as_dict().cloned());
    let in_perms = perms.is_some_and(|p| ["DocMDP", "UR3", "UR"].iter().any(|k| p.contains_key(k)));
    if in_perms || form.fields.iter().any(|f| f.signed) {
        return Ok(true);
    }
    // A repaired file's planner finds every signature dictionary by scanning, with or without a
    // field: so does this, so that one check serves the request and the planner alike.
    if !doc.was_repaired() {
        return Ok(false);
    }
    let cos = doc.cos();
    for num in cos.object_numbers() {
        let found = laminapdf_cos::tolerant(cos.object(num))?;
        if found.is_some_and(|o| o.as_dict().is_some_and(laminapdf_model::is_signature_dictionary)) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The TypeScript unions in this file's `tsify` attributes, which the compiler can't check
    /// against the enums, spelled as the enums spell them.
    #[test]
    fn the_wire_names_should_be_the_names_the_typescript_unions_list() {
        let source = include_str!("signature.rs");
        for name in LockAction::ALL.map(LockAction::as_str) {
            assert!(source.contains(&format!("\\\"{name}\\\"")), "lock action {name}");
            let json = serde_json::to_string(&LockSpec {
                action: LockAction::from_name(name).expect("a listed name"),
                fields: Vec::new(),
                permission: None,
            })
            .expect("a lock serialises");
            assert_eq!(json, format!("{{\"action\":\"{name}\"}}"));
        }
        for name in SeedEntry::ALL.map(SeedEntry::as_str) {
            assert!(source.contains(&format!("\\\"{name}\\\"")), "seed entry {name}");
            let seed: SeedValue =
                serde_json::from_str(&format!("{{\"filter\":\"F\",\"required\":[\"{name}\"]}}")).expect("a name reads");
            assert_eq!(seed.required.first().map(|e| e.as_str()), Some(name));
        }
    }

    #[test]
    fn an_unknown_action_or_entry_should_be_refused() {
        assert!(serde_json::from_str::<LockSpec>(r#"{"action":"some"}"#).is_err());
        assert!(serde_json::from_str::<SeedValue>(r#"{"required":["certificate"]}"#).is_err());
    }
}
