//! What changed after a signature, classified ([ADR 0020] §8; E10 plan §2.3): the bytes appended
//! after the signed revision are read against it, object by object, and every change is either
//! one the signature's `DocMDP` level and `FieldMDP` locks allow (a document timestamp or `/DSS`
//! data, a form fill, a signature, an annotation) or not.
//!
//! The classifier reads hostile files and fails closed: whatever it cannot read or bound is
//! [`ChangeClass::Other`], never allowed. Its work is counted as it goes (never after answers), so
//! the same file costs the same everywhere, and its limits are fixed. It never runs a script.
//!
//! How it decides, so each rule can be attacked:
//!
//! * The signed bytes are the file's prefix up to the end of the signature's `/ByteRange`; that
//!   prefix and the whole file are read as two documents.
//! * Both documents are walked from their trailers, and every object is reached in a *context*
//!   (the catalog, the `/DSS`, a form field, a page, an annotation list, an appearance, anything
//!   else). The context says what may change in it. An object reached in several contexts is
//!   judged in each, and the worst verdict stands, so a stream that is an appearance *and* a page's
//!   content may not change.
//! * Walking both documents finds hidden changes in either direction: content that was freed (the
//!   old walk), and objects a signed object quietly pointed at that now exist (the new walk).
//! * Where the file's structure itself cannot be trusted (a repaired file, a `/Prev` chain that
//!   skips the signed revision, an object body the cross-reference sections don't list) nothing is
//!   classified as allowed.
//!
//! The tables of what each level allows are `laminapdf-save`'s ([`DocMdpPermission::allows`]), so
//! the planner and the validator cannot disagree.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
//! [`DocMdpPermission::allows`]: laminapdf_save::DocMdpPermission::allows

mod analyse;
#[cfg(test)]
mod cases;
mod context;
mod defaults;
mod dss;
mod judge;
mod metadata;
mod structure;
mod walk;

pub(crate) use analyse::analyse;

use laminapdf_ops::ModificationClass;

/// How a change is classified.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ChangeClass {
    /// `/DSS` data, a document timestamp, a developer extension, or the document's metadata
    /// (`/Info`, XMP, the catalog's `/Version`): allowed at every `DocMDP` level, `/P 1` included.
    PermittedLtv,
    /// A form field's value or appearance.
    FormFill,
    /// A signature, or a signature field.
    Signature,
    /// An annotation added, changed or removed.
    Annotation,
    /// Anything else, or anything the level or a lock forbids: suspicious.
    Other,
}

impl ChangeClass {
    /// Every class, mildest first.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 5] = [
        Self::PermittedLtv,
        Self::FormFill,
        Self::Signature,
        Self::Annotation,
        Self::Other,
    ];

    /// The name the bindings use: `permittedLtv`, `formFill`, `signature`, `annotation` or
    /// `other`. The match is exhaustive, so a new class can't be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PermittedLtv => "permittedLtv",
            Self::FormFill => "formFill",
            Self::Signature => "signature",
            Self::Annotation => "annotation",
            Self::Other => "other",
        }
    }

    /// The class of change the save planner's table judges ([`ModificationClass`]), when it has
    /// one: `None` for the LTV class, which every level allows, and for `Other`, which none does.
    pub(crate) const fn planner_class(self) -> Option<ModificationClass> {
        match self {
            Self::FormFill => Some(ModificationClass::FormFill),
            Self::Signature => Some(ModificationClass::Signature),
            Self::Annotation => Some(ModificationClass::Annotation),
            Self::PermittedLtv | Self::Other => None,
        }
    }
}

