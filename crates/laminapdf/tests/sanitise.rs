//! Sanitising and saving (E11d): after `Sanitise(all)` and a save, `laminapdf reveal` finds
//! nothing in the removed categories on every sanitiser fixture, and no removed byte survives
//! anywhere in the output: no earlier revision, no orphaned object, no packet or script, in the
//! raw bytes or in any decoded stream.
#![cfg(feature = "extract")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

use laminapdf::extract::TextOptions;
use laminapdf::reveal::{Category, Reveal};
use laminapdf::{CancelToken, Document, Op, OpenOptions, Sanitise, SaveMode, SaveOptions};
use laminapdf_test_fixtures::{disclosing, fixture};

/// Every sanitiser fixture.
const FILES: [&str; 8] = [
    "hidden-everything.pdf",
    "only-metadata.pdf",
    "only-annotations.pdf",
    "only-attachments.pdf",
    "only-scripts.pdf",
    "xfa-static.pdf",
    "xfa-dynamic.pdf",
    "sanitise-clean.pdf",
];

/// What `--fail-on metadata,annotations,attachments,active-content,hidden-content,history`
/// checks.
const REMOVED: [Category; 6] = [
    Category::History,
    Category::Metadata,
    Category::Attachments,
    Category::ActiveContent,
    Category::Annotations,
    Category::HiddenContent,
];

/// The markers of what the sanitiser removes (`tools/fixtures/sanitise.py`).
const GONE: [&[u8]; 8] = [
    b"SENTINEL-META-7f3a",
    b"SENTINEL-NOTE-7f3a",
    b"SENTINEL-FILE-7f3a",
    b"SENTINEL-SCRIPT-7f3a",
    b"SENTINEL-LINK-7f3a",
    b"SENTINEL-XFA-7f3a",
    b"SENTINEL-OLD-7f3a",
    b"SENTINEL-ORPHAN-7f3a",
];

fn sanitised(bytes: Vec<u8>) -> Vec<u8> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::default()).unwrap();
    doc.apply(vec![Op::from(Sanitise::all())]).unwrap();
    let saved = doc.save(&SaveOptions::new()).unwrap();
    assert_eq!(saved.report.mode(), SaveMode::FullRewrite);
    saved.bytes
}

fn reveal(bytes: Vec<u8>) -> Reveal {
    let doc = Document::open_bytes(bytes, OpenOptions::default()).unwrap();
    doc.reveal(&OpenOptions::default(), &CancelToken::new()).unwrap()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// The raw file, then every object as written and every stream decoded.
fn every_byte(bytes: &[u8]) -> Vec<Vec<u8>> {
    let doc = laminapdf_cos::Document::open(bytes.to_vec(), OpenOptions::default()).unwrap();
    let mut out = vec![bytes.to_vec()];
    let numbers: Vec<u32> = doc.object_numbers().collect();
    for num in numbers {
        let object = doc.object(num).unwrap();
        out.push(object.to_bytes());
        if let laminapdf_syntax::Object::Stream(s) = &*object {
            out.push(doc.decode_stream(s).unwrap());
        }
    }
    out
}

/// capability: G.08 pdf round-trip
/// capability: G.09 pdf round-trip
/// capability: G.10 pdf round-trip
#[test]
fn reveal_finds_nothing_it_was_asked_to_remove_on_every_fixture() {
    for name in FILES {
        let out = sanitised(fixture(&format!("sanitise/{name}")));
        let found = reveal(out).found();
        // Hidden content is E11h's: `hidden-everything.pdf`'s off layer stays, and the report
        // says so (`hidden-content-kept`); no other fixture has any.
        let kept = name == "hidden-everything.pdf";
        assert!(
            REMOVED
                .iter()
                .all(|c| !found.contains(c) || (kept && *c == Category::HiddenContent)),
            "{name}: {found:?}"
        );
        assert_eq!(found.contains(&Category::HiddenContent), kept, "{name}");
    }
}

/// What every page draws reads the same before and after: the sanitiser never touches content.
#[test]
fn the_page_text_reads_the_same_before_and_after() {
    for name in FILES {
        let bytes = fixture(&format!("sanitise/{name}"));
        let before = text(&Document::open_bytes(bytes.clone(), OpenOptions::default()).unwrap());
        let after = text(&Document::open_bytes(sanitised(bytes), OpenOptions::default()).unwrap());
        assert_eq!(after, before, "{name}");
    }
}

fn text(doc: &Document) -> Vec<String> {
    doc.page_texts(&TextOptions::default())
        .unwrap()
        .iter()
        .map(|page| page.lines().join("\n"))
        .collect()
}

/// Data hung on a trailer key the format doesn't define goes, with the key.
#[test]
fn an_unknown_trailer_key_and_what_it_holds_are_not_written() {
    let bytes = laminapdf_test_fixtures::classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            "<< /Author (SENTINEL-TRAILER-7f3a) >>",
        ],
        "/Info2 4 0 R",
    );
    let out = sanitised(bytes);
    assert!(
        !every_byte(&out)
            .iter()
            .any(|p| contains(p, b"SENTINEL-TRAILER-7f3a") || contains(p, b"/Info2"))
    );
}

