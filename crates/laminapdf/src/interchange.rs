//! Comments to and from other apps: XFDF and FDF both ways, Markdown out. An export
//! changes nothing; an import is one transaction of ordinary annotation ops, so one undo step.

use std::collections::BTreeSet;

use laminapdf_interchange as ix;
pub use laminapdf_interchange::{
    CommentFormat, CommentMarkdownOptions, ImportCommentsOptions, ImportMode, ImportSummary, ImportWarning, SkipCause,
    SkippedComment,
};

use crate::{AnnotId, Document, Edited, Error, OutlineNode, PageTargetView, Result};

/// Which comments an export writes.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExportComments {
    /// Every comment, with its replies and statuses.
    #[default]
    All,
    /// Highlights and the other text markup, and notes, with their replies: what a notes app
    /// wants.
    HighlightsAndNotes,
}

/// How to export comments.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExportCommentsOptions {
    /// The format.
    pub format: CommentFormat,
    /// The pages, counted from 0; every page when `None`.
    pub pages: Option<Vec<u32>>,
    /// Which comments.
    pub comments: ExportComments,
    /// Only these comments, by the IDs [`Document::comment_threads`] gives them, such as those a
    /// comments panel shows; every comment when `None`. Each comes with its replies, review
    /// states and grouped annotations. A reply's own ID, or one that names nothing, adds nothing.
    /// A reply that answers a comment's Popup, which the threads list on its own, comes with that
    /// comment, and chosen alone is written as a comment.
    /// With [`pages`](ExportCommentsOptions::pages) or [`comments`](ExportCommentsOptions::comments)
    /// set too, a comment must pass each.
    ///
    /// Added in 0.9.0.
    pub ids: Option<Vec<AnnotId>>,
    /// The document's file name, which XFDF (`<f href>`) and FDF (`/F`) record so an import can
    /// tell when it is given to another PDF.
    pub file: Option<String>,
    /// What Markdown includes.
    pub markdown: CommentMarkdownOptions,
}

impl ExportCommentsOptions {
    /// Every comment on every page, in `format`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(format: CommentFormat) -> Self {
        Self {
            format,
            pages: None,
            comments: ExportComments::All,
            ids: None,
            file: None,
            markdown: CommentMarkdownOptions::default(),
        }
    }
}

/// The subtypes of [`ExportComments::HighlightsAndNotes`].
const HIGHLIGHTS_AND_NOTES: [&str; 5] = ["Highlight", "Underline", "StrikeOut", "Squiggly", "Text"];

impl Document {
    /// The document's comments as an XFDF (ISO 19444-1), FDF (ISO 32000-2 §12.7.8) or Markdown
    /// file. Nothing in the document changes. XFDF and FDF carry the file's `/ID` and the
    /// [`file`](ExportCommentsOptions::file) name, keep each reply with its comment by `/NM`, and carry
    /// attached files; Markdown lists each page's comments with the text they mark, as an export dialog's
    /// Copy and preview show. Its page headings carry the title of the outline's section the page is
    /// in: of the first bookmark down the page, else of the section running on from an earlier page.
    ///
    /// ```
    /// # #[cfg(feature = "text")] {
    /// use laminapdf::{BuildOptions, Builder, CommentFormat, ExportCommentsOptions, NoteIcon, PageSize, PointPt, Pt};
    ///
    /// let mut b = Builder::new(BuildOptions::new().with_id(*b"export-comments1"));
    /// b.page(PageSize::A4).finish()?;
    /// let mut doc = b.finish()?;
    /// let note = doc.note_at(0, PointPt::new(Pt::new(56.0), Pt::new(56.0)), "Check the total", NoteIcon::Comment)?;
    /// doc.apply(vec![note.into()])?;
    /// let xfdf = doc.export_annotations(&ExportCommentsOptions::new(CommentFormat::Xfdf))?;
    /// assert!(String::from_utf8_lossy(&xfdf).contains("<contents>Check the total</contents>"));
    /// # }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// `page-index-out-of-range` for a page past the end; reading errors.
    ///
    /// Added in 0.7.0.
    pub fn export_annotations(&self, options: &ExportCommentsOptions) -> Result<Vec<u8>> {
        let count = u32::try_from(self.ops().pages()?.len()).unwrap_or(u32::MAX);
        if let Some(&index) = options.pages.iter().flatten().find(|&&p| p >= count) {
            return Err(Error::PageIndexOutOfRange { index, count });
        }
        let pages = options.pages.as_deref();
        match options.format {
            CommentFormat::Markdown => Ok(self.markdown(pages, options)?.into_bytes()),
            CommentFormat::Xfdf => Ok(ix::write_xfdf(&self.exchange(pages, options)?)),
            CommentFormat::Fdf => Ok(ix::write_fdf(&self.exchange(pages, options)?)),
        }
    }

