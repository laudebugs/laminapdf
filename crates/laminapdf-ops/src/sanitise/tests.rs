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
        &Budget::new(),
        0,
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
    let err = finish(
        &file,
        SanitiseReport::new(&categories),
        BTreeSet::new(),
        &Budget::new(),
        0,
    )
    .unwrap_err();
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

/// A page whose content draws `count` rectangles inside a layer that is off.
#[cfg(feature = "content-edit")]
fn layered(count: usize) -> laminapdf_model::Document {
    let content = format!("/OC /oc BDC {} EMC", "0 0 1 1 re f ".repeat(count));
    let stream = String::from_utf8(laminapdf_test_fixtures::stream_body("", content.as_bytes())).unwrap();
    doc(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R /Resources << /Properties << /oc 5 0 R >> >> >>",
        &stream,
        "<< /Type /OCG /Name (Off) >>",
    ])
}

/// The check over hidden content finds what a strip that did nothing left: the layer's content,
/// the group the page still names and the group still off.
#[cfg(feature = "content-edit")]
#[test]
fn the_check_finds_hidden_content_a_strip_left() {
    let file = layered(3);
    let check = super::hidden::unremoved(&file).unwrap();
    // Three rectangles, the group reached, the group off.
    assert_eq!(super::hidden::residue(&file, &check, &Budget::new()).unwrap(), 5);
}

/// The work a hidden-content strip does grows with the content, not faster: counted on the
/// shared budget, twice the objects cost about twice the steps.
#[cfg(feature = "content-edit")]
#[test]
fn the_hidden_content_strip_takes_work_in_step_with_the_content() {
    let used = |count: usize| {
        let mut file = layered(count);
        let budget = Budget::new();
        let before = budget.left();
        let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
        let check = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &budget).unwrap();
        assert_eq!(super::hidden::residue(&file, &check, &budget).unwrap(), 0);
        before - budget.left()
    };
    let (small, large) = (used(2_000), used(4_000));
    assert!(
        large <= small * 21 / 10,
        "{small} steps for 2,000 objects, {large} for 4,000"
    );
}

/// A strip that runs out of its budget fails as a limit, before it has written anything.
#[cfg(feature = "content-edit")]
#[test]
fn the_hidden_content_strip_stops_at_its_budget() {
    let mut file = layered(50);
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    let err = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &Budget::of(20)).unwrap_err();
    assert_eq!(err.code(), "sanitise-limit");
    assert!(file.cos().overlay().is_empty());
}

/// A page that draws a form `depth` levels deep, each level drawing the one below ten times; the
/// bottom one shows ten glyphs. And, beside it, `white` white glyphs in a text object that
/// keeps a black one, which the strip blanks.
#[cfg(feature = "content-edit")]
fn fanned(depth: usize, white: usize) -> laminapdf_model::Document {
    let font = "/Font << /F1 3 0 R >>";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
    ];
    let page_content = format!(
        "/F{depth} Do BT /F1 12 Tf 72 700 Td 0 g (A) Tj 1 1 1 rg ({}) Tj ET",
        "x".repeat(white)
    );
    let stream = |dict: &str, data: &str| {
        String::from_utf8(laminapdf_test_fixtures::stream_body(dict, data.as_bytes())).unwrap()
    };
    objects.push(format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources << {font} /XObject << /F{depth} {} 0 R >> >> >>",
        6 + depth
    ));
    objects.push(stream("", &page_content));
    for level in 0..=depth {
        let content = if level == 0 {
            "BT /F1 1 Tf 0 0 Td (0123456789) Tj ET".to_owned()
        } else {
            format!("/F{} Do ", level - 1).repeat(10)
        };
        let below = if level == 0 {
            String::new()
        } else {
            format!("/XObject << /F{} {} 0 R >>", level - 1, 5 + level)
        };
        objects.push(stream(
            &format!("/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << {font} {below} >>"),
            &content,
        ));
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    doc(&refs)
}

/// The steps a hidden-content strip and its check take on `file`.
#[cfg(feature = "content-edit")]
fn steps(mut file: laminapdf_model::Document) -> u64 {
    let budget = Budget::new();
    let before = budget.left();
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    let check = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &budget).unwrap();
    assert_eq!(super::hidden::residue(&file, &check, &budget).unwrap(), 0);
    before - budget.left()
}

/// The interpreter's work is charged to the budget: a form drawn ten times more costs about ten
/// times the steps, and the glyphs a strip blanks are counted too.
#[cfg(feature = "content-edit")]
#[test]
fn the_interpreted_work_is_charged_to_the_budget() {
    let (two, three) = (steps(fanned(2, 1)), steps(fanned(3, 1)));
    assert!(three >= two * 5, "{two} steps for 10^2 forms drawn, {three} for 10^3");
    let (some, more) = (steps(fanned(0, 2_000)), steps(fanned(0, 4_000)));
    assert!(
        more >= some * 3 / 2,
        "{some} steps for 2,000 blanked glyphs, {more} for 4,000"
    );
    let mut deep = fanned(4, 1);
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    let err = super::hidden::strip(&mut deep, &mut report, &mut BTreeSet::new(), &Budget::of(50_000)).unwrap_err();
    assert_eq!(err.code(), "sanitise-limit");
}

