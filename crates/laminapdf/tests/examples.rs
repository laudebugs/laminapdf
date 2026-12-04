//! ADR 0018 tier 3 for the façade's examples: each example's document, built with the fixed
//! file ID, producer and dates below, is byte-identical to its golden in
//! `fixtures/golden/examples/` and to a second run (ADR 0001 determinism). The examples take
//! these values and their input files as parameters, so the fixed values live here.
//! `cargo xtask golden --update` and `cargo xtask examples` write the outputs through
//! `write_every_example`; the other tests only compare.
#![expect(clippy::panic, reason = "test helper: a panic is a test failure")]

#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/add_a_total.rs"]
mod add_a_total;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/add_links.rs"]
mod add_links;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/add_page_marks.rs"]
mod add_page_marks;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/add_text.rs"]
mod add_text;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/add_text_box.rs"]
mod add_text_box;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/attach_factur_x.rs"]
mod attach_factur_x;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/author_form.rs"]
mod author_form;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/check_what_a_file_hides.rs"]
mod check_what_a_file_hides;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/comment_summary.rs"]
mod comment_summary;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/configure_form.rs"]
mod configure_form;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/create_contents_page.rs"]
mod create_contents_page;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/crop_pages.rs"]
mod crop_pages;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/draw_on_page.rs"]
mod draw_on_page;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/duplicate_pages.rs"]
mod duplicate_pages;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_bookmarks.rs"]
mod edit_bookmarks;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_metadata.rs"]
mod edit_metadata;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/place_content.rs"]
mod place_content;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/prepare_signature.rs"]
mod prepare_signature;
#[cfg(feature = "software-signer")]
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/sign_document.rs"]
mod sign_document;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/stamp_and_attach.rs"]
mod stamp_and_attach;

#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/check_xfa_form.rs"]
mod check_xfa_form;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_objects.rs"]
mod edit_objects;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_tagged_pdf.rs"]
mod edit_tagged_pdf;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_vector.rs"]
mod edit_vector;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_text.rs"]
mod edit_text;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/edit_xmp.rs"]
mod edit_xmp;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/element_flow.rs"]
mod element_flow;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/exchange_comments.rs"]
mod exchange_comments;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/extract_blocks.rs"]
mod extract_blocks;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/extract_chunks.rs"]
mod extract_chunks;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/extract_markdown.rs"]
mod extract_markdown;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/extract_pages.rs"]
mod extract_pages;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/extract_text.rs"]
mod extract_text;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/fill_form.rs"]
mod fill_form;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/fill_form_from_json.rs"]
mod fill_form_from_json;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/flatten_comments.rs"]
mod flatten_comments;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/flatten_form.rs"]
mod flatten_form;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/flowing_invoice.rs"]
mod flowing_invoice;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/flowing_report.rs"]
mod flowing_report;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/generate_then_edit.rs"]
mod generate_then_edit;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/hello.rs"]
mod hello;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/images_and_vectors.rs"]
mod images_and_vectors;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/images_to_pdf.rs"]
mod images_to_pdf;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/insert_pages.rs"]
mod insert_pages;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/invoice.rs"]
mod invoice;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/invoice_from_json.rs"]
mod invoice_from_json;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/links_and_outlines.rs"]
mod links_and_outlines;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/mark_for_redaction.rs"]
mod mark_for_redaction;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/mark_up.rs"]
mod mark_up;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/markdown_to_pdf.rs"]
mod markdown_to_pdf;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/merge_documents.rs"]
mod merge_documents;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/multilingual.rs"]
mod multilingual;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/organise_pages.rs"]
mod organise_pages;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/page_labels.rs"]
mod page_labels;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/pdf_a3_invoice_with_xml.rs"]
mod pdf_a3_invoice_with_xml;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/pdf_a_archive.rs"]
mod pdf_a_archive;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/pdf_ua_report.rs"]
mod pdf_ua_report;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/react_to_error_codes.rs"]
mod react_to_error_codes;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/resize_pages.rs"]
mod resize_pages;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/review_comments.rs"]
mod review_comments;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/sanitise_a_file.rs"]
mod sanitise_a_file;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/set_initial_view.rs"]
mod set_initial_view;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/snapshot_test.rs"]
mod snapshot_test;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/split_document.rs"]
mod split_document;
#[expect(dead_code, reason = "the example's own `main` is not used here")]
#[path = "../examples/style_text.rs"]
mod style_text;

mod common;

use std::error::Error;
use std::path::Path;

use common::FlowReport;
use laminapdf::{BuildOptions, Builder};
use pdf_a_archive::Level;
use sha2::{Digest, Sha256};
use snapshot_test::Outcome;

