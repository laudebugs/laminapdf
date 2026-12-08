//! A page read once for an editor's reads: [`PageReading`] keeps what interpreting the page found,
//! so the objects, the runs of text and the plans of text edits of one page share it until an edit
//! changes the page.

use std::fmt;

use laminapdf_content::ContentOps;
use laminapdf_model::PageId;

use super::text::{ContentTextRun, EditText, Reading, plan_in, runs_in};
use crate::blob::BlobStore;
use crate::error::{Error, Result};
use crate::text_edit::TextEditReport;

/// A page's content interpreted once: the objects it draws, each with its state and box, and the
/// glyphs its text shows. Each read of the page made through it, and each plan of an
/// [`EditText`] on it, reuses that interpretation, and the fonts it loads stay loaded.
///
/// It holds the page as it was read: once an op touches the page (an [`Applied`]'s or a
/// [`Reverted`]'s `touched_pages` holds it), read the page again.
///
/// [`Applied`]: crate::Applied
/// [`Reverted`]: crate::Reverted
///
/// Added in 0.10.0.
pub struct PageReading {
    page: PageId,
    reading: Reading,
}

impl PageReading {
    /// Interprets page `page` of `doc`.
    ///
    /// # Errors
    /// `unknown-page`; errors reading the page's content or its fonts, and limits it exceeds.
    ///
    /// Added in 0.10.0.
    pub fn read(doc: &laminapdf_model::Document, page: &PageId) -> Result<Self> {
        Ok(Self {
            page: page.clone(),
            reading: Reading::of(doc, page)?,
        })
    }

    /// The page read.
    ///
    /// Added in 0.10.0.
    #[must_use]
    pub const fn page(&self) -> &PageId {
        &self.page
    }

    /// The page's content IR, with each object's state and box recorded.
    ///
    /// Added in 0.10.0.
    #[must_use]
    pub const fn content(&self) -> &ContentOps {
        &self.reading.ir
    }

    /// The page's runs of text, as [`text_runs`](crate::text_runs) lists them. `doc` is the
    /// document the page was read from, unchanged since.
    ///
    /// # Errors
    /// As [`text_runs`](crate::text_runs).
    ///
    /// Added in 0.10.0.
    pub fn text_runs(&mut self, doc: &laminapdf_model::Document) -> Result<Vec<ContentTextRun>> {
        runs_in(doc, &mut self.reading)
    }

    /// What `op` would do, as [`plan_edit_text`](crate::plan_edit_text) says. `doc` is the
    /// document the page was read from, unchanged since.
    ///
    /// # Errors
    /// `unknown-page` when `op` names another page; otherwise as
    /// [`plan_edit_text`](crate::plan_edit_text).
    ///
    /// Added in 0.10.0.
    pub fn plan_edit_text(
        &mut self,
        doc: &laminapdf_model::Document,
        op: &EditText,
        blobs: &BlobStore,
    ) -> Result<TextEditReport> {
        if op.page != self.page {
            return Err(Error::UnknownPage(op.page.clone()));
        }
        plan_in(doc, &mut self.reading, op, blobs)
    }
}

impl fmt::Debug for PageReading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageReading")
            .field("page", &self.page)
            .field("objects", &self.reading.ir.objects().len())
            .finish_non_exhaustive()
    }
}