#[test]
fn no_removed_byte_survives_anywhere_in_the_output() {
    for name in FILES {
        let out = sanitised(fixture(&format!("sanitise/{name}")));
        let pieces = every_byte(&out);
        for marker in GONE {
            assert!(
                !pieces.iter().any(|p| contains(p, marker)),
                "{name}: {} survived",
                String::from_utf8_lossy(marker)
            );
        }
        assert!(
            pieces.iter().any(|p| contains(p, b"LAMINA-SENTINEL-7f3a")),
            "{name}: the page text stays"
        );
        assert_eq!(
            out.windows(9).filter(|w| *w == b"startxref").count(),
            1,
            "{name}: one revision"
        );
    }
}

#[test]
fn the_raw_input_holds_every_marker_the_output_loses() {
    let raw = fixture("sanitise/hidden-everything.pdf");
    for marker in GONE {
        assert!(contains(&raw, marker), "{}", String::from_utf8_lossy(marker));
    }
}

#[test]
fn a_file_built_to_disclose_keeps_only_its_form_values_and_hidden_text() {
    let found = reveal(sanitised(disclosing())).found();
    assert_eq!(found, [Category::Forms, Category::HiddenContent]);
}

#[test]
fn a_clean_file_still_loses_its_earlier_revisions() {
    let incremental = fixture("corpus/hello-incremental.pdf");
    assert_eq!(reveal(incremental.clone()).revisions.len(), 2);
    let out = sanitised(incremental);
    assert_eq!(reveal(out).revisions.len(), 1);
}

#[test]
fn the_save_after_a_metadata_strip_writes_no_info_or_xmp_back() {
    let mut doc = Document::open_bytes(fixture("sanitise/only-metadata.pdf"), OpenOptions::default()).unwrap();
    doc.apply(vec![Op::from(laminapdf::StripMetadata::new())]).unwrap();
    let options = SaveOptions::new().with_metadata_date("D:20261201000000Z".parse().unwrap());
    let saved = doc.save(&options).unwrap();
    assert!(!reveal(saved.bytes).found().contains(&Category::Metadata));
}

/// More internal links than reveal lists: once sanitised, reveal finds no active content in
/// them (it reads on past its listing limit for anything active).
#[test]
fn many_internal_links_are_not_active_content_after_a_sanitise() {
    let n = 10_050;
    let annots: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [{}] >>",
            annots.join(" ")
        ),
    ];
    objects.extend(
        (0..n)
            .map(|_| "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /GoTo /D [3 0 R /Fit] >> >>".to_owned()),
    );
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let out = sanitised(laminapdf_test_fixtures::classic_with_root(&refs, ""));
    assert!(!reveal(out).found().contains(&Category::ActiveContent));
}