/// A published attack family a finding matches ([ch. 04 §8.8]).
///
/// [ch. 04 §8.8]: https://github.com/laudebugs/laminapdf/blob/main/docs/research/pdf/04-interactive-security.md#88-attacks-on-signatures-ruhr-universität-bochum-pdf-insecurity-research
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum AttackPattern {
    /// Incremental saving (ISA): what the page shows was redefined after the signed range.
    IncrementalSaving,
    /// Shadow attacks (hide, replace, hide-and-replace): content that was signed is hidden,
    /// swapped or shown differently through an update.
    Shadow,
    /// The evil annotation attack (EAA): annotations added after a certification that allows them.
    EvilAnnotation,
    /// The sneaky signature attack (SSA): a signature field's appearance covering signed content.
    SneakySignature,
    /// A cross-reference or `%%EOF` trick: a `/Prev` chain that skips the signed revision, or
    /// objects the cross-reference sections don't list.
    XrefTrick,
}

impl AttackPattern {
    /// Every pattern.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 5] = [
        Self::IncrementalSaving,
        Self::Shadow,
        Self::EvilAnnotation,
        Self::SneakySignature,
        Self::XrefTrick,
    ];

    /// The name the bindings use: `incrementalSaving`, `shadow`, `evilAnnotation`,
    /// `sneakySignature` or `xrefTrick`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::IncrementalSaving => "incrementalSaving",
            Self::Shadow => "shadow",
            Self::EvilAnnotation => "evilAnnotation",
            Self::SneakySignature => "sneakySignature",
            Self::XrefTrick => "xrefTrick",
        }
    }
}

/// Why a change was classified as it was.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ChangeReason {
    /// `/DSS` validation data was added.
    DssData,
    /// A document timestamp was added.
    DocumentTimestamp,
    /// A developer extension was declared (`/Extensions`).
    Extensions,
    /// A form field's value or state changed.
    FieldValue,
    /// A form field's appearance changed.
    FieldAppearance,
    /// A form-wide setting changed (`/NeedAppearances`, `/DA`, `/Q`, `/DR`).
    FormSettings,
    /// The form's `/SigFlags` changed (how a viewer saves a signed file; it shows nothing).
    SignatureFlags,
    /// A signature was added.
    SignatureAdded,
    /// An empty signature field was added.
    SignatureFieldAdded,
    /// An annotation was added.
    AnnotationAdded,
    /// An annotation changed.
    AnnotationChanged,
    /// An annotation was removed.
    AnnotationRemoved,
    /// An object that shows the page, or anything a page reaches, was redefined.
    ContentChanged,
    /// An object that existed when it was signed was freed or no longer resolves.
    ObjectFreed,
    /// An object the signed file referred to but did not define now exists.
    ObjectRevived,
    /// The document catalog changed beyond what a revision may add.
    CatalogChanged,
    /// The page tree changed: a page added, removed, moved or its entries rewritten.
    PageTreeChanged,
    /// A form field changed beyond its value and appearance, or a field was removed or reordered.
    FormFieldChanged,
    /// A field was created that is not a signature field.
    FieldCreated,
    /// A field a `FieldMDP` lock covers changed.
    FieldLocked,
    /// A signature that exists was changed or removed.
    SignatureChanged,
    /// A signature or timestamp was added whose byte range does not cover the update that added it.
    SignatureNotBound,
    /// A signature or timestamp was added whose widget shows something on the page.
    VisibleSignature,
    /// An annotation of a kind that draws over the page (a stamp, free text, a shape, a redaction)
    /// was added or changed.
    CoveringAnnotation,
    /// A signature field was added whose appearance shows content but that holds no signature.
    UnsignedFieldAppearance,
    /// `/DSS` data that exists was overwritten or removed.
    DssOverwritten,
    /// The document information, the XMP metadata or the catalog's `/Version` changed, and
    /// nothing else: allowed at every level (since 0.9.0; `Other` before).
    MetadataChanged,
    /// The `DocMDP` level forbids a form fill.
    FormFillNotPermitted,
    /// The `DocMDP` level forbids a signature.
    SignatureNotPermitted,
    /// The `DocMDP` level forbids an annotation change.
    AnnotationNotPermitted,
    /// The file was damaged and repaired before it was read, so where its revisions end is a guess.
    Repaired,
    /// A `/Prev` chain skips the signed revision.
    PrevSkipsSignedRevision,
    /// An object's body sits in an appended revision that the revision's cross-reference section
    /// does not list.
    UnlistedObject,
    /// The signed revision could not be read as a file of its own.
    Unreadable,
    /// The file is bigger or deeper than one analysis reads: not all of it was.
    LimitReached,
}