    /// What importing an XFDF or FDF file would do, without changing the document: how many
    /// comments it adds and on which pages, how many it finds already here, and what it skips or
    /// warns about, for an import dialog's summary.
    ///
    /// # Errors
    /// As [`Document::import_annotations`], except that nothing is applied.
    ///
    /// Added in 0.7.0.
    pub fn preview_import(&self, bytes: &[u8], options: &ImportCommentsOptions) -> Result<ImportSummary> {
        let exchange = ix::read(bytes, self.ops().cos().limits())?;
        Ok(ix::preview(self.ops(), &exchange, options)?)
    }

    /// Imports an XFDF or FDF file's comments as one transaction, so one undo step takes them all
    /// back. [`ImportMode::Merge`] keeps the comments already here (matched by `/NM` on the same
    /// page) and adds the rest, [`ImportMode::Replace`] deletes the comments on the pages the
    /// file names first, and [`ImportMode::Add`] adds everything as copies. Each comment gets an
    /// appearance drawn by Lamina PDF, and keeps the Popup the file places.
    ///
    /// ```
    /// # #[cfg(feature = "text")] {
    /// use laminapdf::{
    ///     BuildOptions, Builder, CommentFormat, ExportCommentsOptions, ImportMode, ImportCommentsOptions, NoteIcon, PageSize, PointPt, Pt,
    /// };
    ///
    /// let blank = || -> Result<laminapdf::Document, laminapdf::Error> {
    ///     let mut b = Builder::new(BuildOptions::new().with_id(*b"import-comments1"));
    ///     b.page(PageSize::A4).finish()?;
    ///     b.finish()
    /// };
    /// let mut reviewed = blank()?;
    /// let note = reviewed.note_at(0, PointPt::new(Pt::new(56.0), Pt::new(56.0)), "Check the total", NoteIcon::Comment)?;
    /// reviewed.apply(vec![note.into()])?;
    /// let xfdf = reviewed.export_annotations(&ExportCommentsOptions::new(CommentFormat::Xfdf))?;
    ///
    /// let mut clean = blank()?;
    /// let (summary, _) = clean.import_annotations(&xfdf, &ImportCommentsOptions::new(ImportMode::Merge))?;
    /// assert_eq!(summary.added, 1);
    /// clean.undo()?; // the whole import, in one step
    /// # }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// `interchange-unknown-format`, `interchange-malformed` (naming the line), `interchange-dtd`
    /// and `interchange-too-large` for a file that can't be read; the ops' errors, such as
    /// `appearance-unavailable` without the `build` feature, after which nothing has changed.
    ///
    /// Added in 0.7.0.
    pub fn import_annotations(
        &mut self,
        bytes: &[u8],
        options: &ImportCommentsOptions,
    ) -> Result<(ImportSummary, Edited)> {
        let exchange = ix::read(bytes, self.ops().cos().limits())?;
        let (summary, applied) = ix::import(&mut self.inner, &exchange, options)?;
        Ok((summary, self.edited(applied)))
    }

    /// The comments on `pages` as an exchange, those the options leave out removed.
    fn exchange(&self, pages: Option<&[u32]>, options: &ExportCommentsOptions) -> Result<ix::Exchange> {
        let file = options.file.as_deref();
        let mut exchange = match &options.ids {
            Some(ids) => ix::exchange_of_annotations(self.ops(), pages, &self.thread_members(ids)?, file)?,
            None => ix::exchange_of(self.ops(), pages, file)?,
        };
        if options.ids.is_some() {
            unanswer_the_absent(&mut exchange);
        }
        if options.comments == ExportComments::HighlightsAndNotes {
            keep_highlights_and_notes(&mut exchange);
        }
        Ok(exchange)
    }

    /// Every annotation of the threads whose comment is in `ids`: the comment, its replies, its
    /// group and its review states. A reply that answers one of their Popups, which
    /// [`Document::comment_threads`] lists as a thread of its own, comes with them.
    fn thread_members(&self, ids: &[AnnotId]) -> Result<BTreeSet<AnnotId>> {
        let wanted: BTreeSet<&AnnotId> = ids.iter().collect();
        let mut left = self.ops().comment_threads()?;
        let mut members = BTreeSet::new();
        let mut popups = BTreeSet::new();
        loop {
            let (taken, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|t| {
                wanted.contains(&t.comment.id) || t.comment.in_reply_to.as_ref().is_some_and(|p| popups.contains(p))
            });
            if taken.is_empty() {
                return Ok(members);
            }
            for thread in taken {
                let parts = thread.replies.into_iter().chain(thread.group).chain(thread.states);
                for annot in parts.map(|m| m.annot).chain([thread.comment]) {
                    popups.extend(annot.popup);
                    members.insert(annot.id);
                }
            }
            left = rest;
        }
    }

