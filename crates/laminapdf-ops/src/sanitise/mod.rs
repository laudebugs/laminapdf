//! The sanitiser (E11 plan §2.3): ops that remove what a document holds beyond its visible
//! pages, one category each, and [`Sanitise`], which runs the ones it names in one op. Each
//! reports what it removed ([`SanitiseReport`]) by the object numbers `laminapdf reveal` lists,
//! then checks the document again: anything left in a category it ran fails it with
//! `sanitise-incomplete`, a file too large or deep for its work budget fails it with
//! `sanitise-limit`, and either way the transaction rolls back.
//!
//! Every one needs a full rewrite (class `Document`), which keeps only what the document
//! references: earlier revisions, the free list and orphaned objects go with it, so a
//! sanitised file is always one revision. On a signed file that is a conflict the save planner
//! reports before the op applies ([ADR 0007] §2).
//!
//! [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md

mod active;
mod annotations;
mod attachments;
#[cfg(feature = "content-edit")]
mod hidden;
mod metadata;
mod report;
mod scan;
#[cfg(test)]
mod tests;
pub(crate) mod walk;

use std::collections::BTreeSet;

use laminapdf_model::{ActionKind, PageId};
use serde::{Deserialize, Serialize};

pub use report::{KeptItem, KeptKind, Removed, RemovedKind, SanitiseReport, SanitiseWarning};

use crate::error::{Error, Result};
use crate::op::Effect;
use walk::Budget;

/// What a sanitising op removes, by `laminapdf reveal`'s category names.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum SanitiseCategory {
    /// Earlier revisions and unreferenced objects: the full rewrite every sanitising op needs
    /// drops them, so this category always runs.
    History,
    /// The Info dictionary, XMP, object-level metadata streams, `/PieceInfo` and thumbnails
    /// ([`StripMetadata`]).
    Metadata,
    /// Embedded files, `/AF` entries, `FileAttachment` annotations and portfolio collections
    /// ([`StripAttachments`]).
    Attachments,
    /// Scripts, actions that launch, submit, import or leave the file, every action a trigger
    /// fires on its own, and XFA ([`StripActiveContent`]).
    ActiveContent,
    /// Comments and markup: every annotation but links, widgets, popups and unapplied
    /// redactions ([`StripAnnotations`]).
    Annotations,
    /// Content in optional content groups that are off, content and annotations wholly outside
    /// the page, and low-contrast, tiny and covered text ([`StripHiddenContent`]). It needs content editing
    /// (the `content-edit` feature): a build without it leaves hidden content in place, lists
    /// the category as kept and warns `hidden-content-kept`.
    ///
    /// Added in 0.7.0.
    HiddenContent,
}

impl SanitiseCategory {
    /// Every category, in report order.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 6] = [
        Self::History,
        Self::Metadata,
        Self::Attachments,
        Self::ActiveContent,
        Self::Annotations,
        Self::HiddenContent,
    ];
}

