//! [`SanitiseReport`]: what a sanitising op removed, item by item, by the object numbers
//! `laminapdf reveal` lists (E11 plan §2.3). It holds object numbers, PDF names (types, keys)
//! and counts, never document text.

use serde::{Deserialize, Serialize};

use super::SanitiseCategory;

/// What kind of thing a sanitising op removed.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum RemovedKind {
    /// The document information dictionary (the trailer's `/Info`), with every entry.
    Info,
    /// The catalog's XMP metadata packet.
    Xmp,
    /// A metadata stream of an object other than the catalog (§14.3.2).
    MetadataStream,
    /// An object's `/PieceInfo` dictionary (§14.5): data an application keeps for itself.
    PieceInfo,
    /// A page's thumbnail image (`/Thumb`, §12.3.4).
    Thumbnail,
    /// A modification date an object keeps for itself (`/LastModified`, §14.6).
    LastModified,
    /// An annotation: a comment, markup or file attachment, with its popup and replies; in
    /// hidden content, one in an off layer or wholly outside the page.
    Annotation,
    /// An embedded file: a file specification with an `/EF` entry (§7.11.4).
    EmbeddedFile,
    /// An `/AF` entry: the files associated with an object (§14.13).
    AssociatedFiles,
    /// The catalog's `/Collection`: a portfolio's layout (§12.3.5).
    Collection,
    /// An action object deleted because it runs a script, launches, submits, imports, follows
    /// a link out of the file, or belongs to a chain that does; or a direct one of those, removed
    /// with its trigger. Its `/S` is the `subtype`.
    Action,
    /// A trigger taken out with what it fired: an `/OpenAction` action, a key of an `/AA`
    /// dictionary, an `/A` or `/PA` whose actions act outside the page, a named script. `object`
    /// is the first action it fired, `subtype` its `/S`, `trigger` the key. The action objects
    /// themselves are listed as [`RemovedKind::Action`] only when they were deleted.
    Trigger,
    /// Active content held outside an action: a 3D stream's `/OnInstantiate`, a rich-media
    /// `/Scripts` list, a rich-media annotation's `/RichMediaContent` and `/RichMediaSettings`
    /// (its assets and how they start), or the named renditions only a script can start
    /// (`/Names /Renditions`); the key is the `subtype`.
    Script,
    /// Something a viewer would fetch from another file or the web: a reference XObject's
    /// `/Ref` (§8.10.4; the form keeps its own content), a stream's external data (`/F`,
    /// `/FFilter`, `/FDecodeParms`, §7.3.8.2; `object` is the stream, `subtype` `F`), or a movie
    /// annotation's `/Movie` stored elsewhere (§13.4; `subtype` `Movie`).
    ExternalReference,
    /// The interactive form's XFA part (`/XFA`, §12.7.9).
    Xfa,
    /// One of the XFA part's packet streams (template, datasets, config, …).
    XfaPacket,
    /// An earlier revision of the file, which the full rewrite leaves out.
    Revision,
    /// An object nothing in the document references, which the full rewrite leaves out.
    UnreferencedObject,
    /// A trailer entry the format doesn't define (anything but `/Root`, `/Info`, `/Encrypt`,
    /// `/ID` and the cross-reference keys), with what it reaches: the key is the `subtype`.
    TrailerEntry,
    /// An object of a page's or a form's content that an optional content group the default
    /// configuration turns off hides (ISO 32000-2 §8.11), or a `Do` of an XObject whose own
    /// `/OC` is off. `holder` is the page or the form, `index` the page, `object` the XObject a
    /// `Do` drew, and `subtype` what it drew: `text`, `path`, `image`, `form`, `shading` or
    /// `xobject`.
    ///
    /// Added in 0.7.0.
    LayerContent,
    /// An object of a page's content that lies wholly outside the page (its `CropBox`, §14.11.2),
    /// named as [`RemovedKind::LayerContent`] is.
    ///
    /// Added in 0.7.0.
    OffPageContent,
    /// Text `laminapdf reveal` counts as hidden: one item per text object and reason, whose
    /// `subtype` is `low-contrast` (near white on nothing), `tiny` (under 1 point), `covered`
    /// (painted over by the page's content) or `off-page` (a run wholly outside the page
    /// in a text object that has text on it). `holder` is the page, with its `index`, or, for
    /// text every drawing of a Form XObject hides, the form. The glyphs that go leave a gap as
    /// wide as they were.
    ///
    /// Added in 0.7.0.
    HiddenText,
    /// An optional content group the default configuration turned off, taken out of
    /// `/OCProperties` once nothing that stays names it.
    ///
    /// Added in 0.7.0.
    OptionalContentGroup,
    /// Replacement text that could carry removed text: a structure element's `/ActualText`,
    /// `/Alt` or `/E` when content it owns went (`object` is the element), or a marked
    /// sequence's property list that went with all it held.
    ///
    /// Added in 0.7.0.
    AlternateText,
}

