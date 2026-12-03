//! The Lamina PDF half of the round-trip suite (ADR 0018 tier 7; todo B3c), shared by the
//! `roundtrip` example (which writes the outputs for `cargo xtask roundtrip`) and
//! `tests/roundtrip_suite.rs` (the fast lane's lamina-only run): for each fixture × proving op
//! × mode × overrides, saves with Lamina PDF, checks the planner's decision against the expected
//! one, reopens every output in Lamina PDF and compares its facts, and lists what pdf.js, `PDFium`
//! and qpdf must see in each.
//!
//! Expectations come from the fixture's category, not from the planner: plain corpus files
//! save in every mode; a repaired base only as a full rewrite; a signed base incrementally
//! (and refuses a requested full rewrite) unless the op breaks its certification; a signed and
//! repaired base only with the override, as a full rewrite; an encrypted base keeps its
//! protection, and with `remove_encryption` is written as a plaintext full rewrite.
#![allow(
    deprecated,
    reason = "SetInfo is these tests' simplest edit; it stays supported, so they keep exercising it"
)]
#![allow(
    unreachable_pub,
    reason = "shared by the tests and the `roundtrip` example, as `tests/common` helpers are"
)]
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test support: a panic is a test failure"
)]
#![allow(clippy::match_same_arms, reason = "one arm per category and mode reads as a table")]

use std::collections::BTreeMap;
use std::path::Path;

use laminapdf_cos::OpenOptions;
use laminapdf_model::xmp::{RdfValue, XmpValue};
use laminapdf_model::{
    LabelStyle, OpenAction, PageId, PageLayout, PageMode, PagePosition, PageSize, Rotation, UserSpaceRect,
};
use laminapdf_ops::{
    CropMargins, CropPages, DeletePages, Document, DuplicatePages, InfoPatch, InsertBlankPages, InsertPagesFrom,
    MergeDocuments, MergeSource, MetadataKey, MetadataPatch, MovePages, Op, OpenAt, OpenZoom, OrientationMethod,
    Origin, PageBoxes, PageLabelRange, PageOrientation, RemoveMetadata, ReplacePages, ResizePages, ReversePages,
    RotatePage, RotatePages, SetInfo, SetInitialView, SetMetadata, SetOrientation, SetPageBoxes, SetPageLabels,
    SetXmpProperty, SourceId, SplitBy, WindowPreferencesPatch, read_metadata,
};
use laminapdf_save::{Restriction, Save, SaveError, SaveMode, SaveOptions, SavePlanner, SaveReport};
use serde_json::{Value, json};

use super::copy;
use super::roundtrip_attachments::{ATTACHED, attach_op, attached_problem, attachment_facts, sha256};

/// What a fixture is, which decides every expectation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    /// Opens without repair, unsigned, unencrypted: every mode saves.
    Plain,
    /// A repaired base: only a full rewrite.
    Repaired,
    /// An approval signature or timestamp: incremental only.
    Signed,
    /// Certified: the proving ops break the certification; only with the override.
    Certified,
    /// Signed and repaired: only with the override, as a full rewrite.
    SignedRepaired,
    /// Encrypted (`corpus/enc.pdf`), opened with an empty user password that restricts what the
    /// file allows: saves keep the protection, and removing or changing it is refused, since that
    /// needs the owner password (E11 plan §2.2).
    Encrypted,
    /// Encrypted (`encrypted/r6-aes-256-empty.pdf`) with an empty user password that grants
    /// everything: saves keep the protection, and removing or changing it is allowed, as a full
    /// rewrite.
    EncryptedOpen,
    /// Signed and encrypted: both overrides, as a full rewrite.
    SignedEncrypted,
}

/// What the `setInfo` cases write: `/Title`, `/Author`, `/Subject`, `/Keywords` (J.01).
const INFO: [(&str, &str); 4] = [
    ("Title", "Round trip"),
    ("Author", "lamina round trip"),
    ("Subject", "Every case of the suite"),
    ("Keywords", "lamina, round trip"),
];

/// The `rotatePage` rotations, one per fixture in turn, so each of 90, 180 and 270 (C.08) is
/// saved from every kind of fixture.
const ROTATIONS: [Rotation; 3] = [Rotation::Clockwise90, Rotation::Half, Rotation::Clockwise270];

/// The corpus files that open without repair and are neither signed nor encrypted.
pub const PLAIN_CORPUS: [&str; 10] = [
    "hello.pdf",
    "hello-incremental.pdf",
    "hello-xrefstm.pdf",
    "imaging-demo.pdf",
    "text-example.pdf",
    "raw.pdf",
    "pdflib.pdf",
    "fpdf2.pdf",
    "reportlab.pdf",
    "outline.pdf",
];

/// B5b's goldens (text, links, outlines, labels, metadata).
pub const B5B_BUILT: [&str; 4] = [
    "build-text-latin.pdf",
    "build-text-multiscript.pdf",
    "links-and-outlines.pdf",
    "metadata.pdf",
];

/// A file with a contents page the façade made (E3l): `links-and-outlines.pdf` with the page
/// inserted before its first, written by the `create_contents_page` example's golden.
pub const CONTENTS_PAGE: &str = "examples/create_contents_page.pdf";

/// The goldens `laminapdf-build` writes (B5a, then [`B5B_BUILT`]), and the façade's
/// [`CONTENTS_PAGE`]: plain files too, so the full lane's qpdf, pdf.js and PDFium checks cover
/// the builder's output.
pub const PLAIN_BUILT: [&str; 7] = [
    "vectors.pdf",
    "images.pdf",
    B5B_BUILT[0],
    B5B_BUILT[1],
    B5B_BUILT[2],
    B5B_BUILT[3],
    CONTENTS_PAGE,
];

/// The byte that damages `corpus/tampered.pdf`'s newest catalog so the file repairs to the
/// older, unsigned one: (offset, value), the mutation `laminapdf-cos`'s `policy.rs`
/// (`signed_and_tampered_with_damaged_catalog_repair_to_one_page`) checks.
pub const TAMPERED_CATALOG_DAMAGE: (usize, u8) = (590, 73);

/// `bytes` (`corpus/tampered.pdf`) with [`TAMPERED_CATALOG_DAMAGE`] applied.
pub fn damage_newest_catalog(mut bytes: Vec<u8>) -> Vec<u8> {
    let (at, value) = TAMPERED_CATALOG_DAMAGE;
    bytes[at] = value;
    bytes
}

fn fixtures(root: &Path) -> Vec<(String, Vec<u8>, Category)> {
    let read = |rel: &str| std::fs::read(root.join("fixtures").join(rel)).unwrap();
    let mut out = Vec::new();
    for name in PLAIN_CORPUS {
        out.push((
            format!("corpus/{name}"),
            read(&format!("corpus/{name}")),
            Category::Plain,
        ));
    }
    for name in PLAIN_BUILT {
        out.push((
            format!("golden/{name}"),
            read(&format!("golden/{name}")),
            Category::Plain,
        ));
    }
    out.push((
        "corpus/hello-broken.pdf".into(),
        read("corpus/hello-broken.pdf"),
        Category::Repaired,
    ));
    for name in [
        "corpus/signed.pdf",
        "corpus/tampered.pdf",
        "signed/approval.pdf",
        "signed/locked.pdf",
        "signed/timestamp.pdf",
    ] {
        out.push((name.into(), read(name), Category::Signed));
    }
    for p in 1..=3 {
        let name = format!("signed/certified-p{p}.pdf");
        out.push((name.clone(), read(&name), Category::Certified));
    }
    // corpus/tampered.pdf with its newest catalog damaged too, so it repairs to the older,
    // unsigned catalog (laminapdf-cos's policy.rs checks the repair).
    let damaged = damage_newest_catalog(read("corpus/tampered.pdf"));
    out.push((
        "corpus/tampered.pdf+catalog-damaged".into(),
        damaged,
        Category::SignedRepaired,
    ));
    out.push(("corpus/enc.pdf".into(), read("corpus/enc.pdf"), Category::Encrypted));
    out.push((
        "encrypted/r6-aes-256-empty.pdf".into(),
        read("encrypted/r6-aes-256-empty.pdf"),
        Category::EncryptedOpen,
    ));
    out.push((
        "signed/signed-encrypted.pdf".into(),
        read("signed/signed-encrypted.pdf"),
        Category::SignedEncrypted,
    ));
    out
}

/// The outcome a case must have: saved in a mode, or refused with a code.
fn expected(
    category: Category,
    mode: SaveMode,
    invalidate: bool,
    remove: bool,
    rewrites: bool,
) -> Result<SaveMode, &'static str> {
    use Category as C;
    use SaveMode::{Auto, FullRewrite as Full, Incremental as Inc};
    const REFUSED: &str = "would-invalidate-signatures";
    if rewrites {
        // An op that needs a full rewrite (it encrypts the file): the same for an encrypted file,
        // which the new handler replaces, as for its plain counterpart; a signature must go.
        return match (category, mode) {
            (C::Encrypted, _) => Err("owner-password-required"),
            (C::Plain | C::Repaired | C::EncryptedOpen, Inc) => Err("requires-rewrite"),
            (C::Plain | C::Repaired | C::EncryptedOpen, _) => Ok(Full),
            (_, _) if !invalidate => Err(REFUSED),
            (_, Inc) => Err("requires-rewrite"),
            (_, _) => Ok(Full),
        };
    }
    match (category, mode) {
        (C::Plain, Auto | Inc) => Ok(Inc),
        (C::Plain, _) => Ok(Full),
        (C::Repaired, Inc) => Err("requires-rewrite"),
        (C::Repaired, _) => Ok(Full),
        (C::Signed, Auto | Inc) => Ok(Inc),
        (C::Signed, _) if invalidate => Ok(Full),
        (C::Signed, _) => Err(REFUSED),
        (C::Certified, _) if !invalidate => Err(REFUSED),
        (C::Certified, Auto | Inc) => Ok(Inc),
        (C::Certified, _) => Ok(Full),
        (C::SignedRepaired, _) if !invalidate => Err(REFUSED),
        (C::SignedRepaired, Inc) => Err("requires-rewrite"),
        (C::SignedRepaired, _) => Ok(Full),
        // The protection is kept, so an encrypted file saves like its plain counterpart.
        (C::Encrypted | C::EncryptedOpen, _) if !remove => expected(C::Plain, mode, invalidate, remove, rewrites),
        (C::SignedEncrypted, _) if !remove => expected(C::Signed, mode, invalidate, remove, rewrites),
        // The plan checks who may drop the protection before it picks a mode.
        (C::Encrypted, _) => Err("owner-password-required"),
        (C::SignedEncrypted, _) if !invalidate => Err(REFUSED),
        (C::EncryptedOpen | C::SignedEncrypted, Inc) => Err("requires-rewrite"),
        (C::EncryptedOpen | C::SignedEncrypted, _) => Ok(Full),
    }
}

/// `category`, or [`Category::Certified`] for a signed file whose op reshows a signed
/// signature's widget (rotating its page): that breaks the signature's appearance (ADR 0007
/// §11), so it saves only with the override.
fn with_widget_rule(doc: &Document, op: &Op, category: Category, remove: bool) -> Category {
    let reshows_signed = SavePlanner::new(doc)
        .unwrap()
        .would_violate(op)
        .iter()
        .any(|v| v.restriction == Restriction::SignedWidget);
    // A signed and encrypted file keeps its protection unless it is removed, and then saves
    // like a signed one.
    if reshows_signed && (category == Category::Signed || (category == Category::SignedEncrypted && !remove)) {
        Category::Certified
    } else {
        category
    }
}

