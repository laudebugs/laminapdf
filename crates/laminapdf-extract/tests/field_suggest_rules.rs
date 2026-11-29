//! `suggest_fields` on pages drawn for the purpose (todo E9d): each rule alone, what must not be
//! suggested, and a page of hostile size.
#![expect(clippy::unwrap_used, clippy::cast_possible_truncation, reason = "test code")]

use std::fmt::Write as _;

use laminapdf_extract::{
    ExtractError, FieldSuggestion, MAX_SUGGESTIONS, SuggestedKind, SuggestionReason, suggest_fields,
};
use laminapdf_model::{Document, OpenOptions};
use laminapdf_syntax::CancelToken;
use laminapdf_test_fixtures::{classic, stream_body};

/// A 600 × 800 page drawing `content` (Helvetica as `/F1`), with `annots` (an array's contents)
/// and the objects from 6 on.
fn page(content: &str, annots: &str, objects: &[Vec<u8>]) -> Document {
    let stream = stream_body("", content.as_bytes());
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Annots [{annots}] \
         /Resources << /Font << /F1 5 0 R >> >> >>"
    );
    let mut bodies: Vec<&[u8]> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        page.as_bytes(),
        &stream,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ];
    bodies.extend(objects.iter().map(Vec::as_slice));
    let trailer = format!("<< /Size {} /Root 1 0 R >>", bodies.len() + 1);
    Document::open(classic(&bodies, &trailer), OpenOptions::default()).unwrap()
}

/// Text at (x, y) in top-left coordinates on the 800-high page, 10 points.
fn text(x: f64, y: f64, s: &str) -> String {
    format!("BT /F1 10 Tf {x} {} Td ({s}) Tj ET\n", 800.0 - y)
}

/// A stroked rectangle with its top-left corner at (x, y).
fn stroked(x: f64, y: f64, w: f64, h: f64) -> String {
    format!("0.75 w {x} {} {w} {h} re S\n", 800.0 - y - h)
}

fn line(x0: f64, x1: f64, y: f64) -> String {
    format!("0.75 w {x0} {} m {x1} {} l S\n", 800.0 - y, 800.0 - y)
}

fn suggest(doc: &Document) -> Vec<FieldSuggestion> {
    suggest_fields(doc, 0, &CancelToken::new()).unwrap()
}

fn rect_of(s: &FieldSuggestion) -> [i64; 4] {
    [s.rect.x0.get(), s.rect.y0.get(), s.rect.x1.get(), s.rect.y1.get()].map(|v| v.round() as i64)
}

#[test]
fn a_box_with_a_label_before_it_is_a_text_field() {
    let doc = page(
        &(text(72.0, 115.0, "Full name:") + &stroked(150.0, 100.0, 200.0, 20.0)),
        "",
        &[],
    );
    let found = suggest(&doc);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, SuggestedKind::Text);
    assert_eq!(found[0].reason, SuggestionReason::ClosedBox);
    assert_eq!(found[0].label.as_deref(), Some("Full name"));
    assert_eq!(rect_of(&found[0]), [150, 100, 350, 120]);
    assert!(!found[0].multiline);
}

#[test]
fn a_tall_box_is_a_multiline_field() {
    let doc = page(
        &(text(72.0, 110.0, "Comments") + &stroked(150.0, 100.0, 300.0, 80.0)),
        "",
        &[],
    );
    let found = suggest(&doc);
    assert_eq!(found.len(), 1);
    assert!(found[0].multiline);
}

#[test]
fn four_rules_that_meet_are_a_box_like_a_stroked_rectangle() {
    let sides =
        line(150.0, 350.0, 100.0) + &line(150.0, 350.0, 120.0) + "0.75 w 150 700 m 150 680 l S 350 700 m 350 680 l S\n";
    let doc = page(&(text(72.0, 115.0, "City") + &sides), "", &[]);
    let found = suggest(&doc);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(rect_of(&found[0]), [150, 100, 350, 120]);
}

#[test]
fn a_small_square_with_text_after_it_is_a_check_box() {
    let doc = page(
        &(stroked(100.0, 100.0, 10.0, 10.0) + &text(118.0, 109.0, "Newsletter")),
        "",
        &[],
    );
    let found = suggest(&doc);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, SuggestedKind::CheckBox);
    assert_eq!(found[0].label.as_deref(), Some("Newsletter"));
}

