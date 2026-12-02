//! Sanitising and saving (E11d, E11h): after `Sanitise(all)` and a save, `laminapdf reveal`
//! finds nothing in the removed categories on every sanitiser fixture (but the invisible OCR
//! text a sanitise keeps), and no removed byte survives anywhere in the output: no earlier
//! revision, no orphaned object, no packet or script, no hidden layer or hidden text, in the raw
//! bytes or in any decoded stream.
#![cfg(feature = "extract")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

use laminapdf::extract::{DropReason, TextOptions};
use laminapdf::reveal::{Category, Reveal};
use laminapdf::{CancelToken, Document, Op, OpenOptions, Sanitise, SaveMode, SaveOptions};
use laminapdf_test_fixtures::{disclosing, fixture};

/// Every sanitiser fixture.
const FILES: [&str; 9] = [
    "hidden-everything.pdf",
    "only-hidden.pdf",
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
const GONE: [&[u8]; 9] = [
    b"SENTINEL-HIDDEN-7f3a",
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

/// The fixtures whose invisible OCR text (`LAMINA-OCR-7f3a`) a sanitise keeps.
const OCR: [&str; 2] = ["hidden-everything.pdf", "only-hidden.pdf"];

/// capability: G.08 pdf round-trip
/// capability: G.09 pdf round-trip
/// capability: G.10 pdf round-trip
/// capability: G.13 pdf write
#[test]
fn reveal_finds_nothing_it_was_asked_to_remove_on_every_fixture() {
    for name in FILES {
        let out = sanitised(fixture(&format!("sanitise/{name}")));
        let reveal = reveal(out);
        let found = reveal.found();
        // Hidden content may be left only as the invisible text an OCR layer draws, which a
        // sanitise keeps and its report lists (#908): no off layer, no other hidden text.
        assert!(
            REMOVED
                .iter()
                .all(|c| !found.contains(c) || *c == Category::HiddenContent),
            "{name}: {found:?}"
        );
        assert!(reveal.disclosure.layers_off.is_empty(), "{name}");
        assert!(reveal.disclosure.redactions().is_empty(), "{name}");
        let reasons: Vec<DropReason> = reveal.hidden.iter().map(|d| d.reason).collect();
        assert!(
            reasons.iter().all(|r| *r == DropReason::Invisible),
            "{name}: {reasons:?}"
        );
        assert_eq!(found.contains(&Category::HiddenContent), OCR.contains(&name), "{name}");
    }
}

/// What every page shows reads the same before and after, but the hidden runs that went
/// (E11 plan §9): every line that held a removed run held nothing else.
#[test]
fn the_page_text_reads_the_same_before_and_after_but_the_removed_runs() {
    for name in FILES {
        let bytes = fixture(&format!("sanitise/{name}"));
        let before: Vec<String> = text(&Document::open_bytes(bytes.clone(), OpenOptions::default()).unwrap())
            .into_iter()
            .map(|page| {
                page.lines()
                    .filter(|l| !l.contains("SENTINEL-HIDDEN-7f3a"))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect();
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
            pieces.iter().any(|p| contains(p, b"LAMINA-OCR-7f3a")),
            OCR.contains(&name),
            "{name}: invisible OCR text stays"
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
fn a_file_built_to_disclose_keeps_only_its_form_values() {
    // Its off layer "Draft notes" and the word under the black box go with the hidden content.
    let found = reveal(sanitised(disclosing())).found();
    assert_eq!(found, [Category::Forms]);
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

/// The preview (#911): the report a sanitise of `categories` would give, with the document left
/// as it was.
#[test]
fn the_preview_lists_what_the_sanitise_then_removes_and_changes_nothing() {
    for name in FILES {
        let bytes = fixture(&format!("sanitise/{name}"));
        let mut doc = Document::open_bytes(bytes, OpenOptions::default()).unwrap();
        let preview = doc.preview_sanitise(&Sanitise::all().categories).unwrap();
        assert!(!doc.has_unsaved_changes(), "{name}: the preview left a change");
        assert!(!doc.rewrite_requested(), "{name}: the preview asked for a rewrite");
        assert!(doc.undo().unwrap().is_none(), "{name}: the preview left an undo step");
        let edited = doc.apply(vec![Op::from(Sanitise::all())]).unwrap();
        assert_eq!(
            edited.sanitised.as_ref(),
            Some(&preview),
            "{name}: the preview and the sanitise differ"
        );
    }
}

#[test]
fn the_preview_of_some_categories_lists_only_those() {
    let mut doc = Document::open_bytes(fixture("sanitise/hidden-everything.pdf"), OpenOptions::default()).unwrap();
    let preview = doc.preview_sanitise(&[laminapdf::SanitiseCategory::Metadata]).unwrap();
    assert_ne!(preview.metadata.len(), 0);
    assert_eq!(
        (
            preview.annotations.len(),
            preview.attachments.len(),
            preview.active_content.len()
        ),
        (0, 0, 0)
    );
    // A second preview of every category still sees everything: the first changed nothing.
    let all = doc.preview_sanitise(&Sanitise::all().categories).unwrap();
    assert_eq!(all.metadata, preview.metadata);
    assert_ne!(all.annotations.len(), 0);
    assert_ne!(all.attachments.len(), 0);
}