/// The facts Lamina PDF compares after reopening: page count, rotations (degrees), the
/// [`INFO`] keys' values and each page's label, in that order (the other tools compare the same
/// ones; the labels only in the `setPageLabels` cases).
pub type Facts = (usize, Vec<u16>, Vec<Option<String>>, Vec<Option<String>>);

pub fn facts(doc: &laminapdf_model::Document) -> Facts {
    let pages = doc.pages().unwrap();
    let rotations = pages.iter().map(|p| p.rotate().unwrap().degrees()).collect();
    let info = doc.info().unwrap();
    let values = INFO
        .iter()
        .map(|(key, _)| info.as_ref().and_then(|i| i.text(key).unwrap()))
        .collect();
    let labels = doc.page_labels().unwrap();
    let labels = (0..pages.len()).map(|i| labels.label(i)).collect();
    (pages.len(), rotations, values, labels)
}

/// The labels `doc` should show after `op_name` once saved: the `setPageLabels` cases' own, else
/// the edited document's (the page ops keep each label with its page, and the save must keep
/// them there).
fn labels_after(doc: &laminapdf_model::Document, op_name: &str, pages: usize) -> Vec<Option<String>> {
    if op_name == "setPageLabels" {
        new_labels(pages)
    } else {
        facts(doc).3
    }
}

/// The labels the `setPageLabels` cases give a document of `pages` pages: `i` for the first
/// page, then `p. 1`, `p. 2`, … (I.10).
fn new_labels(pages: usize) -> Vec<Option<String>> {
    (0..pages)
        .map(|i| Some(if i == 0 { "i".to_owned() } else { format!("p. {i}") }))
        .collect()
}

/// The ops each fixture is saved with, in families: a title through the deprecated `setInfo`, a
/// rotation, the metadata ops (J.01–J.03, J.10), the XMP property op (J.04: the title, mirrored
/// in Info, and a custom property, [`CUSTOM`]), page labels (I.10) and the page ops (C.01, C.03,
/// C.04, C.08, C.13), duplicating included (C.03), pages copied in from another document
/// (C.02) or replacing the first page (C.16), from [`SOURCE`], merged in as a whole document
/// (C.06), the initial view (I.06, I.11), page boxes set (C.09) and cropped (C.11), and pages
/// resized (C.10) and turned to landscape by swapping their paper's sides (C.12), the first
/// object of the first page that can move moved (B.02, B.12), a run of its text rewritten
/// (A.02) or coloured (A.04), a shape added to the first page as content (B.05), and a file attached as the
/// document's associated file (J.05, M.09).
///
/// `tests/roundtrip_suite.rs` runs each family as a test of its own, so each stays a few seconds
/// long and nextest's per-test timeout (`.config/nextest.toml`) still catches a hang in any one
/// of them; [`run`] runs every family in turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpFamily {
    /// Pages inserted, deleted, duplicated, moved and reversed (C.01, C.03, C.04, C.13).
    PageOrder,
    /// Pages turned, one or several, and page labels (C.08, I.10).
    RotationAndLabels,
    /// Pages from another document: inserted, replacing a page, merged (C.02, C.16, C.06).
    Import,
    /// Info and the metadata ops (J.01–J.03, J.10).
    Metadata,
    /// An XMP property set (J.04).
    Xmp,
    /// The initial view (I.06, I.11).
    InitialView,
    /// Page boxes set and pages cropped (C.09, C.11).
    PageBoxes,
    /// Pages resized and turned to landscape (C.10, C.12).
    PageSize,
    /// An object moved, a run of text rewritten or coloured and a shape added (B.02, B.12, A.02, A.04, B.05).
    Content,
    /// Text, a watermark, a background, a header and footer and Bates numbers added (A.01, B.10,
    /// C.14): split from [`OpFamily::Content`] so each test stays well under nextest's timeout on
    /// the slowest runners.
    PageMarks,
    /// A file attached, as the document's associated file (J.05, M.09).
    Attachments,
    /// A file protected with a password and permissions (G.01–G.04).
    Encryption,
    /// Everything hidden sanitised away (G.08–G.10): a full rewrite that keeps an encrypted
    /// file's protection.
    Sanitise,
}

impl OpFamily {
    /// Every family, in the order [`run`] runs them.
    pub const ALL: [Self; 13] = [
        Self::PageOrder,
        Self::RotationAndLabels,
        Self::Import,
        Self::Metadata,
        Self::Xmp,
        Self::InitialView,
        Self::PageBoxes,
        Self::PageSize,
        Self::Content,
        Self::PageMarks,
        Self::Attachments,
        Self::Encryption,
        Self::Sanitise,
    ];

    /// The family's ops, by their wire names.
    pub const fn ops(self) -> &'static [&'static str] {
        match self {
            Self::PageOrder => &[
                "insertBlankPages",
                "deletePages",
                "duplicatePages",
                "movePages",
                "reversePages",
            ],
            Self::RotationAndLabels => &["rotatePage", "rotatePages", "setPageLabels"],
            Self::Import => &["insertPagesFrom", "replacePages", "mergeDocuments"],
            Self::Metadata => &["setInfo", "setMetadata", "removeMetadata"],
            Self::Xmp => &["setXmpProperty"],
            Self::InitialView => &["setInitialView"],
            Self::PageBoxes => &["setPageBoxes", "cropPages"],
            Self::PageSize => &["resizePages", "setOrientation"],
            Self::Content => &[
                "editContent",
                "editText",
                "setTextStyle",
                "addContentObject",
                "updateContentObject",
                "deleteContentObject",
            ],
            Self::PageMarks => &[
                "addText",
                "addWatermark",
                "addBackground",
                "setHeaderFooter",
                "applyBates",
            ],
            Self::Attachments => &["attachFile"],
            Self::Encryption => &["setEncryption"],
            Self::Sanitise => &["sanitise"],
        }
    }
}

/// The password the `setEncryption` cases open their outputs with.
const OPEN_PASSWORD: &str = "open-pw";

/// The source document the import cases copy their page from: one upright page.
const SOURCE: &str = "fixtures/corpus/hello.pdf";

/// What the `setInitialView` cases write: open on the last page at its width, with the
/// thumbnails panel, two pages side by side (PDF 1.5, so older files' `/Version` rises) and the title in
/// the window. The tools check the page mode by its PDF name.
const INITIAL_MODE: PageMode = PageMode::Thumbnails;
const INITIAL_LAYOUT: PageLayout = PageLayout::TwoPageLeft;

/// The custom XMP property the `setXmpProperty` cases add: namespace and name.
const CUSTOM: (&str, &str) = ("http://example.com/roundtrip/", "batch");

/// The save-time date the metadata cases stamp (J.02).
const STAMP: &str = "D:20261110093000Z";

/// The op `name`, or `None` for a deletion, a reversal or a move on a one-page file (a document
/// keeps a page, and one page reversed or moved is no change).
fn op(doc: &Document, name: &str, rotation: Rotation, source: SourceId) -> Option<Op> {
    let [title, author, subject, keywords] = INFO.map(|(_, value)| Some(value));
    let ids: Vec<PageId> = doc.pages().unwrap().iter().map(|p| p.id().clone()).collect();
    Some(match name {
        "setEncryption" => laminapdf_ops::SetEncryption::new(OPEN_PASSWORD, "owner-pw").into(),
        "sanitise" => laminapdf_ops::Sanitise::all().into(),
        "setInfo" => SetInfo::patch(
            InfoPatch::new()
                .title(title)
                .author(author)
                .subject(subject)
                .keywords(keywords),
        )
        .into(),
        "setMetadata" => SetMetadata::new(
            MetadataPatch::new()
                .title(title)
                .authors(&[INFO[1].1])
                .subject(subject)
                .keywords(keywords)
                .creator(Some("lamina round trip"))
                .created(Some("D:20260101120000+01'00'".parse().unwrap())),
            None,
        )
        .into(),
        "setXmpProperty" => SetXmpProperty::new(
            "http://purl.org/dc/elements/1.1/",
            "dc",
            "title",
            XmpValue::Text(INFO[0].1.to_owned()),
        )
        .into(),
        "removeMetadata" => RemoveMetadata::new(vec![
            MetadataKey::Title,
            MetadataKey::Authors,
            MetadataKey::Subject,
            MetadataKey::Keywords,
        ])
        .into(),
        "insertBlankPages" => InsertBlankPages::new(PagePosition::End, 1, PageSize::LETTER)
            .with_rotate(rotation)
            .into(),
        "deletePages" if ids.len() > 1 => DeletePages::new(ids.last().cloned().into_iter().collect()).into(),
        "deletePages" => return None,
        "reversePages" if ids.len() > 1 => ReversePages::new(ids).into(),
        "reversePages" => return None,
        "movePages" if ids.len() > 1 => {
            MovePages::new(ids.last().cloned().into_iter().collect(), PagePosition::Start).into()
        }
        "movePages" => return None,
        "rotatePages" => RotatePages::turn(ids, rotation).into(),
        "setPageBoxes" => {
            // A trim box 1 point inside the first page's media box: every fixture's page has room.
            let first = ids.first().cloned()?;
            let media = doc.pages().unwrap().by_id(&first)?.media_box().ok()??;
            let trim = UserSpaceRect::from_corners(media.x0 + 1.0, media.y0 + 1.0, media.x1 - 1.0, media.y1 - 1.0);
            SetPageBoxes::new(vec![first], PageBoxes::default().with_trim(Some(trim))).into()
        }
        "resizePages" => ResizePages::scale(ids, PageSize::A4).into(),
        "setOrientation" => SetOrientation::new(ids, PageOrientation::Landscape, OrientationMethod::SwapBox).into(),
        "cropPages" => CropPages::new(ids, CropMargins::new(1.0, 2.0, 3.0, 4.0)).into(),
        "duplicatePages" => DuplicatePages::new(ids.first().cloned().into_iter().collect(), PagePosition::End).into(),
        "mergeDocuments" => {
            MergeDocuments::new(vec![MergeSource::new(source).with_title("Merged")], PagePosition::End).into()
        }
        "insertPagesFrom" | "replacePages" => {
            let from = doc.source_document(&source).unwrap().pages().unwrap();
            let page = vec![from.get(0)?.id().clone()];
            if name == "insertPagesFrom" {
                InsertPagesFrom::new(source, page, PagePosition::End).into()
            } else {
                ReplacePages::new(vec![ids.first().cloned()?], source, page).into()
            }
        }
        "setPageLabels" => {
            let pages = doc.pages().unwrap();
            let mut ranges = vec![PageLabelRange::new(
                pages.get(0).unwrap().id().clone(),
                Some(LabelStyle::LowerRoman),
            )];
            if let Some(second) = pages.get(1) {
                ranges.push(PageLabelRange::new(second.id().clone(), Some(LabelStyle::Decimal)).with_prefix("p. "));
            }
            SetPageLabels::new(ranges).into()
        }
        "setInitialView" => SetInitialView::default()
            .with_open(Some(OpenAt::new(ids.last().cloned()?, OpenZoom::FitWidth)))
            .with_page_mode(Some(INITIAL_MODE))
            .with_page_layout(Some(INITIAL_LAYOUT))
            .with_preferences(WindowPreferencesPatch::default().with_display_doc_title(true))
            .into(),
        "editContent" => move_first_object(doc)?,
        "attachFile" => attach_op(),
        "editText" => reverse_first_run(doc)?,
        "setTextStyle" => colour_first_run(doc)?,
        "addContentObject" | "updateContentObject" | "deleteContentObject" | "addText" => {
            added(doc)?.into_iter().next()?
        }
        "addWatermark" | "addBackground" | "setHeaderFooter" | "applyBates" => page_mark(doc, name)?,
        _ => RotatePage::new(ids.first().cloned()?, rotation).into(),
    })
}