impl ChangeReason {
    /// Every reason.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 35] = [
        Self::DssData,
        Self::DocumentTimestamp,
        Self::Extensions,
        Self::FieldValue,
        Self::FieldAppearance,
        Self::FormSettings,
        Self::SignatureFlags,
        Self::SignatureAdded,
        Self::SignatureFieldAdded,
        Self::AnnotationAdded,
        Self::AnnotationChanged,
        Self::AnnotationRemoved,
        Self::ContentChanged,
        Self::ObjectFreed,
        Self::ObjectRevived,
        Self::CatalogChanged,
        Self::PageTreeChanged,
        Self::FormFieldChanged,
        Self::FieldCreated,
        Self::FieldLocked,
        Self::SignatureChanged,
        Self::SignatureNotBound,
        Self::VisibleSignature,
        Self::CoveringAnnotation,
        Self::UnsignedFieldAppearance,
        Self::DssOverwritten,
        Self::MetadataChanged,
        Self::FormFillNotPermitted,
        Self::SignatureNotPermitted,
        Self::AnnotationNotPermitted,
        Self::Repaired,
        Self::PrevSkipsSignedRevision,
        Self::UnlistedObject,
        Self::Unreadable,
        Self::LimitReached,
    ];

    /// The name the bindings use, in camel case (`dssData`, `contentChanged`, …). The match is
    /// exhaustive, so a new reason can't be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::DssData => "dssData",
            Self::DocumentTimestamp => "documentTimestamp",
            Self::Extensions => "extensions",
            Self::FieldValue => "fieldValue",
            Self::FieldAppearance => "fieldAppearance",
            Self::FormSettings => "formSettings",
            Self::SignatureFlags => "signatureFlags",
            Self::SignatureAdded => "signatureAdded",
            Self::SignatureFieldAdded => "signatureFieldAdded",
            Self::AnnotationAdded => "annotationAdded",
            Self::AnnotationChanged => "annotationChanged",
            Self::AnnotationRemoved => "annotationRemoved",
            Self::ContentChanged => "contentChanged",
            Self::ObjectFreed => "objectFreed",
            Self::ObjectRevived => "objectRevived",
            Self::CatalogChanged => "catalogChanged",
            Self::PageTreeChanged => "pageTreeChanged",
            Self::FormFieldChanged => "formFieldChanged",
            Self::FieldCreated => "fieldCreated",
            Self::FieldLocked => "fieldLocked",
            Self::SignatureChanged => "signatureChanged",
            Self::SignatureNotBound => "signatureNotBound",
            Self::VisibleSignature => "visibleSignature",
            Self::CoveringAnnotation => "coveringAnnotation",
            Self::UnsignedFieldAppearance => "unsignedFieldAppearance",
            Self::DssOverwritten => "dssOverwritten",
            Self::MetadataChanged => "metadataChanged",
            Self::FormFillNotPermitted => "formFillNotPermitted",
            Self::SignatureNotPermitted => "signatureNotPermitted",
            Self::AnnotationNotPermitted => "annotationNotPermitted",
            Self::Repaired => "repaired",
            Self::PrevSkipsSignedRevision => "prevSkipsSignedRevision",
            Self::UnlistedObject => "unlistedObject",
            Self::Unreadable => "unreadable",
            Self::LimitReached => "limitReached",
        }
    }

    /// The change in plain words, for the warning a person reads.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::DssData => "Validation data was added for the signatures.",
            Self::DocumentTimestamp => "A document timestamp was added.",
            Self::Extensions => "A developer extension was declared.",
            Self::FieldValue => "A form field was filled in or changed.",
            Self::FieldAppearance => "How a form field looks was changed.",
            Self::FormSettings => "A form-wide setting was changed.",
            Self::SignatureFlags => "The form's signature flags were changed.",
            Self::SignatureAdded => "Another signature was added.",
            Self::SignatureFieldAdded => "An empty signature field was added.",
            Self::AnnotationAdded => "An annotation was added.",
            Self::AnnotationChanged => "An annotation was changed.",
            Self::AnnotationRemoved => "An annotation was removed.",
            Self::ContentChanged => "Something that shows on the page was redefined after signing.",
            Self::ObjectFreed => "Something that was signed was removed after signing.",
            Self::ObjectRevived => "Something the signed file pointed at but did not hold now exists.",
            Self::CatalogChanged => "The document's main structure was changed.",
            Self::PageTreeChanged => "The pages were added, removed, moved or rewritten.",
            Self::FormFieldChanged => "A form field was changed beyond filling it in, or removed.",
            Self::FieldCreated => "A form field that is not a signature field was added.",
            Self::FieldLocked => "A field that a signature locked was changed.",
            Self::SignatureChanged => "A signature that was made was changed or removed.",
            Self::SignatureNotBound => "A signature was added that does not cover the update that added it.",
            Self::VisibleSignature => "A signature was added whose appearance shows on the page.",
            Self::CoveringAnnotation => "An annotation was added or changed that draws over the page.",
            Self::UnsignedFieldAppearance => "A signature field that holds no signature was added with an appearance.",
            Self::DssOverwritten => "Validation data that was stored was overwritten or removed.",
            Self::MetadataChanged => "The document's information or metadata was changed.",
            Self::FormFillNotPermitted => "The certification does not allow filling in forms.",
            Self::SignatureNotPermitted => "The certification does not allow more signatures.",
            Self::AnnotationNotPermitted => "The certification does not allow annotations.",
            Self::Repaired => "The file was damaged and repaired, so what changed cannot be told.",
            Self::PrevSkipsSignedRevision => "The file's update chain skips the signed version.",
            Self::UnlistedObject => "An update holds an object its own index does not list.",
            Self::Unreadable => "The signed version could not be read on its own.",
            Self::LimitReached => "The file is too large to check everything that changed.",
        }
    }

    /// How the reason classifies the change.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn class(self) -> ChangeClass {
        match self {
            Self::DssData
            | Self::DocumentTimestamp
            | Self::Extensions
            | Self::SignatureFlags
            | Self::MetadataChanged => ChangeClass::PermittedLtv,
            Self::FieldValue | Self::FieldAppearance | Self::FormSettings => ChangeClass::FormFill,
            Self::SignatureAdded | Self::SignatureFieldAdded | Self::VisibleSignature => ChangeClass::Signature,
            Self::AnnotationAdded | Self::AnnotationChanged | Self::AnnotationRemoved | Self::CoveringAnnotation => {
                ChangeClass::Annotation
            }
            Self::ContentChanged
            | Self::ObjectFreed
            | Self::ObjectRevived
            | Self::CatalogChanged
            | Self::PageTreeChanged
            | Self::FormFieldChanged
            | Self::FieldCreated
            | Self::FieldLocked
            | Self::SignatureChanged
            | Self::SignatureNotBound
            | Self::UnsignedFieldAppearance
            | Self::DssOverwritten
            | Self::FormFillNotPermitted
            | Self::SignatureNotPermitted
            | Self::AnnotationNotPermitted
            | Self::Repaired
            | Self::PrevSkipsSignedRevision
            | Self::UnlistedObject
            | Self::Unreadable
            | Self::LimitReached => ChangeClass::Other,
        }
    }

    /// The published attack family the reason belongs to, when it is one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn pattern(self) -> Option<AttackPattern> {
        match self {
            Self::ContentChanged | Self::ObjectRevived => Some(AttackPattern::IncrementalSaving),
            Self::ObjectFreed | Self::PageTreeChanged | Self::CatalogChanged => Some(AttackPattern::Shadow),
            Self::AnnotationNotPermitted | Self::CoveringAnnotation => Some(AttackPattern::EvilAnnotation),
            Self::SignatureNotPermitted
            | Self::UnsignedFieldAppearance
            | Self::SignatureNotBound
            | Self::VisibleSignature => Some(AttackPattern::SneakySignature),
            Self::PrevSkipsSignedRevision | Self::UnlistedObject => Some(AttackPattern::XrefTrick),
            _ => None,
        }
    }
}