#[test]
fn three_squares_under_a_question_are_one_radio_group() {
    let mut content = text(72.0, 90.0, "Which plan?");
    for (i, option) in ["Basic", "Plus", "Pro"].iter().enumerate() {
        let x = 72.0 + 90.0 * f64::from(u8::try_from(i).unwrap());
        content += &stroked(x, 100.0, 10.0, 10.0);
        content += &text(x + 16.0, 109.0, option);
    }
    let found = suggest(&page(&content, "", &[]));
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found
            .iter()
            .all(|s| s.kind == SuggestedKind::Radio && s.group == Some(0))
    );
    assert!(found.iter().all(|s| s.question.as_deref() == Some("Which plan?")));
    assert_eq!(found[1].label.as_deref(), Some("Plus"));
}

#[test]
fn two_squares_with_yes_and_no_are_check_boxes() {
    let mut content = text(72.0, 109.0, "Insured?");
    for (x, option) in [(150.0, "Yes"), (200.0, "No")] {
        content += &stroked(x, 100.0, 10.0, 10.0);
        content += &text(x + 16.0, 109.0, option);
    }
    let found = suggest(&page(&content, "", &[]));
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|s| s.kind == SuggestedKind::CheckBox && s.group.is_none())
    );
}

#[test]
fn touching_cells_are_one_comb_field() {
    let mut content = text(72.0, 115.0, "Number");
    for i in 0..9 {
        content += &stroked(150.0 + 14.0 * f64::from(i), 100.0, 14.0, 18.0);
    }
    let found = suggest(&page(&content, "", &[]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].reason, SuggestionReason::Comb);
    assert_eq!(rect_of(&found[0]), [150, 100, 276, 118]);
}

#[test]
fn a_line_with_a_label_before_it_is_a_field_on_the_line() {
    let doc = page(&(text(72.0, 115.0, "Employer:") + &line(140.0, 400.0, 117.0)), "", &[]);
    let found = suggest(&doc);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].reason, SuggestionReason::Underline);
    assert_eq!(found[0].label.as_deref(), Some("Employer"));
    assert_eq!(rect_of(&found[0]), [140, 103, 400, 117]);
}

#[test]
fn a_line_with_a_caption_under_it_has_that_label() {
    let doc = page(
        &(line(100.0, 300.0, 200.0) + &text(100.0, 211.0, "Printed name")),
        "",
        &[],
    );
    let found = suggest(&doc);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].label.as_deref(), Some("Printed name"));
}

#[test]
fn a_line_with_no_text_near_it_or_under_a_heading_or_a_phrase_is_not_a_field() {
    let bare = line(100.0, 300.0, 400.0);
    let heading = text(72.0, 100.0, "Heading of a section") + &line(72.0, 300.0, 103.0);
    let phrase = text(72.0, 150.0, "underlined phrase here") + &line(72.0, 160.0, 152.0);
    assert_eq!(suggest(&page(&(bare + &heading + &phrase), "", &[])), []);
}

#[test]
fn a_run_of_underscores_is_a_field_with_its_label() {
    let doc = page(
        &(text(72.0, 115.0, "Phone:") + &text(120.0, 115.0, "________________")),
        "",
        &[],
    );
    let found = suggest(&doc);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].reason, SuggestionReason::Underscores);
    assert_eq!(found[0].label.as_deref(), Some("Phone"));
    assert!((found[0].rect.x0.get() - 120.0).abs() < 1.0);
}

#[test]
fn dots_that_lead_to_a_page_number_are_not_a_field() {
    let doc = page(
        &text(72.0, 115.0, "Chapter one .................................. 4"),
        "",
        &[],
    );
    assert_eq!(suggest(&doc), []);
}

#[test]
fn a_label_can_make_a_text_box_a_date_or_a_signature() {
    let content = text(72.0, 115.0, "Date of birth")
        + &stroked(180.0, 100.0, 100.0, 20.0)
        + &text(72.0, 165.0, "Signature")
        + &stroked(180.0, 150.0, 200.0, 20.0);
    let found = suggest(&page(&content, "", &[]));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].kind, SuggestedKind::Date);
    assert_eq!(found[1].kind, SuggestedKind::Signature);
}

