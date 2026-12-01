//! The sanitiser's limits and its check, with a budget small enough to reach.

use std::collections::BTreeSet;

use laminapdf_test_fixtures::classic_with_root;

use super::walk::Budget;
use super::{SanitiseCategory, SanitiseReport, finish, scan};

fn doc(objects: &[&str]) -> laminapdf_model::Document {
    laminapdf_model::Document::open(classic_with_root(objects, ""), laminapdf_cos::OpenOptions::default()).unwrap()
}

/// A strip that removed nothing: the check finds what it left and fails the op.
#[test]
fn the_check_fails_a_strip_that_missed_something() {
    let file = doc(&[
        "<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (x) >> >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
    ]);
    let categories = [SanitiseCategory::History, SanitiseCategory::ActiveContent];
    let err = finish(&file, SanitiseReport::new(&categories), BTreeSet::new(), &Budget::new()).unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete");
}

/// The scan over what the save writes is charged to the budget, and running out fails it.
#[test]
fn the_scan_stops_at_its_budget() {
    let file = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
    ]);
    let err = scan::residue(&file, &[SanitiseCategory::Metadata], &Budget::of(2)).unwrap_err();
    // A size limit, not a missed removal.
    assert_eq!(err.code(), "sanitise-limit");
    assert_eq!(
        scan::residue(&file, &[SanitiseCategory::Metadata], &Budget::new()).unwrap(),
        0
    );
}

/// What only the scan over what the save writes finds (a catalog's `/LastModified`, which the
/// disclosure scan doesn't list) fails the op too.
#[test]
fn the_scan_over_what_is_written_fails_a_strip_that_missed_something() {
    let file = doc(&[
        "<< /Type /Catalog /Pages 2 0 R /LastModified (D:2026) >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
    ]);
    let categories = [SanitiseCategory::History, SanitiseCategory::Metadata];
    let err = finish(&file, SanitiseReport::new(&categories), BTreeSet::new(), &Budget::new()).unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete");
}

/// An object nested deeper than the walk reads fails closed, as a limit.
#[test]
fn an_object_nested_too_deep_fails_as_a_limit() {
    let mut object = laminapdf_cos::Object::Null;
    for _ in 0..300 {
        object = laminapdf_cos::Object::Array(vec![object]);
    }
    let err = super::walk::each_dict(&mut object, &Budget::new(), &mut |_| Ok(false)).unwrap_err();
    assert_eq!((err.code(), err.kind().as_str()), ("sanitise-limit", "limit"));
}

/// The check reads what the strip left on its own: a stream whose data is read from the web and
/// a movie annotation whose movie is, each found without the strip having run.
#[test]
fn the_check_finds_external_stream_data_and_outward_movies() {
    let file = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1 1] /Annots [4 0 R] /Resources << /XObject << /I 5 0 R >> >> >>",
        "<< /Type /Annot /Subtype /Movie /Rect [0 0 1 1] /Movie << /F (m.mov) >> >>",
        "<< /Type /XObject /Subtype /Image /F << /FS /URL /F (http://x/i) >> /Length 0 >> stream\n\nendstream",
    ]);
    assert_eq!(
        scan::residue(&file, &[SanitiseCategory::ActiveContent], &Budget::new()).unwrap(),
        2
    );
}