const NOTO: &str = "fonts/NotoSans-Regular.ttf";
const SCRIPT_FONTS: [&str; 5] = [
    NOTO,
    "fonts/NotoSansArabic-Regular.ttf",
    "fonts/NotoSansDevanagari-Regular.ttf",
    "fonts/NotoSansHebrew-Regular.ttf",
    "fonts/NotoSansSC-Regular.otf",
];
const PHOTO: &str = "images/photo-rgb.jpg";
const GRAY_PHOTO: &str = "images/photo-gray.jpg";
/// Each example's fixed file ID (`/ID[0]`, 16 bytes).
const HELLO_ID: &[u8; 16] = b"lamina-ex-hello!";
const INVOICE_ID: &[u8; 16] = b"lamina-ex-invoic";
const MULTILINGUAL_ID: &[u8; 16] = b"lamina-ex-multil";
const IMAGES_AND_VECTORS_ID: &[u8; 16] = b"lamina-ex-vector";
const IMAGES_TO_PDF_ID: &[u8; 16] = b"lamina-ex-images";
const LINKS_ID: &[u8; 16] = b"lamina-ex-links!";
const EDIT_ID: &[u8; 16] = b"lamina-ex-edit!!";
const FLOW_ID: &[u8; 16] = b"lamina-ex-flow!!";
const FLOWING_ID: &[u8; 16] = b"lamina-ex-flowng";
const FLOWING_INVOICE_ID: &[u8; 16] = b"lamina-ex-flowiv";
const MARKDOWN_ID: &[u8; 16] = b"lamina-ex-mrkdwn";
const JSON_INVOICE_ID: &[u8; 16] = b"lamina-ex-jsoniv";
const PRODUCER: &str = "lamina examples";
const CREATED: &str = "D:20261030120000Z";
const EDITED: &str = "D:20261030130000Z";
/// When the review example answers the marked-up report's comments.
const ANSWERED: &str = "D:20261031090000Z";

/// The review fixture's comments as a list, without its pages.
fn review_summary_list() -> Result<Vec<u8>, Box<dyn Error>> {
    let doc = laminapdf::Document::open_bytes(fixture("annotations/review.pdf"), laminapdf::OpenOptions::new())?;
    let options = laminapdf::SummaryOptions::new(laminapdf::Font::from_bytes(fixture(NOTO))?)
        .with_layout(laminapdf::SummaryLayout::List);
    Ok(doc
        .comment_summary(&options)?
        .save(&laminapdf::SaveOptions::new())?
        .bytes)
}

/// What a reader's environment would supply, fixed so the output never changes: the file ID,
/// the producer and the creation date.
fn options(id: &[u8; 16]) -> Result<BuildOptions, Box<dyn Error>> {
    Ok(BuildOptions::new()
        .with_id(*id)
        .with_producer(PRODUCER)
        .with_creation_date(CREATED.parse()?))
}

use laminapdf_test_fixtures::{fixture, fixtures_dir};

type Build = fn() -> Result<Vec<u8>, Box<dyn Error>>;