/// Moves the first page's first object that can move 10 points right and down, or `None` when
/// none can.
fn move_first_object(doc: &Document) -> Option<Op> {
    use laminapdf_content::{ContentOps, ContentOwner, interpret_page};
    use laminapdf_model::Matrix;
    use laminapdf_ops::{ContentEdit, EditContent, ObjectRef};

    let pages = doc.pages().ok()?;
    let page = pages.get(0)?;
    let mut ir = ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())).ok()?;
    interpret_page(doc, &page, &mut ir.recorder(page.frame().ok()?)).ok()?;
    let object = ir
        .objects()
        .iter()
        .find(|o| o.bounds().is_some() && ir.edit_refusal(o.id()).is_none())?;
    let edit = ContentEdit::Transform {
        object: ObjectRef::from(&ir.reference(object.id())?),
        matrix: Matrix::translate(10.0, 10.0),
    };
    Some(EditContent::new(page.id().clone(), vec![edit]).into())
}

/// Gives `doc`'s session the bytes the cases name: the attached file and the photo, wordmark and
/// font the content cases place. Adding bytes to a session changes nothing to save.
fn add_case_blobs(doc: &mut Document, root: &Path) {
    doc.add_blob(ATTACHED.to_vec());
    for path in [PHOTO, WORDMARK, TEXT_FONT].into_iter().chain(TEXT_FALLBACKS) {
        doc.add_blob(std::fs::read(root.join(path)).unwrap());
    }
}

/// The photo and the page of another PDF the `addContentObject` cases place (B.09), whose bytes
/// every case's session holds.
const PHOTO: &str = "fixtures/images/photo-rgb.jpg";
const WORDMARK: &str = "fixtures/content/add/logo.pdf";
/// The font the `addText` cases set their text in, embedded as a subset (A.01, A.12).
const TEXT_FONT: &str = "fixtures/fonts/NotoSans-Regular.ttf";
/// The fonts after it, one per script of [`TEXT_LINES`] after the first: Arabic, Hebrew,
/// Devanagari and Chinese.
const TEXT_FALLBACKS: [&str; 4] = [
    "fixtures/fonts/NotoSansArabic-Regular.ttf",
    "fixtures/fonts/NotoSansHebrew-Regular.ttf",
    "fixtures/fonts/NotoSansDevanagari-Regular.ttf",
    "fixtures/fonts/NotoSansSC-Regular.otf",
];
/// What the text says, a line in each of five scripts (A.01, A.12): pdf.js reads each back,
/// exactly once, from every case's output. None is a phrase a fixture already has (the multiscript
/// fixture has the greetings, so these put the same words in the other order), or the count would be more than one.
pub const TEXT_LINES: [&str; 5] = [
    "Roundtrip text über",
    "بالعالم مرحبا",
    "עולם שלום",
    "दुनिया नमस्ते",
    "世界你好",
];

/// The page marks the `addWatermark`, `addBackground`, `setHeaderFooter` and `applyBates` cases
/// put on the first page (B.10, C.14): the mark's ID, and the phrase pdf.js reads back from the
/// page once, exactly. None is a phrase a fixture has.
pub const PAGE_MARKS: [(&str, &str, &str); 4] = [
    ("addWatermark", "roundtrip-watermark", "ROUNDTRIP WATERMARK"),
    ("addBackground", "roundtrip-background", "ROUNDTRIP BACKGROUND"),
    ("setHeaderFooter", "roundtrip-folio", "Roundtrip folio 1 of"),
    ("applyBates", "roundtrip-bates", "RTB-000041"),
];

/// The page mark `name` puts on `doc`'s first page.
fn page_mark(doc: &Document, name: &str) -> Option<Op> {
    use laminapdf_ops::{AddBackground, AddWatermark, ApplyBates, ContentId, MarkContent, SetHeaderFooter, Slot};

    let page = doc.pages().ok()?.get(0)?.id().clone();
    let (_, id, phrase) = PAGE_MARKS.iter().find(|(op, _, _)| *op == name)?;
    let id = ContentId::new(*id)?;
    let modified: laminapdf_model::PdfDate = "D:20261118120000Z".parse().ok()?;
    let text = |t: &str| MarkContent::Text {
        text: t.to_owned(),
        fonts: Vec::new(),
        size: 24.0,
        color: None,
    };
    Some(match name {
        "addWatermark" => AddWatermark::new(id, vec![page], text(phrase), modified)
            .with_angle(30.0)
            .hideable()
            .into(),
        "addBackground" => AddBackground::new(id, vec![page], text(phrase), modified).into(),
        "setHeaderFooter" => {
            let mut slots: [Option<String>; 6] = Default::default();
            slots[4] = Some("Roundtrip folio {page} of {pages}".to_owned());
            SetHeaderFooter::new(id, vec![page], slots, modified).into()
        }
        _ => ApplyBates::new(id, vec![page], 41, Slot::BottomRight, modified)
            .with_text("RTB-", 6, "")
            .into(),
    })
}

/// An added object as the tools find it: its ID, its form's `/BBox` and, when PDFium can be
/// held to one, the size in points it measures the form at.
type Added = (&'static str, [f64; 4], Option<[f64; 2]>);

/// What the `addContentObject` cases add to the first page (B.04, B.05, B.09): each one's ID, its
/// form's `/BBox`, which pdf.js reports, and, for PDFium, the size in points it measures the form
/// at: the band's box, and the photo's placed square. The wordmark's size is what its page's
/// own content covers, which PDFium measures by glyph boxes Lamina PDF doesn't compute.
const ADDED: [Added; 4] = [
    // The band's rectangle, grown by its stroke's width.
    ("roundtrip-band", [9.0, 9.0, 91.0, 31.0], Some([82.0, 22.0])),
    ("roundtrip-photo", [0.0, 0.0, 1.0, 1.0], Some([40.0, 30.0])),
    ("roundtrip-wordmark", [0.0, 0.0, 1.0, 1.0], None),
    // The text's box, 100 by 20 points; PDFium measures it by its glyph boxes.
    ("roundtrip-text", [0.0, 0.0, 100.0, 20.0], None),
];

/// The photo's new size after the `updateContentObject` cases, in points.
const PHOTO_UPDATED: [f64; 2] = [60.0, 45.0];

/// What the `updateContentObject` and `deleteContentObject` cases do after adding: move the
/// photo, make it bigger and fade it (B.02, B.04), or delete the wordmark (B.01).
fn after_added(doc: &Document, op_name: &str) -> Option<Op> {
    use laminapdf_model::Matrix;
    use laminapdf_ops::{ContentId, DeleteContentObject, Opacity, UpdateContentObject};

    let page = doc.pages().ok()?.get(0)?.id().clone();
    let modified: laminapdf_model::PdfDate = "D:20261118130000Z".parse().ok()?;
    match op_name {
        "updateContentObject" => Some(
            UpdateContentObject::new(ContentId::new("roundtrip-photo")?, page, modified)
                .with_matrix(Matrix::new([PHOTO_UPDATED[0], 0.0, 0.0, PHOTO_UPDATED[1], 100.0, 10.0]))
                .with_opacity(Opacity::new(0.7)?)
                .into(),
        ),
        "deleteContentObject" => Some(DeleteContentObject::new(ContentId::new("roundtrip-wordmark")?, page).into()),
        _ => None,
    }
}

/// What a case of `op_name` leaves on the first page: [`ADDED`], changed as [`after_added`] says.
fn added_after(op_name: &str) -> Vec<Added> {
    ADDED
        .into_iter()
        .filter(|(id, _, _)| !(op_name == "deleteContentObject" && *id == "roundtrip-wordmark"))
        .map(|(id, bbox, size)| match (op_name, id) {
            ("updateContentObject", "roundtrip-photo") => (id, bbox, Some(PHOTO_UPDATED)),
            _ => (id, bbox, size),
        })
        .collect()
}

/// Whether `op_name` is one of the cases that add content (B.01, B.02, B.04, B.05, B.09).
fn adds_content(op_name: &str) -> bool {
    matches!(
        op_name,
        "addContentObject" | "updateContentObject" | "deleteContentObject" | "addText"
    )
}

/// A translucent filled and stroked band across the top of the first page (B.04, B.05), the
/// photo and the wordmark beside it (B.09), each as content in front of the page.
fn added(doc: &Document) -> Option<Vec<Op>> {
    use laminapdf_model::{Matrix, Pt, RectPt};
    use laminapdf_ops::{
        AddContentObject, AddText, AnnotColor, AnnotFont, BlobId, ContentId, ContentObjectSpec, Opacity, PathSpec,
        Stroke, TextSpan,
    };

    let page = doc.pages().ok()?.get(0)?.id().clone();
    let root = laminapdf_test_fixtures::fixtures_dir().join("..");
    let blob = |path: &str| std::fs::read(root.join(path)).ok().map(|b| BlobId::of(&b));
    let band = ContentObjectSpec::Shape {
        path: PathSpec::Rect {
            rect: RectPt::new(Pt::new(10.0), Pt::new(10.0), Pt::new(90.0), Pt::new(30.0)),
            radius: 4.0,
        },
        fill: Some(AnnotColor::Rgb(1.0, 0.8, 0.2)),
        stroke: Some(Stroke::new(AnnotColor::Gray(0.2), 1.0)),
    };
    let photo = ContentObjectSpec::Image {
        blob: blob(PHOTO)?,
        crop: None,
    };
    let wordmark = ContentObjectSpec::Form {
        blob: blob(WORDMARK)?,
        page: 0,
    };
    let modified: laminapdf_model::PdfDate = "D:20261118120000Z".parse().ok()?;
    let at = |x: f64, w: f64, h: f64| Matrix::new([w, 0.0, 0.0, h, x, 10.0]);
    let [band_id, photo_id, wordmark_id, text_id] = ADDED.map(|(id, _, _)| ContentId::new(id));
    let fonts = [TEXT_FONT]
        .into_iter()
        .chain(TEXT_FALLBACKS)
        .map(|path| blob(path).map(AnnotFont::Font))
        .collect::<Option<Vec<_>>>()?;
    // The box shows the first line; the others are clipped to it, and still in the page's text.
    let text_box = RectPt::new(Pt::new(10.0), Pt::new(40.0), Pt::new(110.0), Pt::new(60.0));
    let lines = TextSpan::plain(TEXT_LINES.join("\n"));
    let text = AddText::new(text_id?, page.clone(), text_box, vec![lines], modified).with_fonts(fonts, 9.0);
    Some(vec![
        AddContentObject::new(band_id?, page.clone(), band, at(0.0, 1.0, 1.0), modified)
            .with_opacity(Opacity::new(0.8)?)
            .into(),
        AddContentObject::new(photo_id?, page.clone(), photo, at(100.0, 40.0, 30.0), modified).into(),
        AddContentObject::new(wordmark_id?, page, wordmark, at(150.0, 60.0, 30.0), modified).into(),
        text.into(),
    ])
}

/// Reverses the text of the first page's first run that can be edited and shows two or more
/// plain ASCII letters, digits or spaces: characters the run's font already draws, in another
/// order, so the edit needs no glyph the font lacks. `None` when no run qualifies.
fn reverse_first_run(doc: &Document) -> Option<Op> {
    use laminapdf_ops::EditText;

    let page = doc.pages().ok()?.get(0)?.id().clone();
    let runs = laminapdf_ops::text_runs(doc, &page).ok()?;
    let run = runs.iter().find(|r| {
        r.read_only.is_none()
            && r.text.chars().count() >= 2
            && u32::try_from(r.text.chars().count()).ok() == r.run.end.checked_sub(r.run.start)
            && r.text.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')
    })?;
    let text: String = run.text.chars().rev().collect();
    // Times may draw what the run's font lacks, though reversed text needs nothing it lacks.
    let fonts = vec![laminapdf_ops::AnnotFont::Standard(laminapdf_ops::StandardFamily::Times)];
    Some(EditText::new(page, run.run, text).with_fonts(fonts).into())
}

/// Restyles the first page's first run that can be edited and shows plain ASCII letters, digits
/// or spaces (which Times draws): its text and its place stay, so every reader must read the
/// same words, while the font (Times bold), size, colour, underline and baseline change. `None`
/// when no run qualifies.
fn colour_first_run(doc: &Document) -> Option<Op> {
    use laminapdf_ops::{AnnotColor, AnnotFont, Baseline, SetTextStyle, StandardFamily};

    let page = doc.pages().ok()?.get(0)?.id().clone();
    let runs = laminapdf_ops::text_runs(doc, &page).ok()?;
    let run = runs.iter().find(|r| {
        r.read_only.is_none() && !r.text.is_empty() && r.text.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')
    })?;
    let mut style = SetTextStyle::new(page, vec![run.run]);
    style.font = Some(AnnotFont::Standard(StandardFamily::Times));
    style.bold = Some(true);
    style.size = Some(run.font_size * 1.25);
    style.color = Some(AnnotColor::Rgb(0.8, 0.0, 0.0));
    style.underline = Some(true);
    style.baseline = Some(Baseline::Super);
    Some(style.into())
}

/// How a sanitising case saves: a full rewrite, which keeps an encrypted file's protection (so
/// only removing it is held to the owner check) and invalidates any signature.
fn sanitised(category: Category, mode: SaveMode, invalidate: bool, remove: bool) -> Result<SaveMode, &'static str> {
    use Category as C;
    use SaveMode::{FullRewrite as Full, Incremental as Inc};
    match (category, mode) {
        (C::Encrypted, _) if remove => Err("owner-password-required"),
        (C::Plain | C::Repaired | C::Encrypted | C::EncryptedOpen, Inc) => Err("requires-rewrite"),
        (C::Plain | C::Repaired | C::Encrypted | C::EncryptedOpen, _) => Ok(Full),
        (_, _) if !invalidate => Err("would-invalidate-signatures"),
        (_, Inc) => Err("requires-rewrite"),
        (_, _) => Ok(Full),
    }
}