/// Pages whose content runs past the reader's operator limit can't be read, but the work spent
/// finding that out is charged all the same: enough of them exhaust the budget.
#[cfg(feature = "content-edit")]
#[test]
fn pages_over_the_operator_limit_still_cost_the_budget() {
    let pages = 30;
    let font = "/Font << /F1 3 0 R >>";
    let stream = |dict: &str, data: &str| {
        String::from_utf8(laminapdf_test_fixtures::stream_body(dict, data.as_bytes())).unwrap()
    };
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 10 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream("", "/F3 Do"),
    ];
    // Forms 5 to 8: each draws the one below ten times.
    for level in 0..=3 {
        let content = if level == 0 {
            "BT /F1 1 Tf (x) Tj ET".to_owned()
        } else {
            format!("/F{} Do ", level - 1).repeat(10)
        };
        let below = if level == 0 {
            String::new()
        } else {
            format!("/XObject << /F{} {} 0 R >>", level - 1, 4 + level)
        };
        objects.push(stream(
            &format!("/Type /XObject /Subtype /Form /BBox [0 0 9 9] /Resources << {font} {below} >>"),
            &content,
        ));
    }
    objects.push("<< /Padding true >>".to_owned());
    for _ in 0..pages {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << {font} /XObject << /F3 8 0 R >> >> >>"
        ));
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let options = laminapdf_cos::OpenOptions::default()
        .with_limits(laminapdf_cos::Limits::default().with_max_content_operators(500));
    let mut file = laminapdf_model::Document::open(classic_with_root(&refs, ""), options).unwrap();
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    let err = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &Budget::of(5_000)).unwrap_err();
    assert_eq!(err.code(), "sanitise-limit");
}

/// Pages whose content can't even be parsed (past the operator limit) cost the budget too, and a
/// stream they share is parsed once.
#[cfg(feature = "content-edit")]
#[test]
fn unparsable_pages_cost_the_budget() {
    let pages = 30;
    let stream = String::from_utf8(laminapdf_test_fixtures::stream_body("", "n\n".repeat(1_001).as_bytes())).unwrap();
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 6 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" ")),
        "<< /Padding true >>".to_owned(),
        stream,
        "<< /Padding true >>".to_owned(),
    ];
    for _ in 0..pages {
        objects.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_owned());
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let options = laminapdf_cos::OpenOptions::default()
        .with_limits(laminapdf_cos::Limits::default().with_max_content_operators(1_000));
    let mut file = laminapdf_model::Document::open(classic_with_root(&refs, ""), options).unwrap();
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    let err = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &Budget::of(5_000)).unwrap_err();
    assert_eq!(err.code(), "sanitise-limit");
}

/// Forms whose content is past the operator limit cost the budget the limit's work each.
#[cfg(feature = "content-edit")]
#[test]
fn unparsable_forms_cost_the_budget() {
    let forms = 30;
    let stream = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "/Type /XObject /Subtype /Form /BBox [0 0 1 1]",
        "n\n".repeat(1_001).as_bytes(),
    ))
    .unwrap();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
    ];
    objects.extend((0..forms).map(|_| stream.clone()));
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let options = laminapdf_cos::OpenOptions::default()
        .with_limits(laminapdf_cos::Limits::default().with_max_content_operators(1_000));
    let mut file = laminapdf_model::Document::open(classic_with_root(&refs, ""), options).unwrap();
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    let err = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &Budget::of(5_000)).unwrap_err();
    assert_eq!(err.code(), "sanitise-limit");
}

/// The page list is read a bounded number of times, not once a page: a strip and its check
/// read it a few times however many pages the file has.
#[cfg(feature = "content-edit")]
#[test]
fn the_page_list_is_read_a_bounded_number_of_times() {
    let pages = 300;
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 4 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" ")),
        String::from_utf8(laminapdf_test_fixtures::stream_body("", b"0 0 1 1 re f")).unwrap(),
    ];
    objects.extend(
        (0..pages).map(|_| "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 3 0 R >>".to_owned()),
    );
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let mut file = doc(&refs);
    let budget = Budget::new();
    let mut report = SanitiseReport::new(&[SanitiseCategory::HiddenContent]);
    super::hidden::PAGE_LISTS.with(|n| n.set(0));
    let check = super::hidden::strip(&mut file, &mut report, &mut BTreeSet::new(), &budget).unwrap();
    super::hidden::residue(&file, &check, &budget).unwrap();
    let reads = super::hidden::PAGE_LISTS.with(std::cell::Cell::get);
    assert!(reads <= 10, "{reads} reads of the page list for {pages} pages");
}