/// Every example, by the name of its golden (`<example>-<variant>` for an example that writes
/// several).
const EXAMPLES: [(&str, Build); 57] = [
    ("hello", || hello::build(options(HELLO_ID)?)),
    ("invoice", || invoice::build(options(INVOICE_ID)?, fixture(NOTO))),
    ("multilingual", || {
        multilingual::build(options(MULTILINGUAL_ID)?, SCRIPT_FONTS.map(fixture).to_vec())
    }),
    ("images_and_vectors", || {
        images_and_vectors::build(options(IMAGES_AND_VECTORS_ID)?, fixture(PHOTO))
    }),
    ("images_to_pdf", || {
        images_to_pdf::build(options(IMAGES_TO_PDF_ID)?, vec![fixture(PHOTO), fixture(GRAY_PHOTO)])
    }),
    ("links_and_outlines", || links_and_outlines::build(options(LINKS_ID)?)),
    ("generate_then_edit", || {
        generate_then_edit::build(options(EDIT_ID)?, Some(EDITED.parse()?))
    }),
    ("edit_metadata", || {
        edit_metadata::edit(fixture("golden/metadata.pdf"), EDITED.parse()?)
    }),
    // The same edit on a file that claims PDF/A-2u and PDF/UA-1, so `cargo xtask verapdf` (which
    // validates every example's output) checks that an edit keeps both claims.
    ("edit_metadata-pdfa", || {
        edit_metadata::edit(fixture("golden/examples/pdf_a_archive-2u.pdf"), EDITED.parse()?)
    }),
    ("add_links", || add_links::add(fixture("golden/tagged-report.pdf"))),
    // The same links on a file that claims PDF/UA-1, so `cargo xtask verapdf` (which validates every
    // example's output) checks that a new link keeps the claim.
    ("add_links-pdfua", || {
        add_links::add(fixture("golden/examples/pdf_ua_report.pdf"))
    }),
    ("mark_up", || {
        mark_up::mark_up(fixture("golden/tagged-report.pdf"), EDITED.parse()?)
    }),
    // The same marks on a file that claims PDF/UA-1, so `cargo xtask verapdf` checks that new
    // annotations keep the claim.
    ("mark_up-pdfua", || {
        mark_up::mark_up(fixture("golden/examples/pdf_ua_report.pdf"), EDITED.parse()?)
    }),
    ("draw_on_page", || {
        draw_on_page::draw_on_page(fixture("golden/tagged-report.pdf"), EDITED.parse()?)
    }),
    ("add_text_box", || {
        add_text_box::add_text_box(fixture("golden/tagged-report.pdf"), EDITED.parse()?)
    }),
    ("stamp_and_attach", || {
        stamp_and_attach::stamp_and_attach(fixture("golden/tagged-report.pdf"), EDITED.parse()?)
    }),
    // The report branded with a band, a logo and a wordmark placed as page content.
    ("place_content", || {
        place_content::place_content(
            fixture("golden/tagged-report.pdf"),
            fixture("content/add/logo-alpha.png"),
            fixture("content/add/logo.pdf"),
            EDITED.parse()?,
        )
    }),
    // The report with a note and a greeting typed as page content, the greeting in two fonts.
    ("add_text", || {
        add_text::add_text(
            fixture("golden/tagged-report.pdf"),
            fixture(NOTO),
            fixture("fonts/NotoSansArabic-Regular.ttf"),
            EDITED.parse()?,
        )
    }),
    // The PDF/A-2 and PDF/UA-1 archive with a watermark, a header and footer and Bates numbers on its pages.
    ("add_page_marks", || {
        add_page_marks::add_page_marks(
            fixture("golden/examples/pdf_a_archive-2u.pdf"),
            fixture(NOTO),
            "archive.pdf",
            "27 Nov 2026",
            EDITED.parse()?,
        )
    }),
    // The marked-up report answered: a reply to its note and its highlight marked done.
    ("review_comments", || {
        review_comments::review(fixture("golden/examples/mark_up.pdf"), ANSWERED.parse()?)
    }),
    // The marked-up report flattened for printing: its marks drawn into the page.
    ("flatten_comments", || {
        flatten_comments::flatten(fixture("golden/examples/mark_up.pdf"))
    }),
    // The invoice form filled from JSON and flattened for printing: its answers drawn into the page.
    ("flatten_form", || {
        let answers = String::from_utf8(fixture("forms/data/invoice.json"))?;
        flatten_form::flatten(fixture("forms/invoice.pdf"), &answers)
    }),
    // A static XFA form, with its XFA part taken out so every app shows the fields' answers.
    ("check_xfa_form", || {
        check_xfa_form::check(fixture("forms/xfa-static.pdf"))
    }),
    // The answered review summarised: each page beside its comments, PDF/UA-1.
    ("comment_summary", || {
        comment_summary::summarise(fixture("golden/examples/review_comments.pdf"), fixture(NOTO))
    }),
    // The review fixture summarised in both layouts, so `cargo xtask verapdf` (the nightly) checks
    // each as PDF/UA-1.
    ("comment_summary-review", || {
        comment_summary::summarise(fixture("annotations/review.pdf"), fixture(NOTO))
    }),
    ("comment_summary-review-list", review_summary_list),
    ("edit_bookmarks", || {
        edit_bookmarks::edit(fixture("golden/links-and-outlines.pdf"))
    }),
    ("duplicate_pages", || {
        duplicate_pages::duplicate(fixture("pages/forms.pdf"))
    }),
    ("crop_pages", || crop_pages::crop(fixture("pages/boxes.pdf"))),
    ("edit_objects", || {
        edit_objects::edit(fixture("golden/examples/images_and_vectors.pdf"))
    }),
    ("edit_vector", || {
        edit_vector::edit(fixture("golden/examples/images_and_vectors.pdf"))
    }),
    ("edit_text", || edit_text::edit(fixture("golden/examples/hello.pdf"))),
    ("style_text", || style_text::style(fixture("golden/examples/hello.pdf"))),
    // A tagged PDF/UA-1 report edited: `cargo xtask verapdf` checks that the tags kept up.
    ("edit_tagged_pdf", || {
        edit_tagged_pdf::edit(fixture("golden/examples/pdf_ua_report.pdf"))
    }),
    ("resize_pages", || resize_pages::resize(fixture("pages/geometry.pdf"))),
    ("insert_pages", || {
        insert_pages::insert(fixture("pages/forms.pdf"), fixture("pages/references.pdf"))
    }),
    ("extract_pages", || extract_pages::extract(fixture("pages/labels.pdf"))),
    ("merge_documents", || {
        merge_documents::merge(vec![
            ("references.pdf".to_owned(), fixture("pages/references.pdf")),
            ("hello.pdf".to_owned(), fixture("corpus/hello.pdf")),
        ])
    }),
    ("split_document-1", || part(0)),
    ("split_document-2", || part(1)),
    ("split_document-3", || part(2)),
    // A review recorded in a PDF/A-2b file's XMP metadata: `cargo xtask verapdf` checks that the
    // declared extension schemas keep the claim.
    ("edit_xmp", || {
        edit_xmp::edit(fixture("golden/examples/pdf_a_archive-2b.pdf"), EDITED.parse()?)
    }),
    ("organise_pages", || {
        organise_pages::organise(fixture("pages/references.pdf"))
    }),
    ("create_contents_page", || {
        create_contents_page::add_contents(fixture("golden/links-and-outlines.pdf"), fixture(NOTO))
    }),
    // The same page in a file that claims PDF/UA-1, so `cargo xtask verapdf` checks that the
    // contents page, its links and its tags keep the claim.
    ("create_contents_page-pdfua", || {
        create_contents_page::add_contents(fixture("golden/flow-table.pdf"), fixture(NOTO))
    }),
    ("set_initial_view", || {
        set_initial_view::open_on(fixture("corpus/outline.pdf"), 1)
    }),
    ("page_labels", || {
        page_labels::label(fixture("golden/examples/links_and_outlines.pdf"))
    }),
    ("pdf_ua_report", || pdf_ua_report::build(fixture(NOTO))),
    ("pdf_a_archive-2b", || {
        pdf_a_archive::build(Level::A2b, fixture(NOTO), fixture(PHOTO))
    }),
    ("pdf_a_archive-2u", || {
        pdf_a_archive::build(Level::A2u, fixture(NOTO), fixture(PHOTO))
    }),
    ("pdf_a3_invoice_with_xml", || {
        pdf_a3_invoice_with_xml::build(fixture(NOTO))
    }),
    // The PDF/A-3 invoice made Factur-X: `cargo xtask verapdf` checks that the attached XML and
    // the Factur-X properties keep it PDF/A-3b.
    ("attach_factur_x", || {
        attach_factur_x::attach(fixture("golden/examples/pdf_a3_invoice_with_xml.pdf"), EDITED.parse()?)
    }),
    ("element_flow", || {
        element_flow::build(options(FLOW_ID)?, fixture(PHOTO), &FlowReport::load().as_report())
    }),
    ("flowing_report", || {
        let fonts = [NOTO, "fonts/NotoSans-RegularBold.ttc", SCRIPT_FONTS[1], SCRIPT_FONTS[2]];
        flowing_report::build(options(FLOWING_ID)?, fonts.map(fixture), fixture(PHOTO))
    }),
    ("flowing_invoice", || {
        flowing_invoice::build(
            options(FLOWING_INVOICE_ID)?,
            fixture(NOTO),
            fixture("fonts/NotoSans-RegularBold.ttc"),
        )
    }),
    ("invoice_from_json", || {
        invoice_from_json::build(
            options(JSON_INVOICE_ID)?,
            &fixture("documents/invoice.json"),
            &fixture("documents/invoice-data.json"),
            fixture(NOTO),
            fixture("fonts/NotoSans-RegularBold.ttc"),
        )
    }),
    ("markdown_to_pdf", || {
        let markdown = String::from_utf8(fixture("markdown/report.md"))?;
        let fonts = [NOTO, "fonts/NotoSans-RegularBold.ttc", SCRIPT_FONTS[1], SCRIPT_FONTS[2]];
        markdown_to_pdf::build(options(MARKDOWN_ID)?, &markdown, fonts.map(fixture), fixture(PHOTO))
    }),
];