/// How `op_name`'s case saves: [`sanitised`] for a sanitise, [`expected`] for the rest.
fn want(
    op_name: &str,
    category: Category,
    mode: SaveMode,
    (invalidate, remove): (bool, bool),
) -> Result<SaveMode, &'static str> {
    if op_name == "sanitise" {
        sanitised(category, mode, invalidate, remove)
    } else {
        expected(category, mode, invalidate, remove, op_name == "setEncryption")
    }
}

/// The ops a case applies: `op`, after the edit a removal removes, or with the custom XMP
/// property beside the title. A removal from a file with nothing to remove would change
/// nothing, so it follows the metadata edit, in the same transaction.
fn case_ops(doc: &Document, op_name: &str, op: Op, rotation: Rotation) -> Vec<Op> {
    match op_name {
        "addContentObject" | "updateContentObject" | "deleteContentObject" | "addText" => {
            let Some(mut ops) = added(doc) else {
                return vec![op];
            };
            ops.extend(after_added(doc, op_name));
            ops
        }
        "removeMetadata" => vec![self::op(doc, "setMetadata", rotation, SourceId::of(&[])).unwrap(), op],
        "setXmpProperty" => vec![
            op,
            SetXmpProperty::new(CUSTOM.0, "rt", CUSTOM.1, XmpValue::Integer(7)).into(),
        ],
        _ => vec![op],
    }
}

/// What is wrong with the custom XMP property a `setXmpProperty` case added, as reopened.
fn custom_property_problem(id: &str, reopened: &laminapdf_model::Document) -> Option<String> {
    let custom = reopened
        .xmp()
        .unwrap()
        .packet()
        .and_then(|p| p.property(CUSTOM.0, CUSTOM.1).cloned());
    (custom != Some(RdfValue::Text("7".to_owned())))
        .then(|| format!("{id}: the custom XMP property reads back as {custom:?}"))
}

/// The facts after `op` (page count, rotations in degrees, the [`INFO`] keys' values), from
/// those before it.
fn after_op(op: &Op, rotation: Rotation, pages: &mut usize, rotations: &mut Vec<u16>, info: &mut Vec<Option<String>>) {
    match op {
        Op::SetInfo(_) | Op::SetMetadata(_) => {
            *info = INFO.iter().map(|(_, v)| Some((*v).to_owned())).collect();
        }
        Op::SetXmpProperty(_) => info[0] = Some(INFO[0].1.to_owned()),
        Op::RemoveMetadata(_) | Op::Sanitise(_) => *info = vec![None; INFO.len()],
        Op::RotatePage(_) => {
            if let Some(first) = rotations.first_mut() {
                *first = rotation.degrees();
            }
        }
        Op::InsertBlankPages(_) => {
            *pages += 1;
            rotations.push(rotation.degrees());
        }
        Op::DeletePages(_) => {
            *pages -= 1;
            rotations.pop();
        }
        Op::ReversePages(_) => rotations.reverse(),
        Op::MovePages(_) => rotations.rotate_right(1),
        Op::InsertPagesFrom(_) | Op::MergeDocuments(_) => {
            *pages += 1;
            rotations.push(0);
        }
        Op::ReplacePages(_) => {
            if let Some(first) = rotations.first_mut() {
                *first = 0;
            }
        }
        Op::DuplicatePages(_) => {
            *pages += 1;
            if let Some(&first) = rotations.first() {
                rotations.push(first);
            }
        }
        Op::RotatePages(_) => {
            for r in rotations.iter_mut() {
                *r = (*r + rotation.degrees()) % 360;
            }
        }
        _ => {}
    }
}

/// Whether `doc` opens as the `setInitialView` cases ask: on the last page, with the panel,
/// layout and title preference they set.
fn opens_as_set(doc: &laminapdf_model::Document) -> bool {
    let view = doc.initial_view().unwrap();
    let last = doc.pages().unwrap().len().checked_sub(1);
    matches!(&view.open, OpenAction::Destination(dest) if dest.page_index == last)
        && view.page_mode == Some(INITIAL_MODE)
        && view.page_layout == Some(INITIAL_LAYOUT)
        && view.preferences.display_doc_title
}

/// The Info and XMP keys a metadata case's ops write: `setMetadata`'s patch, the same patch and
/// the removal for `removeMetadata` (`case_ops` sets before it removes), the title for
/// `setXmpProperty`.
fn written_keys(op_name: &str) -> &'static [MetadataKey] {
    use MetadataKey::{Authors, Created, Creator, Keywords, Subject, Title};
    match op_name {
        "setMetadata" | "removeMetadata" => &[Title, Authors, Subject, Keywords, Creator, Created],
        "setXmpProperty" => &[Title],
        _ => &[],
    }
}

/// What a reopened output got wrong beyond the facts every case compares: an encryption a
/// decrypting save left behind, Info and XMP out of step after a metadata op (on keys that
/// agreed in the source, `disagreed` listing those that didn't), the custom XMP
/// property, or the initial view a `setInitialView` case wrote.
fn reopened_failures(
    id: &str,
    op_name: &str,
    (remove, metadata_op): (bool, bool),
    disagreed: &[MetadataKey],
    reopened: &laminapdf_model::Document,
) -> Vec<String> {
    let mut failures = Vec::new();
    if remove && (reopened.is_encrypted() || reopened.trailer().contains_key("Encrypt")) {
        failures.push(format!("{id}: removing the encryption left /Encrypt"));
    }
    if metadata_op {
        let meta = read_metadata(reopened).unwrap();
        // Only keys the case's ops left alone may keep the source's disagreement.
        let written = written_keys(op_name);
        let new: Vec<_> = meta
            .disagreements
            .iter()
            .filter(|k| written.contains(k) || !disagreed.contains(k))
            .collect();
        if !new.is_empty() {
            failures.push(format!("{id}: Info and XMP disagree on {new:?}"));
        }
    }
    if op_name == "setXmpProperty" {
        failures.extend(custom_property_problem(id, reopened));
    }
    if adds_content(op_name) {
        let first = reopened.pages().ok().and_then(|p| p.get(0).map(|p| p.id().clone()));
        let found: Vec<String> = first
            .and_then(|p| laminapdf_ops::added_objects(reopened, &p).ok())
            .unwrap_or_default()
            .iter()
            .map(|o| o.id.to_string())
            .collect();
        let want: Vec<String> = added_after(op_name)
            .iter()
            .map(|(name, _, _)| (*name).to_owned())
            .collect();
        if found != want {
            failures.push(format!("{id}: lamina found {found:?} added after reopening"));
        }
    }
    if let Some((_, mark, _)) = PAGE_MARKS.iter().find(|(op, _, _)| *op == op_name) {
        let first = reopened.pages().ok().and_then(|p| p.get(0).map(|p| p.id().clone()));
        let found: Vec<String> = first
            .and_then(|p| laminapdf_ops::page_marks(reopened, &p).ok())
            .unwrap_or_default()
            .iter()
            .map(|m| m.id.to_string())
            .collect();
        if found != [*mark] {
            failures.push(format!("{id}: lamina found the page marks {found:?} after reopening"));
        }
    }
    if op_name == "attachFile" {
        failures.extend(attached_problem(id, reopened));
    }
    if op_name == "setInitialView" && !opens_as_set(reopened) {
        failures.push(format!(
            "{id}: lamina reopened the initial view as {:?}",
            reopened.initial_view()
        ));
    }
    failures
}

/// What a run produced.
#[derive(Debug, Default)]
pub struct Suite {
    /// Every saved output: its file name and bytes.
    pub outputs: Vec<(String, Vec<u8>)>,
    /// One entry per output: what the other tools must see.
    pub manifest: Vec<Value>,
    /// Every case whose outcome or reopened facts were wrong.
    pub failures: Vec<String>,
    /// Cases saved and reopened.
    pub saved: usize,
    /// Cases refused as expected.
    pub refused: usize,
    /// The op grid's cases saved and reopened, by op.
    pub saved_by_op: BTreeMap<&'static str, usize>,
}