macro_rules! strip_op {
    ($(#[$doc:meta])* $name:ident, $category:ident, $wire:literal) => {
        $(#[$doc])*
        ///
        /// It needs a full rewrite and has class `Document`; undo puts back everything it
        /// removed. Its report is [`Applied::sanitised`](crate::Applied::sanitised). It fails
        /// with `sanitise-incomplete` when its check after the removals finds something left,
        /// and with `sanitise-limit` when the file is too large or deep to sanitise.
        ///
        /// ```
        #[doc = concat!("use laminapdf_ops::{Op, ", stringify!($name), "};")]
        ///
        #[doc = concat!("let op = Op::from(", stringify!($name), "::new());")]
        #[doc = concat!("assert_eq!(serde_json::to_string(&op)?, r#\"{\"op\":\"", $wire, "\",\"args\":{}}\"#);")]
        /// assert!(op.requires_rewrite());
        /// # Ok::<(), serde_json::Error>(())
        /// ```
        ///
        /// Added in 0.7.0.
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
        #[non_exhaustive]
        pub struct $name {}

        impl $name {
            /// The op.
            ///
            /// Added in 0.7.0.
            #[must_use]
            pub const fn new() -> Self {
                Self {}
            }

            pub(crate) fn apply_to(doc: &mut laminapdf_model::Document) -> Result<Effect> {
                run(doc, &[SanitiseCategory::$category], false)
            }
        }
    };
}

strip_op!(
    /// Removes the document's metadata: the Info dictionary, the XMP packet (and with it any
    /// PDF/A or PDF/UA claim, which the report's warnings name), every object's metadata
    /// stream and `/PieceInfo`, and page thumbnails (ISO 32000-2 §14.3, §14.5, §12.3.4).
    StripMetadata,
    Metadata,
    "stripMetadata"
);

strip_op!(
    /// Removes comments and markup: every annotation but links, widgets and popups, with the
    /// popups and replies that belong to them, `Locked` or not. Unapplied redactions stay, and
    /// the report's warnings name them: apply them first.
    StripAnnotations,
    Annotations,
    "stripAnnotations"
);

strip_op!(
    /// Removes attachments: the `/EmbeddedFiles` name tree, every `/AF` entry, `FileAttachment`
    /// annotations, a portfolio's `/Collection`, and the file specifications and embedded
    /// streams themselves (§7.11.4, §14.13, §12.3.5).
    StripAttachments,
    Attachments,
    "stripAttachments"
);

#[cfg(feature = "content-edit")]
strip_op!(
    /// Removes hidden content (§8.11, §14.11.2): what optional content groups the default
    /// configuration turns off hide (marked content, XObjects and annotations with an off
    /// `/OC`), content and annotations wholly outside the page (a popup follows its parent),
    /// and text `laminapdf reveal` flags as low contrast, tiny or covered; then the off groups
    /// out of `/OCProperties`. Text stays text: nothing is flattened, and a glyph that goes
    /// leaves a gap as wide as it was. Invisible text (OCR layers), clipped text, form fields'
    /// widgets, unapplied redactions and what can't be decided stay, and the report's
    /// `hiddenKept` lists them. A form drawn in several places loses the same content in each:
    /// its hidden text goes only when every place that draws it hides it. Only in builds with
    /// content editing (the `content-edit` feature).
    StripHiddenContent,
    HiddenContent,
    "stripHiddenContent"
);

strip_op!(
    /// Removes active content (§12.6, §12.7.9; ADR 0021): the `/JavaScript` name tree, an
    /// `/OpenAction` action (a destination stays), every `/AA` dictionary, every `/A` whose
    /// actions run a script, launch, submit, import or go out of the file (`GoToR`, `URI`, or a
    /// target that is another file or the web), rich media (`/RichMediaContent`, its settings and
    /// scripts) and 3D scripts, the named renditions (`/Names /Renditions`), what would be
    /// fetched from elsewhere (a reference XObject's `/Ref`, a stream's external data `/F`,
    /// `/FFilter` and `/FDecodeParms`, a movie stored in another file, an output intent's
    /// `/DestOutputProfileRef` and an image's or form's `/OPI`), and
    /// the form's XFA part whole, with its packet streams and the catalog's `/NeedsRendering`.
    /// The `AcroForm` fields stay as the XFA form's static fallback. The report's warnings name
    /// the fields that lose their format and keystroke scripts, and say when the form was XFA
    /// only and won't show as it did.
    StripActiveContent,
    ActiveContent,
    "stripActiveContent"
);

/// Removes every category it names in one op, as the Sanitise dialog does: the strip ops'
/// removals together, one undo step, and one [`SanitiseReport`] whose `kept` lists the
/// categories left alone. `history` always runs (the full rewrite drops earlier revisions
/// whatever else runs), so naming it changes nothing. On a file with nothing to remove it
/// still asks the next save for a full rewrite
/// ([`Document::rewrite_requested`](crate::Document::rewrite_requested)).
///
/// It needs a full rewrite and has class `Document`. It fails with `sanitise-incomplete` when
/// its check after the removals finds something left, and with `sanitise-limit` when the file
/// is too large or deep to sanitise.
///
/// ```
/// use laminapdf_ops::{Op, Sanitise, SanitiseCategory};
///
/// let op: Op = serde_json::from_str(r#"{ "op": "sanitise", "args": { "categories": ["metadata", "active-content"] } }"#)?;
/// assert_eq!(op, Op::from(Sanitise::new(vec![SanitiseCategory::Metadata, SanitiseCategory::ActiveContent])));
/// assert!(op.requires_rewrite());
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct Sanitise {
    /// The categories to remove.
    pub categories: Vec<SanitiseCategory>,
}

impl Sanitise {
    /// The op that removes `categories`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(categories: Vec<SanitiseCategory>) -> Self {
        Self { categories }
    }

    /// The op that removes every category.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn all() -> Self {
        Self::new(SanitiseCategory::ALL.to_vec())
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document) -> Result<Effect> {
        run(doc, &self.categories, true)
    }
}