/// Why something hidden stayed (`laminapdf.sanitise/1`'s `hiddenKept`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum KeptKind {
    /// Text drawn invisible (render mode 3 or 7): OCR'd scans draw their text layer so, and it
    /// stays, so search and copy still work. `count` runs on page `index`.
    InvisibleText,
    /// Text wholly outside its clip. `count` runs on page `index`.
    ClippedText,
    /// An unapplied redaction (a `Redact` annotation), which stays so the sign that the redaction
    /// never happened stays: `object` on page `index`. Apply it,
    /// then sanitise.
    RedactionMark,
    /// Hidden text drawn inside a Form XObject that stays: another place that draws the form
    /// shows it, or may (an annotation's appearance, a pattern, text that would need a
    /// different gap there), or it can't be taken out. `count` glyphs on page `index`.
    HiddenTextInForm,
    /// Content or an annotation in an optional content group whose state can't be decided (a
    /// membership or expression no standard defines, a group outside the configuration's
    /// intent, a name the resources don't hold): `count` objects of the page or form, or the
    /// annotation `object`.
    UndecidedLayer,
    /// An off group that content which stays still names: it stays off. `object` is the group.
    LayerInUse,
    /// Content that can't be taken out: it clips what follows, or its glyphs can't be measured.
    /// `count` objects of page `index` or form `object`.
    NotRemovable,
    /// Content that can't be read: page `index`, or form `object`.
    UnreadableContent,
    /// A form field's widget in an off group or wholly outside the page: `object` on page
    /// `index`.
    FormField,
    /// Text an annotation's appearance covers (a comment's box, an unapplied redaction): the
    /// annotation can be moved or removed, so the text isn't hidden content. `count` runs on
    /// page `index`.
    CoveredByAnnotation,
    /// Content outside the page by its box whose ink may still reach onto it: a wide stroke, a
    /// tall glyph, or text in a Type 3 font (whose glyphs may draw anywhere), however far off.
    /// `count` objects on page `index`. Or an annotation a viewer may draw onto the page
    /// though its `/Rect` is off it ([`laminapdf_model::OffPage::MayReach`]): the annotation
    /// `object`.
    NearPageEdge,
    /// Text drawn under a blend mode other than `Normal` or a soft mask, whose colour on the
    /// page can't be told, so it isn't judged low contrast: `count` text objects on page
    /// `index`.
    BlendedText,
    /// Replacement text (`/ActualText`, `/Alt`, `/E`) that could carry content that went and
    /// that the strip couldn't clear: a named property list shared through the resources, or a
    /// structure element of a form's content. `object` is the form or page.
    AlternateTextKept,
    /// Covered text (a box painted over it, as a failed redaction leaves) that went but left a
    /// gap as wide as it was, since its line couldn't be laid out again with the fixed 2 em gap
    /// a redaction leaves: the gap's width can tell the text. `count` text objects on page
    /// `index`.
    CoveredTextWidth,
}

/// Something hidden that a sanitise kept, and why.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct KeptItem {
    /// Why it stayed.
    pub kind: KeptKind,
    /// The object it is, or that holds it (a form, an annotation, a group).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub object: Option<u32>,
    /// The 0-based page it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub index: Option<u32>,
    /// How many: runs, glyphs or objects, as [`KeptKind`] says.
    pub count: u32,
}

impl KeptItem {
    #[cfg(feature = "content-edit")]
    pub(crate) fn new(kind: KeptKind, object: Option<u32>, index: Option<u32>, count: usize) -> Self {
        Self {
            kind,
            object,
            index,
            count: u32::try_from(count).unwrap_or(u32::MAX),
        }
    }
}

/// One thing a sanitising op removed.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct Removed {
    /// What it was.
    pub kind: RemovedKind,
    /// Its object number, as `laminapdf reveal` lists it; absent for a direct object (then
    /// [`holder`](Self::holder) says where it was).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub object: Option<u32>,
    /// The object that held it (the page, annotation, field or catalog), when that is an
    /// object of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub holder: Option<u32>,
    /// The 0-based page it was on, for an annotation; the revision's 0-based index, oldest
    /// first, for a revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub index: Option<u32>,
    /// An annotation's `/Subtype` or an action's `/S`, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub subtype: Option<String>,
    /// What fired an action: `OpenAction`, `A` (activating its owner), `AA/<key>` or
    /// `JavaScript` (the document's named scripts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub trigger: Option<String>,
}