/// Runs every case over the fixtures under `root` (the repository root).
pub fn run(root: &Path) -> Suite {
    let mut suite = Suite::default();
    for family in OpFamily::ALL {
        op_cases(root, family, &mut suite);
    }
    for other in OtherCases::ALL {
        other.run(root, &mut suite);
    }
    suite
}

/// The signature and encryption overrides an op's cases run under (`invalidate`, `remove`): every
/// pair, except that setting a new handler replaces the one a file has, so removing it means nothing.
fn overrides(op_name: &str) -> &'static [(bool, bool)] {
    if op_name == "setEncryption" {
        &[(false, false), (true, false)]
    } else {
        &[(false, false), (true, false), (false, true), (true, true)]
    }
}

/// The options a case saves with: its mode and overrides (`invalidate`, `remove`), a fixed entropy
/// seed for the cases that encrypt, and the stamp date for the metadata cases.
fn case_options(mode: SaveMode, (invalidate, remove): (bool, bool), metadata_op: bool) -> SaveOptions {
    let options = SaveOptions::new()
        .with_mode(mode)
        .with_invalidate_signatures(invalidate)
        .with_remove_encryption(remove)
        .with_entropy_seed([9; 32]);
    if metadata_op {
        options.with_metadata_date(STAMP.parse().unwrap())
    } else {
        options
    }
}

/// A saved output opened again, with the password it was written under: the one `setEncryption`
/// set, for its cases.
fn reopen_output(op_name: &str, output: &[u8]) -> (Option<&'static str>, laminapdf_model::Document) {
    let password = (op_name == "setEncryption").then_some(OPEN_PASSWORD);
    let options = password.map_or_else(OpenOptions::default, |p| OpenOptions::default().with_password(p));
    (
        password,
        laminapdf_model::Document::open(output.to_vec(), options).unwrap(),
    )
}

/// A case's ID: the fixture, the op, the mode and the overrides.
fn case_id(name: &str, op_name: &str, mode: SaveMode, (invalidate, remove): (bool, bool)) -> String {
    format!(
        "{}-{op_name}-{mode:?}{}{}",
        name.replace(['/', '+'], "_").trim_end_matches(".pdf"),
        if invalidate { "-invalidate" } else { "" },
        if remove { "-decrypt" } else { "" }
    )
    .to_lowercase()
}

/// A case refused before any save (a change of protection without the right): counted, and a
/// failure unless `want` is that refusal.
fn refused_on_apply(suite: &mut Suite, id: &str, code: &str, want: Result<SaveMode, &str>) {
    if want != Err(code) {
        suite
            .failures
            .push(format!("{id}: lamina applied Err({code:?}), expected {want:?}"));
    }
    suite.refused += 1;
}

/// Every fixture × `family`'s ops × mode × overrides, into `suite`.
pub fn op_cases(root: &Path, family: OpFamily, suite: &mut Suite) {
    let source_bytes = std::fs::read(root.join(SOURCE)).unwrap();
    for (index, (name, bytes, category)) in fixtures(root).into_iter().enumerate() {
        // The AES-256 fixture is there for the decrypt path, which any family exercises the same
        // way; every open of it runs the R6 hash, so one family carries it, or the slower
        // families pass nextest's per-test timeout on the slowest runners.
        if category == Category::EncryptedOpen && family != OpFamily::Metadata {
            continue;
        }
        let rotation = ROTATIONS[index % ROTATIONS.len()];
        for &op_name in family.ops() {
            for mode in [SaveMode::Auto, SaveMode::Incremental, SaveMode::FullRewrite] {
                for &(invalidate, remove) in overrides(op_name) {
                    let id = case_id(&name, op_name, mode, (invalidate, remove));
                    let mut doc = Document::open(bytes.clone(), OpenOptions::default())
                        .unwrap()
                        .with_appearances(laminapdf_build::AnnotationAppearances);
                    // Adding a source or a blob changes nothing to save.
                    let source = doc.add_source(source_bytes.clone(), None).unwrap();
                    add_case_blobs(&mut doc, root);
                    let (mut pages, mut rotations, mut info, _) = facts(&doc);
                    let Some(op) = op(&doc, op_name, rotation, source) else {
                        continue;
                    };
                    let category = with_widget_rule(&doc, &op, category, remove);
                    let metadata_op = matches!(op, Op::SetMetadata(_) | Op::RemoveMetadata(_) | Op::SetXmpProperty(_));
                    // A fixture whose Info and XMP already disagree keeps those keys' disagreement.
                    let disagreed = read_metadata(&doc).map(|m| m.disagreements).unwrap_or_default();
                    after_op(&op, rotation, &mut pages, &mut rotations, &mut info);
                    let ops = case_ops(&doc, op_name, op, rotation);
                    let want = want(op_name, category, mode, (invalidate, remove));
                    if let Err(e) = doc.apply_all(Origin::Local, ops) {
                        refused_on_apply(suite, &id, e.code(), want);
                        continue;
                    }
                    let labels = labels_after(&doc, op_name, pages);
                    let options = case_options(mode, (invalidate, remove), metadata_op);
                    let mut output = Vec::new();
                    let result = doc.save(&mut output, &options);
                    let got = result.as_ref().map(SaveReport::mode).map_err(SaveError::code);
                    if got != want {
                        suite
                            .failures
                            .push(format!("{id}: lamina saved {got:?}, expected {want:?}"));
                        continue;
                    }
                    let Ok(report) = result else {
                        suite.refused += 1;
                        continue;
                    };
                    suite.saved += 1;
                    *suite.saved_by_op.entry(op_name).or_default() += 1;
                    let (password, reopened) = reopen_output(op_name, &output);
                    let again = facts(&reopened);
                    suite.failures.extend(reopened_failures(
                        &id,
                        op_name,
                        (remove, metadata_op),
                        &disagreed,
                        &reopened,
                    ));
                    if again != (pages, rotations.clone(), info.clone(), labels.clone()) || reopened.was_repaired() {
                        suite.failures.push(format!(
                            "{id}: lamina reopened {again:?} (repaired {}), expected {:?}",
                            reopened.was_repaired(),
                            (pages, &rotations, &info, &labels)
                        ));
                    }
                    let file = format!("{id}.pdf");

                    suite.manifest.push(json!({
                        "file": &file,
                        "source": name,
                        "mode": format!("{:?}", report.mode()),
                        "pages": pages,
                        "rotations": rotations,
                        "title": info[0],
                        // The other three keys the Info and metadata cases write (J.01, J.10),
                        // compared by the tools only there: elsewhere they are the fixture's own
                        // values, which the tools read in their own ways (PDFium reads an empty
                        // `/Keywords` as none).
                        "info": matches!(op_name, "setInfo" | "setMetadata" | "removeMetadata").then(|| json!({
                            "Author": info[1],
                            "Subject": info[2],
                            "Keywords": info[3],
                        })),
                        // Each page's label, compared by the tools only in the setPageLabels cases.
                        "labels": (op_name == "setPageLabels").then(|| labels.clone()),
                        // What the addContentObject cases add, drawn on the first page: each form's box and size.
                        "added": adds_content(op_name).then(|| {
                            added_after(op_name)
                                .iter()
                                .map(|(_, bbox, size)| json!({ "bbox": bbox, "size": size }))
                                .collect::<Vec<_>>()
                        }),
                        "encrypted": reopened.is_encrypted(),
                        // The password the tools open the output with (the setEncryption cases).
                        "password": password,
                        // PDFium reads no `/Title` from a direct `/Info` dictionary.
                        "direct_info": matches!(reopened.trailer().get("Info"), Some(laminapdf_cos::Object::Dict(_))),
                        "invalidated": report.invalidated().len(),
                        // The setInitialView cases' open page (0-based), page mode and layout,
                        // by their PDF names; null elsewhere, where the fixture keeps its own.
                        "initial_view": (op_name == "setInitialView").then(|| json!({
                            "open_page": pages - 1,
                            "page_mode": INITIAL_MODE.pdf_name(),
                            "page_layout": INITIAL_LAYOUT.pdf_name(),
                        })),
                        // The attachFile cases' /EmbeddedFiles tree, by key, name and SHA-256.
                        "attachments": (op_name == "attachFile").then(|| attachment_facts(&reopened)),
                        // The addText cases' five lines, which pdf.js reads back from the page once each.
                        "phrases": phrases(op_name),
                        "layers": layers(op_name),
                    }));
                    suite.outputs.push((file, output));
                }
            }
        }
    }
}

/// The layer pdf.js's layers panel lists, on, after `op_name`: the hideable watermark's.
fn layers(op_name: &str) -> Option<Vec<String>> {
    (op_name == "addWatermark").then(|| vec![format!("Watermark: {}", PAGE_MARKS[0].2)])
}

/// What pdf.js reads back from the page once, exactly, after `op_name`: the `addText` cases' five
/// lines, or a page mark's phrase.
fn phrases(op_name: &str) -> Option<BTreeMap<&'static str, u32>> {
    match op_name {
        "addText" => Some(TEXT_LINES.iter().map(|line| (*line, 1)).collect()),
        _ => PAGE_MARKS
            .iter()
            .find(|(op, _, _)| *op == op_name)
            .map(|(_, _, phrase)| BTreeMap::from([(*phrase, 1)])),
    }
}

/// The cases beyond one op on one fixture. `tests/roundtrip_suite.rs` runs each kind as a test
/// of its own; [`run`] runs them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherCases {
    /// Pages copied into an empty document ([`copies`]).
    Copies,
    /// Photos made into PDFs ([`images`]).
    Images,
    /// New documents from extracted and split pages ([`extracted`]).
    Extracted,
    /// Bookmarks and named destinations edited ([`outlines`]).
    Outlines,
    /// Links added, retargeted and deleted ([`links`]).
    Links,
    /// Marks added ([`marks`]).
    Marks,
    /// Marks flattened into the page ([`super::roundtrip_flatten::flattened`]).
    Flattened,
    /// Attachments added, renamed and deleted ([`super::roundtrip_attachments::attachment_edits`]).
    Attachments,
    /// A review's comment summary ([`super::roundtrip_summary::summarised`]).
    Summarised,
    /// Form fields filled ([`super::roundtrip_forms::filled`]), a scripted form's values,
    /// totals and hidden field ([`super::roundtrip_forms::scripted`]), and a form filled from
    /// XFDF and reset ([`super::roundtrip_forms::from_data`]), and a form flattened
    /// ([`super::roundtrip_forms::flattened`]).
    Forms,
    /// A review's comments imported from XFDF ([`super::roundtrip_import::imported`]).
    Imported,
    /// The sanitiser's fixtures sanitised ([`super::roundtrip_sanitise::sanitised`]).
    Sanitised,
}

impl OtherCases {
    /// Every kind, in the order [`run`] runs them.
    pub const ALL: [Self; 12] = [
        Self::Copies,
        Self::Images,
        Self::Extracted,
        Self::Outlines,
        Self::Links,
        Self::Marks,
        Self::Flattened,
        Self::Attachments,
        Self::Summarised,
        Self::Forms,
        Self::Imported,
        Self::Sanitised,
    ];

