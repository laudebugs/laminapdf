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
    let err = finish(
        &file,
        SanitiseReport::new(&categories),
        BTreeSet::new(),
        &mut Budget::new(),
    )
    .unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete");
}

/// The scan over what the save writes is charged to the budget, and running out fails it.
#[test]
fn the_scan_stops_at_its_budget() {
    let file = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
    ]);
    let err = scan::residue(&file, &[SanitiseCategory::Metadata], &mut Budget::of(2)).unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete");
    assert_eq!(
        scan::residue(&file, &[SanitiseCategory::Metadata], &mut Budget::new()).unwrap(),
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
    let err = finish(
        &file,
        SanitiseReport::new(&categories),
        BTreeSet::new(),
        &mut Budget::new(),
    )
    .unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete");
}