impl Removed {
    /// An item of `kind` at `object`.
    pub(crate) const fn new(kind: RemovedKind, object: Option<u32>) -> Self {
        Self {
            kind,
            object,
            holder: None,
            index: None,
            subtype: None,
            trigger: None,
        }
    }

    pub(crate) const fn held_by(mut self, holder: Option<u32>) -> Self {
        self.holder = holder;
        self
    }

    pub(crate) const fn at(mut self, index: Option<u32>) -> Self {
        self.index = index;
        self
    }

    pub(crate) fn of_subtype(mut self, subtype: Option<String>) -> Self {
        self.subtype = subtype;
        self
    }

    pub(crate) fn fired_by(mut self, trigger: String) -> Self {
        self.trigger = Some(trigger);
        self
    }
}

/// Something a sanitising op did that changes more than the data it names.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "kebab-case", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum SanitiseWarning {
    /// The form was XFA only (no `AcroForm` fields to fall back on), so it won't show as it
    /// did: what the XFA part drew is gone.
    XfaOnlyContentRemoved,
    /// These form fields lost their format and keystroke scripts with the rest of the active
    /// content, so their values no longer format as typed (ADR 0021 §3).
    FieldFormattingRemoved {
        /// The fields' (or their widgets') object numbers, ascending.
        fields: Vec<u32>,
    },
    /// Unapplied redactions stayed when the comments went: removing one would hide nothing and
    /// drop the only sign that the redaction never happened. Apply them, then sanitise.
    RedactionMarksKept {
        /// The `Redact` annotations' object numbers.
        annotations: Vec<u32>,
    },
    /// What `laminapdf reveal` calls hidden content stayed: layers that are off, content outside
    /// the page, and text drawn so no one sees it. This build can't remove it: it was built
    /// without content editing (the WebAssembly base module), which the `hidden-content`
    /// category needs.
    HiddenContentKept,
    /// The XMP packet went with the metadata, and with it the file's PDF/A or PDF/UA claim:
    /// the file no longer says it conforms.
    ConformanceClaimRemoved {
        /// The PDF/A part the packet claimed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        pdfa: Option<u8>,
        /// The PDF/UA part the packet claimed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", tsify(optional))]
        pdfua: Option<u8>,
    },
}

impl SanitiseWarning {
    /// Every code, in the order `fixtures/codes.json`'s `opWarnings` lists them, after the
    /// conformance warnings.
    ///
    /// Added in 0.7.0.
    pub const CODES: &'static [&'static str] = &[
        "field-formatting-removed",
        "xfa-only-content-removed",
        "conformance-claim-removed",
        "redaction-marks-kept",
        "hidden-content-kept",
    ];

    /// The stable kebab-case code, as the JSON form's `code`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::FieldFormattingRemoved { .. } => "field-formatting-removed",
            Self::XfaOnlyContentRemoved => "xfa-only-content-removed",
            Self::ConformanceClaimRemoved { .. } => "conformance-claim-removed",
            Self::RedactionMarksKept { .. } => "redaction-marks-kept",
            Self::HiddenContentKept => "hidden-content-kept",
        }
    }

    /// The kind ([ADR 0026] §2), as `fixtures/codes.json` lists it: `usage` for what the
    /// removals did, `unsupported` for what this release can't remove yet.
    ///
    /// [ADR 0026]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0026-error-and-diagnostic-contract.md
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn kind(&self) -> laminapdf_cos::ErrorKind {
        match self {
            Self::HiddenContentKept => laminapdf_cos::ErrorKind::Unsupported,
            _ => laminapdf_cos::ErrorKind::Usage,
        }
    }
}

/// What a sanitising op removed (`laminapdf.sanitise/1`, E11 plan §2.3): one list per
/// category, each item named by its object number as `laminapdf reveal` lists it; the
/// categories it left alone; and what the removals changed besides.
///
/// Every sanitising op needs a full rewrite, which keeps only what the document references, so
/// [`history`](Self::history) always lists the earlier revisions and the unreferenced objects
/// the save leaves out, whichever categories ran. Before the op returns it checks the document
/// again, and finding anything left in a category it ran fails it with `sanitise-incomplete`
/// (`sanitise-limit` when the file is too large or deep to sanitise).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SanitiseReport {
    /// [`SanitiseReport::SCHEMA`].
    pub schema: String,
    /// The categories that ran, in report order.
    pub categories: Vec<SanitiseCategory>,
    /// The categories left alone.
    pub kept: Vec<SanitiseCategory>,
    /// Info, XMP, metadata streams, `/PieceInfo` and thumbnails.
    pub metadata: Vec<Removed>,
    /// Comments and markup, with their popups and replies.
    pub annotations: Vec<Removed>,
    /// Embedded files, `/AF` entries and a portfolio's collection.
    pub attachments: Vec<Removed>,
    /// Actions and scripts, and the XFA part with its packets.
    pub active_content: Vec<Removed>,
    /// Content in off layers, content outside the page, hidden text, annotations in off layers
    /// or wholly outside the page, and the off groups themselves.
    ///
    /// Added in 0.7.0.
    pub hidden_content: Vec<Removed>,
    /// What hidden content stayed, and why: invisible and clipped text, unapplied redactions,
    /// and what couldn't be decided or taken out.
    ///
    /// Added in 0.7.0.
    pub hidden_kept: Vec<KeptItem>,
    /// Earlier revisions and unreferenced objects, which the full rewrite leaves out.
    pub history: Vec<Removed>,
    /// What the removals changed besides.
    pub warnings: Vec<SanitiseWarning>,
}