    /// Runs this kind's cases over the fixtures under `root`, into `suite`.
    pub fn run(self, root: &Path, suite: &mut Suite) {
        match self {
            Self::Copies => copies(root, suite),
            Self::Images => images(root, suite),
            Self::Extracted => extracted(root, suite),
            Self::Outlines => outlines(root, suite),
            Self::Links => links(root, suite),
            Self::Marks => marks(root, suite),
            Self::Flattened => super::roundtrip_flatten::flattened(root, suite),
            Self::Attachments => super::roundtrip_attachments::attachment_edits(root, suite),
            Self::Summarised => super::roundtrip_summary::summarised(root, suite),
            Self::Forms => {
                super::roundtrip_forms::filled(root, suite);
                super::roundtrip_forms::scripted(root, suite);
                super::roundtrip_forms::from_data(root, suite);
                super::roundtrip_forms::flattened(root, suite);
                super::roundtrip_forms::authored(root, suite);
                super::roundtrip_forms::authored_tagged(root, suite);
                super::roundtrip_forms::configured(root, suite);
                super::roundtrip_forms::authored_signatures(root, suite);
                super::roundtrip_forms::authored_behaviour(root, suite);
                super::roundtrip_forms::signed(root, suite);
                super::roundtrip_forms::certified(root, suite);
            }
            Self::Imported => super::roundtrip_import::imported(root, suite),
            Self::Sanitised => super::roundtrip_sanitise::sanitised(root, suite),
        }
    }
}

/// Each page's links as the tools list them, sorted: `["page", index]` for a destination in the
/// file, `["uri", address]` for a web address, `["other"]` for anything else.
pub fn link_facts(doc: &laminapdf_model::Document) -> Vec<Vec<Value>> {
    use laminapdf_model::LinkAction;
    let pages = doc.pages().unwrap();
    pages
        .iter()
        .map(|page| {
            let mut found: Vec<Value> = pages
                .links(&page)
                .unwrap()
                .into_iter()
                .map(|link| match link.action {
                    LinkAction::GoTo(dest) => match dest.page_index {
                        Some(i) => json!(["page", i]),
                        None => json!(["other"]),
                    },
                    LinkAction::Uri(uri) => json!(["uri", String::from_utf8_lossy(&uri)]),
                    _ => json!(["other"]),
                })
                .collect();
            found.sort_by_key(ToString::to_string);
            found
        })
        .collect()
}

/// The link cases (todo E3c, I.02, I.03 and A.09): on every plain fixture, a link on an area of
/// the first page to the last page, and a web link on a line of text; the page's first link, when
/// it has one, retargeted to a web address, and its second deleted, saved incrementally and as a
/// full rewrite. Lamina reopens each with the same links and pages; the tools compare the links
/// they read (`links`).
fn links(root: &Path, suite: &mut Suite) {
    use laminapdf_model::{AnnotSubtype, UserSpacePoint, UserSpaceRect};
    use laminapdf_ops::{AddLink, DeleteLink, DestinationView, ExplicitDestination, OutlineTarget, UpdateLink};
    let names = PLAIN_CORPUS
        .iter()
        .map(|n| format!("corpus/{n}"))
        .chain(PLAIN_BUILT.iter().map(|n| format!("golden/{n}")));
    for name in names {
        let bytes = std::fs::read(root.join("fixtures").join(&name)).unwrap();
        for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
            let id = format!("links-{}-{mode:?}", name.replace('/', "_").trim_end_matches(".pdf")).to_lowercase();
            let mut doc = Document::open(bytes.clone(), OpenOptions::default()).unwrap();
            let (pages, rotations, info, labels) = facts(&doc);
            let all = doc.pages().unwrap();
            let first = all.get(0).unwrap();
            let existing: Vec<_> = doc
                .annotations(&first)
                .unwrap()
                .into_iter()
                .filter(|a| a.subtype == AnnotSubtype::Link)
                .map(|a| a.id)
                .collect();
            let last = all.get(pages - 1).unwrap().id().clone();
            let first = first.id().clone();
            drop(all);
            let to_last = OutlineTarget::Destination(ExplicitDestination::new(last, DestinationView::Fit));
            let area = AddLink::new(
                first.clone(),
                UserSpaceRect::from_corners(36.0, 36.0, 120.0, 60.0),
                to_last,
            );
            let mut on_text = AddLink::new(
                first,
                UserSpaceRect::from_corners(36.0, 80.0, 200.0, 94.0),
                OutlineTarget::Uri("https://example.com/round-trip".into()),
            );
            on_text.quads = vec![[
                UserSpacePoint::new(36.0, 94.0),
                UserSpacePoint::new(200.0, 94.0),
                UserSpacePoint::new(36.0, 80.0),
                UserSpacePoint::new(200.0, 80.0),
            ]];
            on_text.contents = Some("Round trip".into());
            let mut ops = vec![Op::from(area), Op::from(on_text)];
            if let Some(link) = existing.first() {
                let mut retarget = UpdateLink::new(link.clone());
                retarget.target = Some(OutlineTarget::Uri("https://example.com/retargeted".into()));
                ops.push(retarget.into());
            }
            if let Some(link) = existing.get(1) {
                ops.push(DeleteLink::new(link.clone()).into());
            }
            doc.apply_all(Origin::Local, ops).unwrap();
            let links = link_facts(&doc);
            let mut output = Vec::new();
            let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
            suite.saved += 1;
            let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
            if link_facts(&reopened) != links
                || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels.clone())
                || reopened.was_repaired()
            {
                suite.failures.push(format!(
                    "{id}: lamina reopened links {:?} (repaired {}), expected {links:?}",
                    link_facts(&reopened),
                    reopened.was_repaired()
                ));
            }
            let file = format!("{id}.pdf");
            suite.manifest.push(json!({
                "file": &file,
                "source": name,
                "mode": format!("{:?}", report.mode()),
                "pages": pages,
                "rotations": rotations,
                "title": info[0],
                "info": null,
                "encrypted": false,
                "direct_info": matches!(reopened.trailer().get("Info"), Some(laminapdf_cos::Object::Dict(_))),
                "invalidated": 0,
                "links": links,
            }));
            suite.outputs.push((file, output));
        }
    }
}

/// The outline as the tools list it: `[depth, title, page]` per item in document order, the
/// depth from 0, the page `null` when the item goes to no page of the file.
pub fn outline_facts(doc: &laminapdf_model::Document) -> Vec<Value> {
    let outline = doc.outline().unwrap();
    outline
        .iter()
        .map(|item| {
            let page = item.target().unwrap().and_then(|d| d.page_index);
            json!([item.depth() - 1, item.title().unwrap(), page])
        })
        .collect()
}

/// The outline cases (todo E3b, I.01 and I.04): on every plain fixture, a bookmark added at the
/// top, styled, with a child that goes to a new named destination, then opened; the first old
/// bookmark renamed, and a named destination a bookmark uses renamed with its uses (its page must
/// still resolve), saved incrementally and as a full rewrite. Lamina reopens each with the
/// same outline and pages; the tools compare the outline they read (`outline`).
fn outlines(root: &Path, suite: &mut Suite) {
    use laminapdf_model::SiblingPosition;
    use laminapdf_ops::{
        AddOutlineItem, DestinationView, ExplicitDestination, OutlineStyle, OutlineTarget, RenameNamedDestination, Rgb,
        SetNamedDestination, UpdateOutlineItem,
    };
    let names = PLAIN_CORPUS
        .iter()
        .map(|n| format!("corpus/{n}"))
        .chain(PLAIN_BUILT.iter().map(|n| format!("golden/{n}")));
    for name in names {
        let bytes = std::fs::read(root.join("fixtures").join(&name)).unwrap();
        for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
            let id = format!("outline-{}-{mode:?}", name.replace('/', "_").trim_end_matches(".pdf")).to_lowercase();
            let mut doc = Document::open(bytes.clone(), OpenOptions::default()).unwrap();
            let (pages, rotations, info, labels) = facts(&doc);
            let first_old = doc.outline().unwrap().roots().next().and_then(|i| i.id().cloned());
            let page = |doc: &Document, i: usize| doc.pages().unwrap().get(i).unwrap().id().clone();
            let fit = ExplicitDestination::new(page(&doc, 0), DestinationView::Fit);
            let last = ExplicitDestination::new(page(&doc, pages - 1), DestinationView::FitH { top: None });
            let mut top = AddOutlineItem::new(
                None,
                SiblingPosition::First,
                "Round trip",
                OutlineTarget::Destination(fit),
            );
            top.style = OutlineStyle::new(Some(Rgb::new(192, 0, 0)), true, false);
            let mut ops = vec![Op::from(top), Op::from(SetNamedDestination::new("round-trip", last))];
            if let Some(old) = first_old {
                let mut rename = UpdateOutlineItem::new(old);
                rename.title = Some("Renamed by the round trip".into());
                ops.push(rename.into());
            }
            let created = doc.apply_all(Origin::Local, ops).unwrap().created_outline_items;
            let child = AddOutlineItem::new(
                created.first().cloned(),
                SiblingPosition::Last,
                "Last page, by name",
                OutlineTarget::Named("round-trip".into()),
            );
            // With a child, the new bookmark can hold its open state; an existing name the file's
            // bookmarks use is renamed with its uses, which must still go to their pages.
            let mut open = UpdateOutlineItem::new(created.first().cloned().unwrap());
            open.open = Some(true);
            let mut more = vec![Op::from(child), Op::from(open)];
            let used = doc
                .outline()
                .unwrap()
                .iter()
                .find_map(|i| i.target().unwrap().and_then(|d| d.name))
                .and_then(|n| String::from_utf8(n).ok())
                .filter(|n| n != "round-trip");
            if let Some(used) = used {
                more.push(RenameNamedDestination::new(used, "renamed-by-the-round-trip").into());
            }
            doc.apply_all(Origin::Local, more).unwrap();
            let outline = outline_facts(&doc);
            let mut output = Vec::new();
            let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
            suite.saved += 1;
            let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
            if outline_facts(&reopened) != outline
                || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels.clone())
                || reopened.was_repaired()
            {
                suite.failures.push(format!(
                    "{id}: lamina reopened outline {:?} (repaired {}), expected {outline:?}",
                    outline_facts(&reopened),
                    reopened.was_repaired()
                ));
            }
            let file = format!("{id}.pdf");
            suite.manifest.push(json!({
                "file": &file,
                "source": name,
                "mode": format!("{:?}", report.mode()),
                "pages": pages,
                "rotations": rotations,
                "title": info[0],
                "info": null,
                "encrypted": false,
                "direct_info": matches!(reopened.trailer().get("Info"), Some(laminapdf_cos::Object::Dict(_))),
                "invalidated": 0,
                "outline": outline,
            }));
            suite.outputs.push((file, output));
        }
    }
}

