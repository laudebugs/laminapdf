//! `ReplaceText`: change the text of many runs, on many pages, in one op (ADR 0022 §5; E7 plan
//! §2.1; E7g). A search-and-replace names each match as the glyphs it covers and the text that
//! takes their place; every one is an [`EditText`] of those glyphs, applied from the last match
//! of a page to the first so the names of the earlier ones stay what the op says.

use std::collections::BTreeSet;

use laminapdf_model::PageId;
use serde::{Deserialize, Serialize};

use super::{EditText, TextRunRef, plan_edit_text};
use crate::annot::AnnotFont;
use crate::blob::BlobStore;
use crate::error::{Error, Result};
use crate::op::Effect;
use crate::text_edit::TextEditReport;

/// One match of a search and the text that replaces it: the glyphs it covers, which must be
/// drawn by one show operator in one font, and the new text. On the wire:
/// `{ "page": "p12.0", "run": { "object": { "ordinal": 3, "hash": "a3f1c2d4e5f60718" }, "start": 4, "end": 7 }, "text": "bar" }`.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct TextReplacement {
    /// The page.
    #[serde(with = "crate::wire::page_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub page: PageId,
    /// The glyphs of the match, as [`text_runs`](super::text_runs) names their object and
    /// their place among its glyphs.
    pub run: TextRunRef,
    /// The text that takes their place; empty deletes them.
    pub text: String,
}

impl TextReplacement {
    /// The match `run` on `page`, replaced by `text`.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn new(page: PageId, run: TextRunRef, text: String) -> Self {
        Self { page, run, text }
    }

    fn edit(&self, fonts: &[AnnotFont]) -> EditText {
        EditText::new(self.page.clone(), self.run, self.text.clone()).with_fonts(fonts.to_vec())
    }
}

/// Replaces the text of the matches of a search, across pages, in one op and so one undo step
/// ([E7 plan] §2.1). Each match is an [`EditText`] of the glyphs it covers, in the font they are
/// set in, so the rules of [`EditText`] hold for each: a character the font has no glyph for
/// fails with `missing-glyph` unless `fonts` names a font that draws it, and a run that can't be
/// edited fails with `content-not-editable`. The op is all or nothing: one match that can't be
/// replaced fails it and changes nothing. [`plan_replace_text`] says before committing which
/// matches can't be replaced, so a caller offers those as skipped and sends the rest.
///
/// Every match is named in the page as it is before the op, by the object's ordinal and hash;
/// matches in one object are applied from the last glyph to the first, so none disturbs the
/// numbers of the others. Two matches that share a glyph fail with `invalid-op`.
///
/// On the wire:
/// `{ "op": "replaceText", "args": { "edits": [{ "page": "p12.0", "run": { "object": { "ordinal": 3, "hash": "a3f1c2…" }, "start": 4, "end": 7 }, "text": "bar" }] } }`.
///
/// [E7 plan]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e7-editing-existing-content.md
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct ReplaceText {
    /// The matches and what replaces each.
    pub edits: Vec<TextReplacement>,
    /// The fonts that may draw a character a match's font has no glyph for, as for
    /// [`EditText::fonts`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string[]"))]
    pub fonts: Vec<AnnotFont>,
}

impl ReplaceText {
    /// An op that makes `edits`.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub const fn new(edits: Vec<TextReplacement>) -> Self {
        Self {
            edits,
            fonts: Vec::new(),
        }
    }

    /// The same op, allowed to draw characters a match's font lacks in `fonts`.
    ///
    /// Added in 0.8.0.
    #[must_use]
    pub fn with_fonts(mut self, fonts: Vec<AnnotFont>) -> Self {
        self.fonts = fonts;
        self
    }

    pub(crate) fn apply_to(&self, doc: &mut laminapdf_model::Document, blobs: &BlobStore) -> Result<Effect> {
        if self.edits.is_empty() {
            return Err(Error::InvalidOp("replaceText needs at least one edit"));
        }
        // Last first within each object, and the highest object of a page first, so neither the
        // glyph numbers nor the ordinals of the matches still to do move (a deleted object
        // renumbers only the ones after it).
        let mut order: Vec<&TextReplacement> = self.edits.iter().collect();
        order.sort_by_key(|e| std::cmp::Reverse((e.page.to_string(), e.run.object.ordinal, e.run.start, e.run.end)));
        for pair in order.windows(2) {
            if let [later, earlier] = pair
                && later.page == earlier.page
                && later.run.object.ordinal == earlier.run.object.ordinal
                && earlier.run.end > later.run.start
            {
                return Err(Error::InvalidOp("replaceText's matches overlap"));
            }
        }
        let mut effect = Effect::default();
        let mut pages: BTreeSet<PageId> = BTreeSet::new();
        let mut seen: BTreeSet<(String, u32)> = BTreeSet::new();
        for edit in order {
            // The first edit of an object finds it by its hash, as the op names it; the ones
            // after it, by the ordinal, since the first changed its bytes.
            let first = seen.insert((edit.page.to_string(), edit.run.object.ordinal));
            let done = edit.edit(&self.fonts).apply_naming(doc, blobs, first)?;
            pages.insert(edit.page.clone());
            effect.removed |= done.removed;
            effect.text_edits.extend(done.text_edits);
        }
        effect.pages = pages.into_iter().collect();
        Ok(effect)
    }
}

/// How a match fared when planned: what replacing it would do, or why it can't be replaced.
///
/// Added in 0.8.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ReplacementPlan {
    /// The match's place among the op's edits.
    pub index: usize,
    /// What replacing it would do, or the error that stops it (`content-not-editable`,
    /// `missing-glyph`, `content-object-stale`, …): the match to skip.
    pub outcome: std::result::Result<TextEditReport, Error>,
}

/// What each match of `op` would do, without doing anything: for every one, the edit's report or
/// the error that makes it a match to skip. The matches are judged one by one in the document as
/// it is, so two matches in one object are each fine when alone.
///
/// Added in 0.8.0.
#[must_use]
pub fn plan_replace_text(doc: &laminapdf_model::Document, op: &ReplaceText, blobs: &BlobStore) -> Vec<ReplacementPlan> {
    op.edits
        .iter()
        .enumerate()
        .map(|(index, edit)| ReplacementPlan {
            index,
            outcome: plan_edit_text(doc, &edit.edit(&op.fonts), blobs),
        })
        .collect()
}