    /// The comments on `pages` as Markdown.
    fn markdown(&self, pages: Option<&[u32]>, options: &ExportCommentsOptions) -> Result<String> {
        let wanted = |subtype: &str| options.comments == ExportComments::All || HIGHLIGHTS_AND_NOTES.contains(&subtype);
        let chosen: Option<BTreeSet<String>> = options
            .ids
            .as_ref()
            .map(|ids| ids.iter().map(ToString::to_string).collect());
        let outline = if options.markdown.headings {
            self.outline()?
        } else {
            Vec::new()
        };
        let sections = Sections::of(&outline);
        let comments: Vec<ix::MarkdownComment> = self
            .comment_threads(pages)?
            .into_iter()
            .filter(|t| wanted(&t.comment.subtype) && chosen.as_ref().is_none_or(|ids| ids.contains(&t.comment.id)))
            .map(|t| {
                let mut c = ix::MarkdownComment::new(t.page);
                c.section = sections.on(t.page).map(str::to_owned);
                c.quote = t.quoted;
                c.note = t.comment.contents.filter(|n| Some(n) != c.quote.as_ref());
                c.author = t.comment.author;
                c.date = t.comment.created.or(t.comment.modified);
                c.status = t.review.filter(|s| s != "None");
                c.replies = t
                    .replies
                    .into_iter()
                    .filter_map(|r| {
                        let text = r.annotation.contents?;
                        Some(ix::MarkdownReply::new(r.annotation.author, text))
                    })
                    .collect();
                c
            })
            .collect();
        Ok(ix::write_markdown(&comments, &options.markdown))
    }
}

/// Where one of the outline's sections starts.
struct SectionStart<'a> {
    page: u32,
    /// How far down the page, in page space.
    top: f64,
    title: &'a str,
}

/// Where the outline's sections start, in the order of their places down the document, items at
/// one place in outline order.
struct Sections<'a>(Vec<SectionStart<'a>>);

impl<'a> Sections<'a> {
    /// The sections of `outline`: its items that go to a page of the document under a title with
    /// something to show, not only white space and controls.
    fn of(outline: &'a [OutlineNode]) -> Self {
        let mut starts = Vec::new();
        let mut left: Vec<&OutlineNode> = outline.iter().rev().collect();
        while let Some(node) = left.pop() {
            left.extend(node.children.iter().rev());
            let shows = node.title.chars().any(|c| !c.is_whitespace() && !c.is_control());
            if let Some(target) = node.target.filter(|_| shows) {
                starts.push(SectionStart {
                    page: target.page,
                    top: top_of(target.view),
                    title: &node.title,
                });
            }
        }
        starts.sort_by(|a, b| a.page.cmp(&b.page).then(a.top.total_cmp(&b.top)));
        Self(starts)
    }

    /// The title for page `page`: of the section that starts highest on it, the outermost of those
    /// at that place; else of the one running on from an earlier page, the innermost of those at
    /// its place; none before the first section.
    fn on(&self, page: u32) -> Option<&'a str> {
        let before = self.0.partition_point(|s| s.page < page);
        match self.0.get(before) {
            Some(first) if first.page == page => Some(first.title),
            _ => before.checked_sub(1).and_then(|i| self.0.get(i)).map(|s| s.title),
        }
    }
}

/// How far down its page, in page space, a destination's view starts: the page's top when the
/// view names no height.
fn top_of(view: PageTargetView) -> f64 {
    match view {
        PageTargetView::At { y, .. } | PageTargetView::FitWidth { y } => y.unwrap_or(0.0),
        PageTargetView::FitRect { y0, .. } => y0,
        _ => 0.0,
    }
}

/// Makes a comment of each reply whose parent the exchange lacks, as when the ID chosen is that
/// of a reply to a Popup: an import would skip a reply to a comment that isn't there.
fn unanswer_the_absent(exchange: &mut ix::Exchange) {
    let names: BTreeSet<String> = exchange.comments.iter().filter_map(ix::Comment::name).collect();
    for comment in &mut exchange.comments {
        if comment.in_reply_to.as_ref().is_some_and(|p| !names.contains(p)) {
            comment.in_reply_to = None;
        }
    }
}

/// Leaves out every comment but text markup and notes, and the replies to what is left out,
/// replies to replies included.
fn keep_highlights_and_notes(exchange: &mut ix::Exchange) {
    let mut kept: BTreeSet<String> = BTreeSet::new();
    let mut keep = vec![false; exchange.comments.len()];
    loop {
        let before = kept.len();
        for (c, keep) in exchange.comments.iter().zip(keep.iter_mut()) {
            let wanted = match &c.in_reply_to {
                Some(parent) => kept.contains(parent),
                None => HIGHLIGHTS_AND_NOTES.contains(&c.subtype()),
            };
            if wanted && !*keep {
                *keep = true;
                kept.extend(c.name());
            }
        }
        if kept.len() == before {
            break;
        }
    }
    let mut flags = keep.into_iter();
    exchange.comments.retain(|_| flags.next().unwrap_or(false));
}