/// Runs the removals of `categories`, checks the document again, and lists what the rewrite
/// will leave out besides. `sanitise` is set for [`Sanitise`], whose report says, in a build
/// without content editing, that hidden content stayed.
fn run(doc: &mut laminapdf_model::Document, categories: &[SanitiseCategory], sanitise: bool) -> Result<Effect> {
    // A build without content editing can't remove hidden content: the report lists it as kept.
    let categories: Vec<SanitiseCategory> = categories
        .iter()
        .copied()
        .filter(|c| cfg!(feature = "content-edit") || *c != SanitiseCategory::HiddenContent)
        .collect();
    let categories = categories.as_slice();
    let mut report = SanitiseReport::new(categories);
    let mut pages: BTreeSet<PageId> = BTreeSet::new();
    let budget = Budget::new();
    let wants = |c| categories.contains(&c);
    strip_trailer(doc, &mut report);
    // Actions first, so those of annotations removed later are listed too; metadata last, so
    // it finds the metadata of every object the others left.
    if wants(SanitiseCategory::ActiveContent) {
        active::strip(doc, &mut report, &budget)?;
    }
    if wants(SanitiseCategory::Attachments) {
        attachments::strip(doc, &mut report, &mut pages, &budget)?;
    }
    if wants(SanitiseCategory::Annotations) {
        let (removed, touched) = annotations::remove(doc, annotations::comments, true, &budget)?;
        report.annotations.extend(removed);
        pages.extend(touched);
        let kept = annotations::redactions(doc)?;
        if !kept.is_empty() {
            report
                .warnings
                .push(SanitiseWarning::RedactionMarksKept { annotations: kept });
        }
    }
    #[cfg(feature = "content-edit")]
    let hidden = if wants(SanitiseCategory::HiddenContent) {
        Some(hidden::strip(doc, &mut report, &mut pages, &budget)?)
    } else {
        None
    };
    if wants(SanitiseCategory::Metadata) {
        metadata::strip(doc, &mut report, &budget)?;
    }
    // A build without content editing can't look at hidden content at all.
    #[cfg(not(feature = "content-edit"))]
    if sanitise {
        report.warnings.push(SanitiseWarning::HiddenContentKept);
    }
    #[cfg(feature = "content-edit")]
    let _ = sanitise;
    #[cfg(feature = "content-edit")]
    let left = match &hidden {
        Some(check) => hidden::residue(doc, check, &budget)?,
        None => 0,
    };
    #[cfg(not(feature = "content-edit"))]
    let left = 0;
    finish(doc, report, pages, &budget, left)
}

/// Drops the trailer keys the format doesn't define, and so what only they reach: the full
/// writer keeps every trailer key, so data hung there would ship (E11 plan §2.3's history).
fn strip_trailer(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport) {
    let mut trailer = doc.trailer().clone();
    let extra: Vec<String> = trailer
        .iter()
        .filter(|(k, _)| !scan::TRAILER_KEYS.iter().any(|t| t.as_bytes() == k.as_bytes()))
        .map(|(k, _)| String::from_utf8_lossy(k.as_bytes()).into_owned())
        .collect();
    for key in &extra {
        if let Some(value) = trailer.remove(key) {
            report
                .history
                .push(Removed::new(RemovedKind::TrailerEntry, walk::number(&value)).of_subtype(Some(key.clone())));
        }
    }
    if !extra.is_empty() {
        doc.cos_mut().edit().set_trailer(trailer);
    }
}

/// The check after the removals: the disclosure scan (what `laminapdf reveal` reads), the
/// scan over what the save will write ([`scan::residue`]) and, for hidden content, what
/// `hidden::residue` found (`hidden_left`) must find nothing in the categories that ran, or the
/// op fails with `sanitise-incomplete`. Then the history: the earlier revisions
/// and the objects nothing references, which the rewrite leaves out.
fn finish(
    doc: &laminapdf_model::Document,
    mut report: SanitiseReport,
    pages: BTreeSet<PageId>,
    budget: &Budget,
    hidden_left: usize,
) -> Result<Effect> {
    let found = doc.disclosure()?;
    let left = hidden_left + residue(doc, &found, &report.categories) + scan::residue(doc, &report.categories, budget)?;
    if left > 0 {
        return Err(Error::SanitiseIncomplete(left));
    }
    let revisions = doc.cos().revisions();
    report.history.extend(
        (0..revisions.saturating_sub(1))
            .map(|i| Removed::new(RemovedKind::Revision, None).at(u32::try_from(i).ok()))
            .chain(
                found
                    .unreferenced
                    .iter()
                    .map(|n| Removed::new(RemovedKind::UnreferencedObject, Some(*n))),
            ),
    );
    Ok(Effect {
        pages: pages.into_iter().collect(),
        removed: true,
        sanitised: Some(report),
        ..Effect::default()
    })
}

/// How many items `found` (the disclosure scan of the document after the removals) still
/// lists in `categories`: what `laminapdf reveal` would find there, and the links out of the
/// file [`StripActiveContent`] removes besides.
fn residue(
    doc: &laminapdf_model::Document,
    found: &laminapdf_model::Disclosure,
    categories: &[SanitiseCategory],
) -> usize {
    categories
        .iter()
        .map(|c| match c {
            // `hidden::residue` checks hidden content, against the groups it kept.
            SanitiseCategory::History | SanitiseCategory::HiddenContent => 0,
            SanitiseCategory::Metadata => {
                usize::from(doc.trailer().contains_key("Info"))
                    + usize::from(found.xmp.is_some())
                    + found.metadata_streams.len()
                    + found.piece_info.len()
                    + found.thumbnails.len()
            }
            SanitiseCategory::Attachments => found.attachments.len(),
            SanitiseCategory::ActiveContent => {
                // Not `actions_truncated`: the disclosure scan stops listing after enough
                // actions, internal ones included; the scan over what is written reads them all.
                usize::from(found.xfa)
                    + found.active_holders.len()
                    + found
                        .actions
                        .iter()
                        .filter(|a| a.is_active_content() || matches!(a.kind, ActionKind::Uri | ActionKind::GoToR))
                        .count()
            }
            // Unapplied redactions stay, and the report names them.
            SanitiseCategory::Annotations => found
                .annotations
                .iter()
                .filter(|a| !a.is_plain() && a.subtype != "Redact")
                .count(),
        })
        .sum()
}