/// One change after a signature, classified.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub struct RevisionChange {
    /// The object that changed, when the change is one object's.
    pub object: Option<u32>,
    /// What the change is.
    pub reason: ChangeReason,
}

impl RevisionChange {
    /// A change of `object` for `reason`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(object: Option<u32>, reason: ChangeReason) -> Self {
        Self { object, reason }
    }

    /// How it is classified: [`ChangeReason::class`].
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn class(&self) -> ChangeClass {
        self.reason.class()
    }

    /// The attack family it belongs to: [`ChangeReason::pattern`]. On a change of an allowed class
    /// it is a hint, not a verdict: a legitimate second signer's visible signature names
    /// `SneakySignature`. Warn when the verdict is [`ModificationLevel::Other`] or the class is one
    /// the certification forbids.
    ///
    /// [`ModificationLevel::Other`]: crate::ModificationLevel::Other
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn pattern(&self) -> Option<AttackPattern> {
        self.reason.pattern()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_is_listed_once_and_named_once() {
        let mut names: Vec<&str> = ChangeReason::ALL.iter().map(|r| r.name()).collect();
        let before = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), before);
        let mut listed = ChangeReason::ALL.to_vec();
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(listed.len(), ChangeReason::ALL.len());
    }

    #[test]
    fn the_names_the_bindings_see_are_pinned() {
        assert_eq!(
            ChangeClass::ALL.map(ChangeClass::name),
            ["permittedLtv", "formFill", "signature", "annotation", "other"]
        );
        assert_eq!(
            AttackPattern::ALL.map(AttackPattern::name),
            [
                "incrementalSaving",
                "shadow",
                "evilAnnotation",
                "sneakySignature",
                "xrefTrick"
            ]
        );
        assert_eq!(
            ChangeReason::ALL.map(ChangeReason::name),
            [
                "dssData",
                "documentTimestamp",
                "extensions",
                "fieldValue",
                "fieldAppearance",
                "formSettings",
                "signatureFlags",
                "signatureAdded",
                "signatureFieldAdded",
                "annotationAdded",
                "annotationChanged",
                "annotationRemoved",
                "contentChanged",
                "objectFreed",
                "objectRevived",
                "catalogChanged",
                "pageTreeChanged",
                "formFieldChanged",
                "fieldCreated",
                "fieldLocked",
                "signatureChanged",
                "signatureNotBound",
                "visibleSignature",
                "coveringAnnotation",
                "unsignedFieldAppearance",
                "dssOverwritten",
                "metadataChanged",
                "formFillNotPermitted",
                "signatureNotPermitted",
                "annotationNotPermitted",
                "repaired",
                "prevSkipsSignedRevision",
                "unlistedObject",
                "unreadable",
                "limitReached",
            ]
        );
    }

    #[test]
    fn a_reason_that_attacks_a_signature_is_never_an_allowed_class() {
        // Two are named for the viewer and allowed where the level allows what they are.
        let named = [ChangeReason::VisibleSignature, ChangeReason::CoveringAnnotation];
        for reason in ChangeReason::ALL {
            if reason.pattern().is_some() && !named.contains(&reason) {
                assert_eq!(reason.class(), ChangeClass::Other, "{reason:?}");
            }
        }
    }
}

#[cfg(test)]
mod live;
