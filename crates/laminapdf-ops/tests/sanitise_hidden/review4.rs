//! The final review round of E11h.

use laminapdf_ops::KeptKind;

use super::super::snapshot;
use super::review2::{content, keywords};
use super::{GROUP, OFF, kept, page, strip};

/// F3: what a later pass no longer finds isn't listed as kept: the undecided layer's text went in
/// the second pass, once the box under it had gone.
#[test]
fn kept_items_other_than_alternate_text_come_from_the_last_pass() {
    let mut doc = page(
        "/OC /oc BDC 0 g 0 0 612 792 re f EMC /OC /u BDC BT /F1 12 Tf 72 700 Td 1 1 1 rg (WHITESECRET) Tj ET EMC",
        "/Properties << /oc 6 0 R /u 7 0 R >>",
        "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /OFF [6 0 R 7 0 R] /ON [7 0 R] >> >>",
        "",
        &[GROUP, "<< /Type /OCG /Name (Both) >>"],
    );
    let report = strip(&mut doc);
    assert!(!content(&doc).contains("WHITESECRET"), "{}", content(&doc));
    assert_eq!(kept(&report, KeptKind::UndecidedLayer), 0, "{:?}", report.hidden_kept);
}

/// F2: text in a font given as a direct dictionary is judged by the font's type: an ordinary
/// font far off the page goes, a Type 3 one stays.
#[test]
fn a_direct_ordinary_font_far_off_the_page_goes() {
    let mut doc = page(
        "BT /F2 12 Tf -5000 400 Td (OFFSECRET) Tj ET",
        "/Font << /F2 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>",
        "",
        "",
        &[],
    );
    let report = strip(&mut doc);
    assert!(!content(&doc).contains("OFFSECRET"), "{}", content(&doc));
    assert_eq!(kept(&report, KeptKind::NearPageEdge), 0);
}

/// F5: a removed path that a pending clip joins keeps its construction, ended by `n`, so the
/// clip is exactly what it was.
#[test]
fn a_pending_clip_keeps_the_removed_paths_construction() {
    let source = "q 0 0 100 100 re W /OC /oc BDC 200 200 m 400 200 l 400 400 l h S EMC 0 0 1 rg 0 0 612 792 re f Q";
    let mut doc = page(source, "/Properties << /oc 6 0 R >>", OFF, "", &[GROUP]);
    let before = (snapshot(&doc), content(&doc));
    strip(&mut doc);
    assert_eq!(keywords(&doc), "q re W m l l h n rg re f Q");
    assert!(content(&doc).contains("200 200 m"), "{}", content(&doc));
    doc.undo().unwrap();
    assert_eq!((snapshot(&doc), content(&doc)), before);
}