/// The `index`th chapter `split_document` cuts `chapters.pdf` into.
fn part(index: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut parts = split_document::split(fixture("pages/chapters.pdf"))?;
    if index >= parts.len() {
        return Err(format!("split_document made {} parts", parts.len()).into());
    }
    Ok(parts.swap_remove(index))
}

fn golden(name: &str) -> Vec<u8> {
    let path = fixtures_dir().join(format!("golden/examples/{name}.pdf"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}; run `cargo xtask golden --update`", path.display()))
}

#[test]
fn every_example_matches_its_golden() {
    let stale: Vec<&str> = EXAMPLES
        .iter()
        .filter(|(name, build)| build().unwrap() != golden(name))
        .map(|(name, _)| *name)
        .collect();
    assert!(
        stale.is_empty(),
        "examples differ from fixtures/golden/examples/: {stale:?}"
    );
}

#[test]
fn every_example_gives_the_same_bytes_twice() {
    let differ: Vec<&str> = EXAMPLES
        .iter()
        .filter(|(_, build)| build().unwrap() != build().unwrap())
        .map(|(name, _)| *name)
        .collect();
    assert!(differ.is_empty(), "nondeterministic examples: {differ:?}");
}

#[test]
fn every_example_reopens_without_warnings() {
    for (name, build) in EXAMPLES {
        let doc = laminapdf::Document::open_bytes(build().unwrap(), laminapdf::OpenOptions::new().with_strict(true))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(doc.page_count().unwrap() > 0, "{name}");
        assert_eq!(doc.warnings().remaining(), 0, "{name}");
    }
}

#[test]
fn the_tagged_invoice_leaves_nothing_untagged() {
    let mut b = Builder::new(options(INVOICE_ID).unwrap().with_tagged(true));
    invoice::draw(&mut b, fixture(NOTO)).unwrap();
    assert_eq!(b.tagging_diagnostics(), []);
}

#[test]
fn generate_then_edit_appends_the_edit_to_the_generated_file() {
    let generated = generate_then_edit::generate(options(EDIT_ID).unwrap()).unwrap();
    let edited = generate_then_edit::build(options(EDIT_ID).unwrap(), None).unwrap();
    assert!(edited.starts_with(&generated) && edited.len() > generated.len());
}

#[test]
fn generate_then_edit_retitles_the_document() {
    let edited = generate_then_edit::build(options(EDIT_ID).unwrap(), None).unwrap();
    let doc = laminapdf::Document::open_bytes(edited, laminapdf::OpenOptions::new()).unwrap();
    assert_eq!(doc.info().unwrap().title.as_deref(), Some("Final report"));
}

/// Writes every example's document into `$LAMINA_PDF_EXAMPLES_OUT`, for `cargo xtask examples`
/// (which compares them with the goldens and runs `qpdf --check`) and `cargo xtask golden
/// --update`. Without the variable it does nothing: the nightly scaling job runs every ignored test.
#[test]
#[ignore = "run by cargo xtask examples and cargo xtask golden --update"]
fn write_every_example() {
    let Some(out) = std::env::var_os("LAMINA_PDF_EXAMPLES_OUT") else {
        return;
    };
    std::fs::create_dir_all(&out).unwrap();
    for (name, build) in EXAMPLES {
        std::fs::write(Path::new(&out).join(format!("{name}.pdf")), build().unwrap()).unwrap();
    }
}

#[test]
fn every_golden_has_an_example() {
    let dir = fixtures_dir().join("golden/examples");
    let orphans: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| !EXAMPLES.iter().any(|(name, _)| *f == format!("{name}.pdf")))
        .collect();
    assert!(orphans.is_empty(), "goldens without an example: {orphans:?}");
}