impl SanitiseReport {
    /// The report's schema id.
    ///
    /// Added in 0.7.0.
    pub const SCHEMA: &'static str = "laminapdf.sanitise/1";

    /// An empty report for a run of `categories`.
    pub(crate) fn new(categories: &[SanitiseCategory]) -> Self {
        let mut report = Self {
            schema: Self::SCHEMA.to_owned(),
            categories: Vec::new(),
            kept: Vec::new(),
            metadata: Vec::new(),
            annotations: Vec::new(),
            attachments: Vec::new(),
            active_content: Vec::new(),
            hidden_content: Vec::new(),
            hidden_kept: Vec::new(),
            history: Vec::new(),
            warnings: Vec::new(),
        };
        report.add_categories(categories);
        report
    }

    fn add_categories(&mut self, categories: &[SanitiseCategory]) {
        for c in categories.iter().copied().chain([SanitiseCategory::History]) {
            if !self.categories.contains(&c) {
                self.categories.push(c);
            }
        }
        self.categories.sort_unstable();
        self.kept = SanitiseCategory::ALL
            .into_iter()
            .filter(|c| !self.categories.contains(c))
            .collect();
    }

    /// How many items it lists as removed.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn removed_count(&self) -> usize {
        self.metadata.len()
            + self.annotations.len()
            + self.attachments.len()
            + self.active_content.len()
            + self.hidden_content.len()
            + self.history.len()
    }

    /// Whether it removed nothing: the "Nothing hidden to remove" state.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.removed_count() == 0
    }

    /// Adds what a later op of the same transaction removed. The revisions and unreferenced
    /// objects are the later op's, which describe the document as the save will find it, and so
    /// is what hidden content stays when the later op looked at it; the trailer entries an
    /// earlier op took out stay listed.
    pub(crate) fn merge(&mut self, other: &Self) {
        self.add_categories(&other.categories);
        self.metadata.extend(other.metadata.iter().cloned());
        self.annotations.extend(other.annotations.iter().cloned());
        self.attachments.extend(other.attachments.iter().cloned());
        self.active_content.extend(other.active_content.iter().cloned());
        self.hidden_content.extend(other.hidden_content.iter().cloned());
        // What hidden content stays describes the document as the later op found it, which
        // holds what the earlier op kept.
        if other.categories.contains(&SanitiseCategory::HiddenContent) {
            self.hidden_kept.clone_from(&other.hidden_kept);
        }
        let earlier: Vec<Removed> = self
            .history
            .iter()
            .filter(|r| r.kind == RemovedKind::TrailerEntry)
            .cloned()
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        self.history = earlier
            .into_iter()
            .chain(other.history.iter().cloned())
            .filter(|r| seen.insert(r.clone()))
            .collect();
        for w in &other.warnings {
            if !self.warnings.contains(w) {
                self.warnings.push(w.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SanitiseWarning;
    use crate::test_codes as codes;

    fn samples() -> [SanitiseWarning; 5] {
        [
            SanitiseWarning::FieldFormattingRemoved { fields: vec![1] },
            SanitiseWarning::XfaOnlyContentRemoved,
            SanitiseWarning::ConformanceClaimRemoved {
                pdfa: Some(2),
                pdfua: None,
            },
            SanitiseWarning::RedactionMarksKept { annotations: vec![1] },
            SanitiseWarning::HiddenContentKept,
        ]
    }

    #[test]
    fn codes_lists_every_variant_in_order_and_the_json_form_carries_it() {
        assert_eq!(samples().map(|w| w.code()), SanitiseWarning::CODES);
        for w in samples() {
            assert_eq!(serde_json::to_value(&w).unwrap_or_default()["code"], w.code());
        }
    }

    #[test]
    fn every_variant_has_the_kind_codes_json_lists() {
        codes::assert_kinds_match(samples().iter().map(|w| (w.code(), w.kind().as_str())));
    }
}
