//! Review round 3 of E11h.

use laminapdf_ops::{KeptKind, Origin, StripHiddenContent};

use super::super::snapshot;
use super::review2::{content, keywords};
use super::{GROUP, OFF, kept, page, strip};

const OC: &str = "/Properties << /oc 6 0 R >>";

/// H1: a removed path whose paint consumed a pending clip or subpath is written as `n`, so the
/// clip still clips what follows and the earlier subpath isn't painted later; with a clip
/// pending, its construction stays too, since it joins the clipping path (F5).
#[test]
fn a_removed_paint_still_ends_what_was_pending() {
    for (source, want) in [
        (
            "q 0 0 100 100 re W /OC /oc BDC 0 0 m 600 600 l S EMC 0 0 1 rg 0 0 612 792 re f Q",
            "q re W m l n rg re f Q",
        ),
        (
            "q 0 0 100 100 re /OC /oc BDC W 0 0 m 600 600 l S EMC 0 0 1 rg 0 0 612 792 re f Q",
            "q re W m l n rg re f Q",
        ),
        (
            "0 0 m 600 792 l /OC /oc BDC 0 792 m 600 0 l S EMC 0 0 1 RG 10 10 m 20 20 l S",
            "m l n RG m l S",
        ),
    ] {
        let mut doc = page(source, OC, OFF, "", &[GROUP]);
        let before = (snapshot(&doc), content(&doc));
        strip(&mut doc);
        assert_eq!(keywords(&doc), want, "{source}");
        doc.undo().unwrap();
        assert_eq!((snapshot(&doc), content(&doc)), before, "{source}: undo");
    }
}

/// H2: replacement text the strip can't clear stays listed, whichever pass removed the content
/// it could carry: a named property list, an inline one inside a text object that stays, and
/// an emptied sequence whose end lies in a text object that stays.
#[test]
fn replacement_text_that_stays_is_listed_across_passes() {
    for (source, resources) in [
        (
            "/Span /P1 BDC BT /F1 12 Tf 72 700 Td 0 g (Kept) Tj ET BT /F1 12 Tf 72 600 Td 1 1 1 rg (whiteSECRET) Tj ET EMC",
            "/Properties << /P1 << /ActualText (NAMEDSECRET) >> >>",
        ),
        (
            "/Span <</ActualText (BLOCKSECRET)>> BDC BT /F1 12 Tf 72 600 Td 1 1 1 rg (white) Tj ET BT /F1 12 Tf 72 700 Td 0 g (Kept) Tj EMC ET",
            "",
        ),
    ] {
        let mut doc = page(source, resources, "", "", &[]);
        let report = strip(&mut doc);
        assert!(!content(&doc).contains("white)"), "{source}: the white text goes");
        assert!(
            kept(&report, KeptKind::AlternateTextKept) > 0,
            "{source}: {:?}",
            report.hidden_kept
        );
    }
}

/// H3: pages whose content can't be read cost the budget: a shared content stream past the
/// operator limit is read once and charged on every page that draws it.
#[test]
fn unreadable_shared_content_is_charged_per_page() {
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
    let limits = laminapdf_cos::Limits::default().with_max_content_operators(1_000);
    let options = laminapdf_cos::OpenOptions::default().with_limits(limits);
    let mut doc =
        laminapdf_ops::Document::open(laminapdf_test_fixtures::classic_with_root(&refs, ""), options).unwrap();
    // 30 pages of a 1,000-operator limit each cost more than the work a sanitise may do here,
    // which a test can't set; the strip's own counted test does (`pages_over_the_operator_limit`).
    let report = doc
        .apply_all(Origin::Local, [StripHiddenContent::new().into()])
        .unwrap()
        .sanitised
        .unwrap();
    assert_eq!(
        kept(&report, KeptKind::UnreadableContent),
        u32::try_from(pages).unwrap()
    );
}

/// M1 and L2: a Type 3 font, direct or not, whose glyph can draw onto the page keeps its text,
/// counted once as near the page's edge.
#[test]
fn type3_text_is_kept_whether_its_font_is_direct_or_not() {
    let far = String::from_utf8(laminapdf_test_fixtures::stream_body(
        "",
        b"1000 0 0 0 1000 1000 d1 60000 0 1000 1000 re f",
    ))
    .unwrap();
    let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] \
                /CharProcs << /a 6 0 R >> /Encoding << /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [1000] >>";
    for (resources, objects) in [
        (format!("/Font << /T3 {font} >>"), vec![far.as_str()]),
        ("/Font << /T3 7 0 R >>".to_owned(), vec![far.as_str(), font]),
    ] {
        let mut doc = page("BT /T3 10 Tf -500 400 Td (a) Tj ET", &resources, "", "", &objects);
        let report = strip(&mut doc);
        assert!(content(&doc).contains("(a)"), "{resources}: {}", content(&doc));
        assert_eq!(
            kept(&report, KeptKind::NearPageEdge),
            1,
            "{resources}: {:?}",
            report.hidden_kept
        );
    }
}