/// The examples are listed here (to build them in process), in `Cargo.toml` (`[[example]]`, for
/// `required-features`) and found by `cargo xtask examples` in the folder: all must agree.
#[test]
fn every_example_file_is_listed_here_and_in_the_manifest() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<String> = std::fs::read_dir(root.join("examples"))
        .unwrap()
        .filter_map(|e| {
            let path = e.unwrap().path();
            (path.extension()? == "rs").then(|| path.file_stem().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    files.sort();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut in_manifest: Vec<String> = manifest
        .split("[[example]]")
        .skip(1)
        // An entry with its own `path` (examples/differential/) is a tool, not a golden example.
        .filter(|block| !block.contains("\npath = "))
        .filter_map(|block| block.split('"').nth(1).map(str::to_owned))
        .collect();
    in_manifest.sort();
    // A golden `<example>-<variant>` comes from `<example>.rs`.
    let mut here: Vec<String> = EXAMPLES
        .iter()
        .map(|(name, _)| name.split_once('-').map_or(*name, |(stem, _)| stem).to_owned())
        .collect();
    // Examples that read a PDF have no PDF golden; each has its own test.
    here.extend(READERS.iter().map(|r| (*r).to_owned()));
    here.sort();
    here.dedup();
    assert_eq!((&here, &in_manifest), (&files, &files));
}

/// Compares `text` with the golden at `path` under `fixtures/`; `UPDATE_GOLDEN=1` rewrites it. The
/// docs site shows these goldens as the reading examples' output.
fn check_text_golden(path: &str, text: &str) {
    let golden = fixtures_dir().join(path);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap_or_else(|| panic!("no parent")))
            .unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&golden, text).unwrap_or_else(|e| panic!("{e}"));
    }
    let want = std::fs::read_to_string(&golden).unwrap_or_default();
    assert!(text == want, "{} is stale: run with UPDATE_GOLDEN=1", golden.display());
}