/// The new-document cases (C.05, H.10): every fixture's last page made into a new document with
/// `extract_pages`, and its pages split in two with `export_ranges`, each saved (a full write)
/// and reopened with the pages, rotations and labels it was given. The tools check them like any
/// other output.
fn extracted(root: &Path, suite: &mut Suite) {
    // The fixtures whose empty open password forbids copying, named here rather than asked of
    // `may_copy_out`, so the check going wrong either way fails (E11c, Decided by the owner, #900).
    const NO_COPYING: &[&str] = &["corpus/enc.pdf"];
    let mut refused = Vec::new();
    for (name, bytes, _) in fixtures(root) {
        let Ok(doc) = Document::open(bytes, OpenOptions::default()) else {
            continue;
        };
        let (_, rotations, _, labels) = facts(&doc);
        if NO_COPYING.contains(&name.as_str()) {
            let ids: Vec<PageId> = doc.pages().unwrap().iter().map(|p| p.id().clone()).collect();
            let code = doc.extract_pages(&ids).map(drop).map_err(|e| e.code());
            if code != Err("owner-password-required") {
                suite
                    .failures
                    .push(format!("{name}: extracting a restricted file gave {code:?}"));
            }
            refused.push(name);
            suite.refused += 1;
            continue;
        }
        let ids: Vec<PageId> = doc.pages().unwrap().iter().map(|p| p.id().clone()).collect();
        let half = ids.len().div_ceil(2);
        let mut cases = vec![("extract", ids.len() - 1..ids.len())];
        if ids.len() > 1 {
            cases.push(("export-first", 0..half));
            cases.push(("export-second", half..ids.len()));
        }
        let mut parts: Vec<(String, std::ops::Range<usize>, Document)> = cases
            .into_iter()
            .map(|(case, range)| (case.to_owned(), range.clone(), doc.extract_pages(&ids[range]).unwrap()))
            .collect();
        // C.07: the document split in two by page count, each part checked as an export's is.
        if ids.len() > 1 {
            let count = std::num::NonZeroUsize::new(half).unwrap();
            for (i, part) in doc.split(&SplitBy::Count(count)).unwrap().into_iter().enumerate() {
                let range = i * half..((i + 1) * half).min(ids.len());
                parts.push((format!("split-{}", i + 1), range, part));
            }
        }
        for (case, range, mut part) in parts {
            let id = format!("{}-{case}", name.replace(['/', '+'], "_").trim_end_matches(".pdf")).to_lowercase();
            let mut output = Vec::new();
            let report = match part.save(&mut output, &SaveOptions::new()) {
                Ok(report) => report,
                Err(e) => {
                    suite
                        .failures
                        .push(format!("{id}: lamina refused the save: {}", e.code()));
                    continue;
                }
            };
            suite.saved += 1;
            let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
            let (pages, got_rotations, _, got_labels) = facts(&reopened);
            let want = (
                range.len(),
                rotations[range.clone()].to_vec(),
                labels[range.clone()].to_vec(),
            );
            if (pages, got_rotations.clone(), got_labels) != want || reopened.was_repaired() || reopened.is_encrypted()
            {
                suite
                    .failures
                    .push(format!("{id}: lamina reopened {pages} pages, expected {want:?}"));
            }
            let file = format!("{id}.pdf");
            suite.manifest.push(json!({
                "file": &file,
                "source": name,
                "mode": format!("{:?}", report.mode()),
                "pages": pages,
                "rotations": got_rotations,
                "title": null,
                "info": null,
                "encrypted": false,
                "direct_info": false,
                "invalidated": 0,
            }));
            suite.outputs.push((file, output));
        }
    }
    if refused != NO_COPYING {
        suite
            .failures
            .push(format!("refused {refused:?}, expected exactly {NO_COPYING:?}"));
    }
}

/// The image cases (todo E3h): photos made into PDFs with `images_to_pdf`, a page per photo,
/// sized from the photo and fitted to A4, one of them a photo marked as taken sideways. Lamina
/// reopens each; the tools check it like any other output.
fn images(root: &Path, suite: &mut Suite) {
    use laminapdf_build::{Image, ImagePages, ImagesOptions, PageSize, Pt, images_to_pdf};
    let photo = |name: &str| Image::jpeg(std::fs::read(root.join("fixtures/images").join(name)).unwrap()).unwrap();
    let photos = [
        "photo-rgb.jpg",
        "photo-gray.jpg",
        "photo-cmyk.jpg",
        "photo-wide-exif6.jpg",
    ]
    .map(photo);
    let fitted = ImagesOptions::new()
        .with_pages(ImagePages::Fit(PageSize::A4))
        .with_margin(Pt::from_mm(15.0));
    for (id, options) in [("images-sized", ImagesOptions::new()), ("images-fitted", fitted)] {
        let mut doc = images_to_pdf(&photos, &options).unwrap();
        let mut output = Vec::new();
        let report = doc.save(&mut output, &SaveOptions::new()).unwrap();
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let (pages, rotations, _, _) = facts(&reopened);
        if pages != photos.len() || reopened.was_repaired() {
            suite.failures.push(format!(
                "{id}: lamina reopened {pages} pages (repaired {}), expected {}",
                reopened.was_repaired(),
                photos.len()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": "images/photo-*.jpg",
            "mode": format!("{:?}", report.mode()),
            "pages": photos.len(),
            "rotations": rotations,
            "title": null,
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
        }));
        suite.outputs.push((file, output));
    }
}

/// The files the copy cases take their first page from, with the password each opens with:
/// the plain files above, a repaired one, a signed one and three encrypted ones.
fn copy_sources() -> Vec<(String, Option<&'static str>)> {
    let mut out: Vec<(String, Option<&str>)> = PLAIN_CORPUS
        .iter()
        .map(|name| (format!("corpus/{name}"), None))
        .chain(PLAIN_BUILT.iter().map(|name| (format!("golden/{name}"), None)))
        .collect();
    out.extend([
        ("corpus/hello-broken.pdf".into(), None),
        ("corpus/signed.pdf".into(), None),
        ("corpus/enc.pdf".into(), None),
        ("encrypted/r4-aes-128-user.pdf".into(), Some("user-pw")),
        ("text/encrypted/build-text-multiscript-rc4-128.pdf".into(), Some("user")),
    ]);
    out
}

/// The copy cases (todo E2p): the first page of each [`copy_sources`] file, copied with
/// `ObjectCopier` into an empty document and saved. Lamina reopens each output; the tools check
/// it like any other output, and `PDFium` also draws it next to the page it came from
/// (`copy_of`).
fn copies(root: &Path, suite: &mut Suite) {
    for (name, password) in copy_sources() {
        let path = root.join("fixtures").join(&name);
        let id = format!("copy-{}", name.replace('/', "_").trim_end_matches(".pdf")).to_lowercase();
        let mut options = OpenOptions::default();
        if let Some(password) = password {
            options = options.with_password(password);
        }
        let source = laminapdf_model::Document::open(std::fs::read(&path).unwrap(), options).unwrap();
        let pages = source.pages().unwrap();
        let page = pages.get(0).unwrap();
        let rotation = page.rotate().unwrap().degrees();
        let mut target = laminapdf_cos::Document::open(copy::empty_file(), OpenOptions::default()).unwrap();
        copy::copy_pages_into(&mut target, &source, &[page.cos()]).unwrap();
        let mut doc = Document::from(laminapdf_model::Document::from(target));
        let mut output = Vec::new();
        let report = match doc.save(&mut output, &SaveOptions::new()) {
            Ok(report) => report,
            Err(e) => {
                suite
                    .failures
                    .push(format!("{id}: saving the copy failed: {}", e.code()));
                continue;
            }
        };
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let (pages, rotations, _, _) = facts(&reopened);
        if (pages, &rotations[..]) != (1, &[rotation][..]) || reopened.was_repaired() || reopened.is_encrypted() {
            suite.failures.push(format!(
                "{id}: lamina reopened {pages} pages turned {rotations:?} (repaired {}, encrypted {}), expected one turned {rotation}",
                reopened.was_repaired(),
                reopened.is_encrypted(),
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": name,
            "mode": format!("{:?}", report.mode()),
            "pages": 1,
            "rotations": [rotation],
            "title": null,
            "info": null,
            "encrypted": false,
            "direct_info": false,
            "invalidated": 0,
            "copy_of": { "path": path, "page": 0, "password": password },
        }));
        suite.outputs.push((file, output));
    }
}

/// The subtypes the mark cases make, as the tools name them.
const MARKS: [&[u8]; 15] = [
    b"Highlight",
    b"Underline",
    b"StrikeOut",
    b"Squiggly",
    b"Text",
    b"Caret",
    b"Ink",
    b"Square",
    b"Circle",
    b"Line",
    b"Polygon",
    b"PolyLine",
    b"FreeText",
    b"Stamp",
    b"FileAttachment",
];

/// Each page's text markup, notes, carets and drawing marks as the tools list them, sorted: `[subtype,
/// contents]`, contents `""` when there are none. A group member's contents are its primary's
/// (ISO 32000-2 §12.5.6.2: the group takes the primary's properties), as pdf.js reads them.
pub fn mark_facts(doc: &laminapdf_model::Document) -> Vec<Vec<Value>> {
    let pages = doc.pages().unwrap();
    pages
        .iter()
        .map(|page| {
            let annots = doc.annotations(&page).unwrap();
            let contents = |a: &laminapdf_model::Annot| {
                let primary = a
                    .in_reply_to
                    .as_ref()
                    .filter(|_| a.reply_type == laminapdf_model::ReplyType::Group)
                    .and_then(|p| annots.iter().find(|b| b.id == *p));
                primary.unwrap_or(a).contents.clone().unwrap_or_default()
            };
            let mut found: Vec<Value> = annots
                .iter()
                .filter(|a| MARKS.contains(&a.subtype.name()))
                .map(|a| {
                    let subtype = String::from_utf8_lossy(a.subtype.name());
                    // A file attachment's bytes, which every tool must read back unchanged.
                    match &a.details {
                        laminapdf_model::AnnotDetails::FileAttachment { file: Some(file), .. } => {
                            let bytes = doc.attachment_bytes(file).unwrap().unwrap().bytes;
                            json!([subtype, contents(a), sha256(&bytes)])
                        }
                        _ => json!([subtype, contents(a)]),
                    }
                })
                .collect();
            found.sort_by_key(ToString::to_string);
            found
        })
        .collect()
}

/// Whether every mark on every page of `doc` has an appearance stream, whatever it holds.
fn every_mark_drawn(doc: &laminapdf_model::Document) -> bool {
    doc.pages().unwrap().iter().all(|page| {
        doc.annotations(&page)
            .unwrap()
            .iter()
            .filter(|a| MARKS.contains(&a.subtype.name()))
            .all(|a| a.has_appearance)
    })
}

/// Every annotation of each page, in `/Annots` order, as what must survive a save: subtype,
/// rectangle and colour (rounded to the writer's precision), contents and whether it has an
/// appearance. Compared before the save and after the reopen, so a mark that lost its look and
/// any other annotation that changed show.
fn annot_details(doc: &laminapdf_model::Document) -> Vec<Vec<String>> {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    doc.pages()
        .unwrap()
        .iter()
        .map(|page| {
            doc.annotations(&page)
                .unwrap()
                .iter()
                .map(|a| {
                    let rect = a.rect.map(|r| [r.x0, r.y0, r.x1, r.y1].map(round));
                    let color: Vec<f64> = a.color.iter().copied().map(round).collect();
                    format!(
                        "{} {rect:?} {color:?} {:?} {}",
                        String::from_utf8_lossy(a.subtype.name()),
                        a.contents,
                        a.has_appearance
                    )
                })
                .collect()
        })
        .collect()
}

