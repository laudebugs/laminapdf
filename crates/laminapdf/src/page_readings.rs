//! The pages an editor read lately, each kept as it was read until an edit touches it, so the
//! reads of one page between edits interpret it once.

use laminapdf_model::PageId;

use crate::Result;

/// How many pages stay read: the pages in view and their neighbours, as an editor reads them.
const KEPT_PAGES: usize = 8;

/// Each page's reading, the one read last at the end. `R` is [`laminapdf_ops::PageReading`]
/// in the document; a test counts its reads with another.
#[derive(Debug)]
pub(crate) struct PageReadings<R> {
    kept: Vec<(PageId, R)>,
}

impl<R> Default for PageReadings<R> {
    fn default() -> Self {
        Self { kept: Vec::new() }
    }
}

impl<R> PageReadings<R> {
    /// Runs `use_reading` over `page`'s reading, loaded with `load` unless it is kept, and keeps it
    /// as the newest. A failed load keeps nothing; a reading `use_reading` failed on is kept, since
    /// a failed read or plan leaves it as the page is.
    pub(crate) fn kept_or_read<T>(
        &mut self,
        page: &PageId,
        load: impl FnOnce() -> Result<R>,
        use_reading: impl FnOnce(&mut R) -> Result<T>,
    ) -> Result<T> {
        let mut reading = match self.kept.iter().position(|(kept, _)| kept == page) {
            Some(at) => self.kept.remove(at).1,
            None => load()?,
        };
        let used = use_reading(&mut reading);
        if self.kept.len() == KEPT_PAGES {
            self.kept.remove(0);
        }
        self.kept.push((page.clone(), reading));
        used
    }

    /// Forgets the readings of `pages`, which an edit, an undo or a redo touched.
    pub(crate) fn forget<'a>(&mut self, pages: impl IntoIterator<Item = &'a PageId>) {
        for page in pages {
            self.kept.retain(|(kept, _)| kept != page);
        }
    }

    /// Forgets every reading: the document changed in a way that names no pages (a save, a rebase).
    pub(crate) fn clear(&mut self) {
        self.kept.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::{Document, EditText, OpenOptions};

    fn page(number: u32) -> PageId {
        format!("p{number}.0").parse().unwrap()
    }

    /// A two-page document whose pages show text.
    fn two_pages() -> Document {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/golden/examples/duplicate_pages.pdf"
        );
        let doc = Document::open_bytes(std::fs::read(path).unwrap(), OpenOptions::default()).unwrap();
        assert!(doc.page_count().unwrap() >= 2);
        doc
    }

    fn kept(doc: &Document) -> Vec<PageId> {
        doc.readings
            .borrow()
            .kept
            .iter()
            .map(|(page, _)| page.clone())
            .collect()
    }

    /// Rewrites the first run of text on page 0 that can change.
    fn edit_first_run(doc: &mut Document, text: &str) {
        let run = doc
            .text_runs(0)
            .unwrap()
            .into_iter()
            .find(|r| r.read_only.is_none())
            .unwrap();
        let page = doc.page_info(0).unwrap().id;
        doc.apply(vec![EditText::new(page, run.run, text.to_owned()).into()])
            .unwrap();
    }

    #[test]
    fn a_kept_page_is_read_once() {
        let reads = Cell::new(0);
        let mut readings = PageReadings::default();
        for _ in 0..2 {
            readings
                .kept_or_read(
                    &page(1),
                    || {
                        reads.set(reads.get() + 1);
                        Ok(())
                    },
                    |()| Ok(()),
                )
                .unwrap();
        }
        assert_eq!(reads.get(), 1);
    }

    #[test]
    fn only_the_pages_read_last_are_kept() {
        let mut readings = PageReadings::default();
        for number in 0..=u32::try_from(KEPT_PAGES).unwrap() {
            readings.kept_or_read(&page(number), || Ok(()), |()| Ok(())).unwrap();
        }
        assert_eq!(readings.kept.len(), KEPT_PAGES);
        assert!(readings.kept.iter().all(|(kept, ())| *kept != page(0)));
    }

    #[test]
    fn the_objects_runs_and_hits_of_a_page_share_one_reading() {
        let doc = two_pages();
        doc.content_objects(0).unwrap();
        doc.text_runs(0).unwrap();
        doc.hit_test(
            0,
            laminapdf_model::PointPt::new(laminapdf_model::Pt::new(10.0), laminapdf_model::Pt::new(10.0)),
        )
        .unwrap();
        assert_eq!(kept(&doc), vec![doc.page_info(0).unwrap().id]);
    }

    #[test]
    fn an_edit_forgets_the_page_it_touched_and_keeps_the_others() {
        let mut doc = two_pages();
        let (first, second) = (doc.page_info(0).unwrap().id, doc.page_info(1).unwrap().id);
        doc.content_objects(1).unwrap();
        edit_first_run(&mut doc, "Edited");
        assert_eq!(kept(&doc), vec![second.clone()]);
        assert!(doc.text_runs(0).unwrap().iter().any(|r| r.text == "Edited"));
        assert_eq!(kept(&doc), vec![second, first]);
    }

    #[test]
    fn a_kept_page_reads_as_a_fresh_read_of_it_does_after_an_edit_elsewhere() {
        let mut doc = two_pages();
        let second = doc.page_info(1).unwrap().id;
        doc.text_runs(1).unwrap();
        edit_first_run(&mut doc, "Edited");
        let fresh = laminapdf_ops::text_runs(doc.ops(), &second).unwrap();
        assert_eq!(doc.text_runs(1).unwrap(), fresh);
    }

    #[test]
    fn undo_and_redo_forget_the_page_they_touched() {
        let mut doc = two_pages();
        let second = doc.page_info(1).unwrap().id;
        edit_first_run(&mut doc, "Edited");
        doc.content_objects(1).unwrap();

        doc.text_runs(0).unwrap();
        doc.undo().unwrap().unwrap();
        assert_eq!(kept(&doc), vec![second.clone()]);
        assert!(!doc.text_runs(0).unwrap().iter().any(|r| r.text == "Edited"));

        doc.redo().unwrap().unwrap();
        assert_eq!(kept(&doc), vec![second]);
        assert!(doc.text_runs(0).unwrap().iter().any(|r| r.text == "Edited"));
    }

    #[test]
    fn a_save_forgets_every_page() {
        let mut doc = two_pages();
        doc.content_objects(0).unwrap();
        doc.content_objects(1).unwrap();
        doc.save(&crate::SaveOptions::new()).unwrap();
        assert_eq!(kept(&doc), Vec::<PageId>::new());
    }
}