/// The examples that read a PDF instead of building one, or whose output their own test checks
/// (`exchange_comments`, whose PDF is the marked-up report with the review's replies back).
const READERS: [&str; 17] = [
    "add_a_total",
    "author_form",
    "configure_form",
    "check_what_a_file_hides",
    "exchange_comments",
    "extract_blocks",
    "extract_chunks",
    "extract_markdown",
    "extract_text",
    "fill_form",
    "fill_form_from_json",
    "mark_for_redaction",
    "prepare_signature",
    "react_to_error_codes",
    "sanitise_a_file",
    "sign_document",
    "snapshot_test",
];

#[test]
fn react_to_error_codes_asks_for_a_password_then_again_and_refuses_a_non_pdf() {
    use react_to_error_codes::{NextStep, open_or_ask};
    let file = fixture("encrypted/r6-aes-256-user.pdf");
    let next = |password: Option<&str>| open_or_ask(file.clone(), password).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(next(None), NextStep::AskForPassword);
    assert_eq!(next(Some("nope")), NextStep::AskAgain);
    assert_eq!(
        next(Some("Pässwört-6")),
        NextStep::Show {
            pages: 2,
            warnings: Vec::new()
        }
    );
    let not_pdf = open_or_ask(b"not a PDF".to_vec(), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(not_pdf, NextStep::NotAPdf);
}

#[test]
fn check_what_a_file_hides_finds_an_old_revision_hidden_text_and_metadata() {
    use check_what_a_file_hides::{FailedRedaction, report, what_it_hides};
    let hides = |path: &str| what_it_hides(fixture(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    // A letter whose later revision deleted a word that the first one still holds.
    let letter = hides("corpus/hello-incremental.pdf");
    assert_eq!(letter.categories, ["history"]);
    assert_eq!(
        letter.redactions,
        [FailedRedaction {
            code: "text-in-earlier-revision",
            page: None
        }]
    );
    // Invisible text on its first page, and metadata.
    let brochure = hides("corpus/text-example.pdf");
    assert_eq!(brochure.categories, ["metadata", "hidden-content"]);
    assert_eq!(brochure.redactions, []);
    // The report is a golden: the docs' guide shows it as the example's output, for the two
    // files under the names the guide gives them. `UPDATE_GOLDEN=1` rewrites it.
    let printed = report("letter.pdf", &letter) + &report("brochure.pdf", &brochure);
    check_text_golden("reveal/examples/check_what_a_file_hides.txt", &printed);
}

#[test]
fn sanitise_a_file_reports_what_it_removed_and_saves_one_revision() {
    let (report, clean) =
        sanitise_a_file::sanitise(fixture("sanitise/hidden-everything.pdf")).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output, which the TypeScript twin prints too.
    // `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("reveal/examples/sanitise_a_file.txt", &report);
    assert_eq!(clean.windows(9).filter(|w| *w == b"startxref").count(), 1);
}

/// The text-line fixture's first name marked by area: the example reports what the mark takes
/// (`fixtures/reveal/examples/mark_for_redaction.txt`, which the TypeScript twin prints too) and
/// saves after the original.
#[test]
fn mark_for_redaction_reports_what_the_mark_takes_and_saves_after_the_original() {
    let file = fixture("redaction/text-line.pdf");
    let area = laminapdf::RectPt::from_points(120.0, 80.0, 90.0, 16.0);
    let (report, marked) = mark_for_redaction::mark(file.clone(), area).unwrap_or_else(|e| panic!("{e}"));
    check_text_golden("reveal/examples/mark_for_redaction.txt", &report);
    assert!(marked.starts_with(&file));
}

#[test]
fn fill_form_prints_every_field_with_its_new_value_and_saves_after_the_original() {
    let form = fixture("forms/fields.pdf");
    let (report, filled) = fill_form::fill(form.clone()).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output. `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("forms/examples/fill_form.txt", &report);
    assert!(filled.starts_with(&form));
}

#[test]
fn author_form_adds_every_kind_of_field_to_a_page_and_saves_after_the_original() {
    let page = fixture("forms/blank-page.pdf");
    let (report, form) = author_form::author(page.clone()).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output. `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("forms/examples/author_form.txt", &report);
    assert!(form.starts_with(&page));
}

#[test]
fn fill_form_from_json_fills_the_invoice_and_its_totals_and_saves_after_the_original() {
    let form = fixture("forms/invoice.pdf");
    let answers = String::from_utf8(fixture("forms/data/invoice.json")).unwrap_or_else(|e| panic!("{e}"));
    let (report, filled) = fill_form_from_json::fill(form.clone(), &answers).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output. `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("forms/examples/fill_form_from_json.txt", &report);
    assert!(filled.starts_with(&form));
}

#[test]
fn check_what_a_file_hides_reports_a_file_with_nothing_beyond_its_pages() {
    use check_what_a_file_hides::{Hidden, report};
    let clean = Hidden {
        categories: Vec::new(),
        redactions: Vec::new(),
    };
    assert_eq!(report("clean.pdf", &clean), "clean.pdf: nothing beyond its pages\n");
}

#[test]
fn extract_markdown_writes_the_invoices_markdown_json_and_chunks() {
    let out = std::env::temp_dir().join(format!("laminapdf-extract-example-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let invoice = fixture("golden/examples/invoice.pdf");
    extract_markdown::write_outputs(&invoice, &out, "invoice").unwrap_or_else(|e| panic!("{e}"));
    let read = |name: &str| std::fs::read_to_string(out.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    // The whole Markdown is a golden: the docs' Extract Markdown recipe shows it as the example's
    // output. `UPDATE_GOLDEN=1` rewrites it.
    let markdown = read("invoice.md");
    check_text_golden("extract/examples/invoice.md", &markdown);
    assert!(markdown.starts_with("<!-- page 1 -->\n\n# Invoice 42\n"));
    assert!(read("invoice.json").starts_with(r#"{"schema":"laminapdf.extract/1""#));
    assert!(read("invoice.chunks.jsonl").lines().count() >= 1);
    let _ = std::fs::remove_dir_all(&out);
}

/// The text, block list and chunks the extraction guide shows as its examples' output, each a
/// golden in `fixtures/extract/examples/` (`UPDATE_GOLDEN=1` rewrites them).
#[test]
fn extract_text_blocks_and_chunks_print_their_goldens_for_the_invoice() {
    let invoice = || fixture("golden/examples/invoice.pdf");
    let outputs = [
        ("invoice.txt", extract_text::text_of(invoice())),
        ("invoice-blocks.txt", extract_blocks::blocks_of(invoice())),
        ("invoice-chunks.txt", extract_chunks::chunks_of(invoice())),
    ];
    for (name, out) in outputs {
        check_text_golden(
            &format!("extract/examples/{name}"),
            &out.unwrap_or_else(|e| panic!("{name}: {e}")),
        );
    }
}

/// `SNAPSHOT_HELLO_SHA256` in `packages/sdk/test/snapshot-test.test.ts`: `hello` built with the
/// TypeScript `TEST_OPTIONS`, which `test_options()` must reproduce byte for byte.
const SNAPSHOT_TEST: &str = include_str!("../../../packages/sdk/test/snapshot-test.test.ts");

fn snapshot_hello_sha256() -> &'static str {
    const PREFIX: &str = "export const SNAPSHOT_HELLO_SHA256 = \"";
    let start = SNAPSHOT_TEST
        .find(PREFIX)
        .unwrap_or_else(|| panic!("snapshot-test.test.ts no longer declares SNAPSHOT_HELLO_SHA256"))
        + PREFIX.len();
    SNAPSHOT_TEST.get(start..start + 64).unwrap_or_default()
}

#[test]
fn snapshot_test_options_give_the_typescript_bytes() {
    let bytes = hello::build(snapshot_test::test_options().unwrap()).unwrap();
    let hash = laminapdf_test_fixtures::hex(&Sha256::digest(&bytes));
    assert_eq!(hash, snapshot_hello_sha256());
}

#[test]
fn snapshot_test_creates_matches_reports_and_updates_its_reference() {
    let dir = std::env::temp_dir().join(format!("laminapdf-snapshot-example-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let reference = dir.join("hello.pdf");
    let pending = dir.join("hello.new.pdf");
    let _ = std::fs::remove_file(&reference);
    let compare = |bytes: &[u8], update| snapshot_test::compare_with_reference(bytes, &reference, update).unwrap();
    let approved = hello::build(snapshot_test::test_options().unwrap()).unwrap();
    let other = hello::build(snapshot_test::test_options().unwrap().with_producer("another app")).unwrap();

    assert_eq!(compare(&approved, false), Outcome::Created);
    assert_eq!(compare(&approved, false), Outcome::Same);
    assert_eq!(compare(&other, false), Outcome::Changed);
    assert_eq!(
        std::fs::read(&reference).unwrap(),
        approved,
        "a change leaves the reference alone"
    );
    assert_eq!(
        std::fs::read(&pending).unwrap(),
        other,
        "and writes the new PDF beside it"
    );
    assert_eq!(compare(&other, true), Outcome::Changed);
    assert_eq!(
        std::fs::read(&reference).unwrap(),
        other,
        "update replaces the reference"
    );
    assert!(!pending.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn set_initial_view_opens_on_the_page_at_its_width_and_keeps_a_script() {
    use laminapdf::{Document, OpenOptions, OpenTarget, PageMode, PageTargetView};
    let edited = set_initial_view::open_on(fixture("corpus/outline.pdf"), 1).unwrap_or_else(|e| panic!("{e}"));
    let doc = Document::open_bytes(edited, OpenOptions::new()).unwrap_or_else(|e| panic!("{e}"));
    let view = doc.initial_view().unwrap_or_else(|e| panic!("{e}"));
    let OpenTarget::Page(target) = view.open else {
        panic!("not a page: {:?}", view.open);
    };
    assert_eq!((target.page, target.view), (1, PageTargetView::FitWidth { y: None }));
    assert_eq!(
        (view.page_mode, view.preferences.display_doc_title),
        (Some(PageMode::Outlines), true)
    );
    // A file that opens with a script keeps it, and still gets the panel.
    let scripted = laminapdf_test_fixtures::classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (app.alert(1)) >> >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>",
            "<< /Type /Page /Parent 2 0 R >>",
        ],
        "",
    );
    let edited = set_initial_view::open_on(scripted, 0).unwrap_or_else(|e| panic!("{e}"));
    let view = Document::open_bytes(edited, OpenOptions::new())
        .and_then(|doc| doc.initial_view())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (view.open, view.page_mode),
        (OpenTarget::Action("JavaScript".to_owned()), Some(PageMode::Outlines))
    );
}

#[test]
fn exchange_comments_brings_the_reviewers_replies_back_into_the_marked_up_report() {
    // The answered review's comments go out as XFDF and come back into the report it answered:
    // the comments already there are kept, and the reply and the status are added.
    let xfdf = exchange_comments::export_comments(fixture("golden/examples/review_comments.pdf"), "mark_up.pdf")
        .unwrap_or_else(|e| panic!("{e}"));
    let merged = exchange_comments::import_comments(fixture("golden/examples/mark_up.pdf"), &xfdf)
        .unwrap_or_else(|e| panic!("{e}"));
    let count = |bytes: Vec<u8>| {
        laminapdf::Document::open_bytes(bytes, laminapdf::OpenOptions::new())
            .and_then(|d| d.page_annotations(0))
            .map_or_else(|e| panic!("{e}"), |a| a.len())
    };
    assert_eq!(count(merged), count(fixture("golden/examples/review_comments.pdf")));
}

#[test]
fn configure_form_labels_moves_and_shows_a_field_again_and_saves_after_the_original() {
    let form = fixture("forms/fields.pdf");
    let (report, saved) = configure_form::configure(form.clone()).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output. `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("forms/examples/configure_form.txt", &report);
    assert!(saved.starts_with(&form));
}

#[test]
fn prepare_signature_adds_a_locked_and_an_invisible_signature_field_after_the_original() {
    let form = fixture("forms/fields.pdf");
    let (report, saved) = prepare_signature::prepare(form.clone()).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output. `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("forms/examples/prepare_signature.txt", &report);
    assert!(saved.starts_with(&form));
}

#[cfg(feature = "software-signer")]
#[test]
fn sign_document_appends_a_signature_after_the_original_that_covers_the_whole_file() {
    let id = laminapdf_sign::test_support::p256_identity();
    let when = "D:20261130120000Z".parse().unwrap_or_else(|e| panic!("{e:?}"));
    let original = fixture("corpus/hello.pdf");
    let (report, signed) =
        sign_document::sign(original.clone(), &id.pkcs8, id.certificates, when).unwrap_or_else(|e| panic!("{e}"));
    check_text_golden("signed/examples/sign_document.txt", &report);
    assert!(signed.starts_with(&original));
    let doc = laminapdf::Document::open_bytes(signed, laminapdf::OpenOptions::new()).unwrap_or_else(|e| panic!("{e}"));
    let signed_fields = doc
        .form()
        .unwrap_or_else(|e| panic!("{e}"))
        .fields
        .iter()
        .filter(|f| f.signed)
        .count();
    assert_eq!(signed_fields, 1);
}

#[test]
fn add_a_total_formats_validates_and_adds_up_two_prices_and_saves_after_the_original() {
    let form = fixture("forms/blank-page.pdf");
    let (report, saved) = add_a_total::add_a_total(form.clone()).unwrap_or_else(|e| panic!("{e}"));
    // The report is a golden, the example's output. `UPDATE_GOLDEN=1` rewrites it.
    check_text_golden("forms/examples/add_a_total.txt", &report);
    assert!(saved.starts_with(&form));
}