#[test]
fn a_box_holding_text_is_not_a_field_and_a_caption_leaves_the_rest() {
    let held = stroked(72.0, 100.0, 200.0, 20.0) + &text(78.0, 114.0, "Total amount due this month");
    assert_eq!(suggest(&page(&held, "", &[])), []);
    let captioned = stroked(72.0, 200.0, 200.0, 36.0) + "BT /F1 7 Tf 75 592 Td (Owner name) Tj ET\n";
    let found = suggest(&page(&captioned, "", &[]));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].reason, SuggestionReason::CaptionedCell);
    assert_eq!(found[0].label.as_deref(), Some("Owner name"));
    assert!(found[0].rect.y0.get() > 205.0 && found[0].rect.y1.get() > 235.0);
}

#[test]
fn an_area_an_existing_widget_covers_gets_no_suggestion() {
    let content = stroked(150.0, 100.0, 200.0, 20.0) + &stroked(150.0, 150.0, 200.0, 20.0);
    // A widget over the first box: /Rect in user space (y up) is [150 680 350 700].
    let widget = b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [150 680 350 700] /P 3 0 R >>".to_vec();
    let found = suggest(&page(&content, "6 0 R", &[widget]));
    assert_eq!(found.len(), 1);
    assert_eq!(rect_of(&found[0]), [150, 150, 350, 170]);
}

#[test]
fn the_same_page_gives_the_same_suggestions() {
    let content = text(72.0, 115.0, "A")
        + &stroked(150.0, 100.0, 80.0, 20.0)
        + &line(150.0, 300.0, 217.0)
        + &text(72.0, 215.0, "B");
    let doc = page(&content, "", &[]);
    assert_eq!(suggest(&doc), suggest(&doc));
}

#[test]
fn a_page_past_the_last_and_a_cancelled_token_are_errors() {
    let doc = page("", "", &[]);
    assert!(matches!(
        suggest_fields(&doc, 3, &CancelToken::new()),
        Err(ExtractError::PageIndexOutOfRange { index: 3, count: 1 })
    ));
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(suggest_fields(&doc, 0, &cancel), Err(ExtractError::Cancelled)));
}

#[test]
fn thousands_of_rules_cost_bounded_work_and_give_a_bounded_list() {
    let mut content = String::new();
    for i in 0..4000 {
        let x = f64::from(i % 400) * 1.4 + 5.0;
        let y = f64::from(i / 400) * 70.0 + 5.0;
        writeln!(
            content,
            "0.5 w {x} {y} m {x} {} l S {y} {x} m {} {x} l S",
            y + 40.0,
            y + 40.0
        )
        .unwrap();
    }
    for i in 0..3000 {
        content += &stroked(f64::from(i % 60) * 9.0 + 5.0, f64::from(i / 60) * 14.0 + 5.0, 8.0, 12.0);
    }
    let found = suggest(&page(&content, "", &[]));
    assert!(found.len() <= 2_000);
    assert!(found.iter().all(|s| s.rect.x0.get().is_finite()));
}

#[test]
fn a_dense_grid_of_rules_and_boxes_is_cut_short_the_same_way_every_time() {
    // 1,400 verticals crossing 1,400 horizontals, and as many small boxes again.
    let mut content = String::new();
    for i in 0..1400 {
        let at = 5.0 + f64::from(i) * 0.4;
        writeln!(content, "0.2 w {at} 5 m {at} 795 l S 5 {at} m 595 {at} l S").unwrap();
    }
    for i in 0..1400 {
        content += &stroked(f64::from(i % 70) * 8.0 + 5.0, f64::from(i / 70) * 30.0 + 5.0, 6.0, 20.0);
    }
    let doc = page(&content, "", &[]);
    let found = suggest(&doc);
    assert!(found.len() <= MAX_SUGGESTIONS);
    assert_eq!(found, suggest(&doc));
}

#[test]
fn a_token_cancelled_before_the_call_fails_it_even_on_a_dense_page() {
    let mut content = String::new();
    for i in 0..1400 {
        let at = 5.0 + f64::from(i) * 0.4;
        writeln!(content, "0.2 w {at} 5 m {at} 795 l S 5 {at} m 595 {at} l S").unwrap();
    }
    let doc = page(&content, "", &[]);
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(suggest_fields(&doc, 0, &cancel), Err(ExtractError::Cancelled)));
}

#[test]
fn text_only_pages_and_empty_pages_give_nothing() {
    assert_eq!(suggest(&page("", "", &[])), []);
    assert_eq!(
        suggest(&page(&text(72.0, 100.0, "Just a paragraph of prose."), "", &[])),
        []
    );
}