/// The drawing marks of the mark cases (E4d, E4e): ink, a circle, an arrow, a triangle, a
/// square, a polyline with an arrowhead, a callout and a text box, each described, on page
/// `first`.
fn drawing_ops(first: &PageId) -> Vec<Op> {
    use laminapdf_model::{UserSpacePoint, UserSpaceRect};
    use laminapdf_ops::{
        AddAnnot, AnnotSpec, Callout, FreeText, FreeTextIntent, Ink, InkStroke, LineEnding, LineMark, Poly, PolyKind,
        RichText, Shape, ShapeKind,
    };
    let p = UserSpacePoint::new;
    let drawn = |spec, contents: &str| {
        let mut op = AddAnnot::new(first.clone(), spec);
        op.common.contents = Some(contents.into());
        Op::from(op)
    };
    vec![
        drawn(
            AnnotSpec::Ink(Ink::new(vec![InkStroke::new(vec![
                p(240.0, 40.0),
                p(260.0, 60.0),
                p(280.0, 40.0),
            ])])),
            "Ink",
        ),
        drawn(
            AnnotSpec::Shape(Shape::new(
                ShapeKind::Circle,
                UserSpaceRect::from_corners(300.0, 40.0, 340.0, 70.0),
            )),
            "Circle",
        ),
        drawn(
            AnnotSpec::Line(
                LineMark::new(p(240.0, 90.0), p(340.0, 100.0)).with_ends(LineEnding::None, LineEnding::OpenArrow),
            ),
            "Arrow",
        ),
        drawn(
            AnnotSpec::Poly(Poly::new(
                PolyKind::Polygon,
                vec![p(360.0, 40.0), p(400.0, 40.0), p(380.0, 70.0)],
            )),
            "Triangle",
        ),
        drawn(
            AnnotSpec::Shape(Shape::new(
                ShapeKind::Square,
                UserSpaceRect::from_corners(240.0, 110.0, 290.0, 140.0),
            )),
            "Square",
        ),
        drawn(
            AnnotSpec::Poly(
                Poly::new(
                    PolyKind::PolyLine,
                    vec![p(300.0, 110.0), p(320.0, 140.0), p(340.0, 110.0)],
                )
                .with_ends(LineEnding::None, LineEnding::ClosedArrow),
            ),
            "Zigzag",
        ),
        // A text box: like the callout, its `/Contents` is its text.
        drawn(
            AnnotSpec::FreeText(FreeText::new(
                UserSpaceRect::from_corners(420.0, 90.0, 560.0, 120.0),
                RichText::plain("Text box"),
            )),
            "Text box",
        ),
        // A callout: its `/Contents` is its text, whatever the op's common entries say.
        drawn(
            AnnotSpec::FreeText(
                FreeText::new(
                    UserSpaceRect::from_corners(420.0, 40.0, 560.0, 70.0),
                    RichText::plain("Callout"),
                )
                .with_intent(FreeTextIntent::Callout(Callout::new(vec![
                    p(400.0, 90.0),
                    p(420.0, 55.0),
                ]))),
            ),
            "Callout",
        ),
    ]
}

/// The stamps and the attached file of the mark cases (E5c, D.07, D.08), on page `first`: a
/// standard stamp, a dynamic stamp, the JPEG `photo` as an image stamp and the bytes `figures`
/// attached as a CSV file.
fn stamp_ops(first: &PageId, figures: laminapdf_ops::BlobId, photo: laminapdf_ops::BlobId) -> Vec<Op> {
    use laminapdf_model::{UserSpacePoint, UserSpaceRect};
    use laminapdf_ops::{
        AddAnnot, AnnotSpec, AttachmentIcon, DynamicStamp, FileAttachment, FileToAttach, Stamp, StampKind, StampName,
        StampStyle,
    };
    let stamp = |rect, kind| AddAnnot::new(first.clone(), AnnotSpec::Stamp(Stamp::new(rect, kind)));
    let dynamic = DynamicStamp::new(vec!["RECEIVED".into(), "by Ada".into()], StampStyle::Blue);
    let file = FileToAttach::new("figures.csv", figures, "text/csv");
    vec![
        stamp(
            UserSpaceRect::from_corners(240.0, 160.0, 380.0, 200.0),
            StampKind::Standard(StampName::Approved),
        )
        .into(),
        stamp(
            UserSpaceRect::from_corners(400.0, 160.0, 540.0, 210.0),
            StampKind::Dynamic(dynamic),
        )
        .into(),
        stamp(
            UserSpaceRect::from_corners(240.0, 220.0, 300.0, 280.0),
            StampKind::Image(photo),
        )
        .into(),
        AddAnnot::new(
            first.clone(),
            AnnotSpec::FileAttachment(FileAttachment::new(
                UserSpacePoint::new(560.0, 200.0),
                AttachmentIcon::Graph,
                file,
            )),
        )
        .into(),
    ]
}

/// The quad of a line of text at `y` on the mark cases' first page.
fn text_line(y: f64) -> [laminapdf_model::UserSpacePoint; 4] {
    let p = laminapdf_model::UserSpacePoint::new;
    [p(36.0, y + 14.0), p(200.0, y + 14.0), p(36.0, y), p(200.0, y)]
}

/// The marks on text of the mark cases (E4c), on page `first`: a highlight over two lines, an
/// underline, a note, a caret (the fourth, which a strike-out joins later) and a squiggly line.
fn text_mark_ops(first: &PageId) -> Vec<Op> {
    use laminapdf_model::{UserSpacePoint, UserSpaceRect};
    use laminapdf_ops::{AddAnnot, AnnotSpec, Caret, MarkupKind, Note, NoteIcon, TextMarkup};
    let markup = |kind, quads| AddAnnot::new(first.clone(), AnnotSpec::TextMarkup(TextMarkup::new(kind, quads)));
    let mut highlight = markup(MarkupKind::Highlight, vec![text_line(80.0), text_line(60.0)]);
    highlight.common.contents = Some("Round trip".into());
    let mut note = AddAnnot::new(
        first.clone(),
        AnnotSpec::Note(Note::new(UserSpacePoint::new(220.0, 94.0), NoteIcon::Comment)),
    );
    note.common.contents = Some("A note".into());
    let mut caret = AddAnnot::new(
        first.clone(),
        AnnotSpec::Caret(Caret::new(UserSpaceRect::from_corners(198.0, 40.0, 204.0, 50.0))),
    );
    caret.common.contents = Some("replacement".into());
    vec![
        Op::from(highlight),
        markup(MarkupKind::Underline, vec![text_line(100.0)]).into(),
        note.into(),
        caret.into(),
        markup(MarkupKind::Squiggly, vec![text_line(120.0)]).into(),
    ]
}

/// The mark cases (todo E4c, D.01 to D.03; E5b, D.10 and D.11): on every plain fixture, its
/// first page turned 90°, then a highlight, an underline and a squiggly line over lines of it,
/// a note, a text replacement (a caret holding the new text, grouped with a strike-out), and a
/// reply to the highlight and a review state set on it, (E4d, D.04, D.05) ink, a circle, a square, an arrow, a polygon and a
/// polyline, (E4e, D.06) a callout and a text box in Helvetica, and (E5c, D.07, D.08) a standard,
/// a dynamic and an image stamp and a file attachment, saved incrementally and as a
/// full rewrite. Lamina reopens each with the same pages and the same annotations, each with its
/// subtype, rectangle, colour, contents and appearance (D.16); the tools compare the marks they
/// read (`marks`), a file attachment's with the SHA-256 of the bytes it holds.
fn marks(root: &Path, suite: &mut Suite) {
    use laminapdf_ops::{AddAnnot, AddReply, AnnotSpec, MarkupKind, ReviewState, SetReviewState, TextMarkup};
    let names = PLAIN_CORPUS
        .iter()
        .map(|n| format!("corpus/{n}"))
        .chain(PLAIN_BUILT.iter().map(|n| format!("golden/{n}")));
    for name in names {
        let bytes = std::fs::read(root.join("fixtures").join(&name)).unwrap();
        for mode in [SaveMode::Incremental, SaveMode::FullRewrite] {
            let id = format!("marks-{}-{mode:?}", name.replace('/', "_").trim_end_matches(".pdf")).to_lowercase();
            let mut doc = Document::open(bytes.clone(), OpenOptions::default())
                .unwrap()
                .with_appearances(laminapdf_build::AnnotationAppearances);
            let first = doc.pages().unwrap().get(0).unwrap().id().clone();
            // The marks go on a turned page.
            doc.apply_all(
                Origin::Local,
                [Op::from(RotatePage::new(first.clone(), Rotation::Clockwise90))],
            )
            .unwrap();
            let (pages, rotations, info, labels) = facts(&doc);
            let figures = doc.add_blob(b"Quarter,Units\nQ1,120\n".to_vec());
            let photo = doc.add_blob(std::fs::read(root.join("fixtures/images/photo-rgb.jpg")).unwrap());
            let ops = text_mark_ops(&first)
                .into_iter()
                .chain(drawing_ops(&first))
                .chain(stamp_ops(&first, figures, photo))
                .collect::<Vec<_>>();
            let applied = doc.apply_all(Origin::Local, ops).unwrap();
            let mut strike = AddAnnot::new(
                first.clone(),
                AnnotSpec::TextMarkup(TextMarkup::new(MarkupKind::StrikeOut, vec![text_line(40.0)])),
            );
            // The caret is the fourth mark made: the strike-out joins its group, a replacement.
            strike.common.group_with = applied.created_annotations.get(3).cloned();
            let highlight = applied.created_annotations.first().cloned().unwrap();
            let mut reply = AddReply::new(highlight.clone(), "Agreed");
            reply.author = Some("Ada".into());
            let mut state = SetReviewState::new(highlight, ReviewState::Accepted);
            state.author = Some("Ada".into());
            doc.apply_all(Origin::Local, [Op::from(strike), reply.into(), state.into()])
                .unwrap();
            let marks = mark_facts(&doc);
            let details = annot_details(&doc);
            if !every_mark_drawn(&doc) {
                suite
                    .failures
                    .push(format!("{id}: a mark has no appearance before the save"));
            }
            let mut output = Vec::new();
            let report = doc.save(&mut output, &SaveOptions::new().with_mode(mode)).unwrap();
            suite.saved += 1;
            let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
            let drawn = every_mark_drawn(&reopened);
            let kept = annot_details(&reopened);
            if kept != details {
                suite.failures.push(format!(
                    "{id}: lamina reopened annotations {kept:?}, expected {details:?}"
                ));
            }
            if mark_facts(&reopened) != marks
                || !drawn
                || facts(&reopened) != (pages, rotations.clone(), info.clone(), labels.clone())
                || reopened.was_repaired()
            {
                suite.failures.push(format!(
                    "{id}: lamina reopened marks {:?} (drawn {drawn}, repaired {}), expected {marks:?}",
                    mark_facts(&reopened),
                    reopened.was_repaired()
                ));
            }
            let file = format!("{id}.pdf");
            suite.manifest.push(json!({
                "file": &file,
                "source": name,
                "mode": format!("{:?}", report.mode()),
                "pages": pages,
                "rotations": rotations,
                "title": info[0],
                "info": null,
                "encrypted": false,
                "direct_info": matches!(reopened.trailer().get("Info"), Some(laminapdf_cos::Object::Dict(_))),
                "invalidated": 0,
                "marks": marks,
            }));
            suite.outputs.push((file, output));
        }
    }
}
