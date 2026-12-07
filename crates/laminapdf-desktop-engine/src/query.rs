//! The reads the Organise mode asks of a document as its edits leave it (`ToEngine::Query`): what
//! an op log would break before it applies, a page's boxes for Page boxes…, and the label ranges
//! for Page labels…; the panels' reads; and Edit mode's, of what the pages draw and what was added
//! to them, the page marks among it; and reader mode's reflow. Each answer is JSON in
//! `@laminapdf/sdk`'s shape (`Violation[]`, `PageBoxesRead`, `PageLabelRange[]`), which the
//! webview reads as it is, so the web reader's dialogs run unchanged over it.

use laminapdf::extract::{PageText, TextOptions};
use laminapdf::{
    CancelToken, Document, EditText, ModificationClass, OpLog, PageGeometry, Restriction, SignatureInfo, UserSpaceRect,
    Violation,
};
use laminapdf_desktop_protocol::{MAX_FRAME, Query};
use serde::Serialize;

use crate::content_data::{PageObjectData, PathDetailsData, TextRunData};
use crate::navigation_data::{AttachmentData, InitialViewData, NamedDestinationData, OutlineData, TargetData, XmpData};

/// Room left in a frame for its header and fixed fields, below `MAX_FRAME`: every answer, tile
/// and file read the engine sends stays this far under it.
pub(crate) const FRAME_SLACK: usize = 4096;

/// The error code of an answer too large for one frame.
pub(crate) const ANSWER_TOO_LARGE: &str = "answer-too-large";

/// The answer to `query` on `doc`, as JSON.
///
/// # Errors
/// The read's error code: `invalid-op-log` for a log that isn't one, `page-index-out-of-range`,
/// the reading errors, and [`ANSWER_TOO_LARGE`] for an answer one frame can't carry (a page of
/// hundreds of thousands of glyphs), which the pipe would otherwise drop with no reply.
pub(crate) fn answer(doc: &Document, query: &Query) -> Result<String, String> {
    within_frame(read(doc, query)?, usize::try_from(MAX_FRAME).unwrap_or(usize::MAX))
}

/// `json`, or [`ANSWER_TOO_LARGE`] when it and the frame's other fields pass `max` bytes.
fn within_frame(json: String, max: usize) -> Result<String, String> {
    if json.len().saturating_add(FRAME_SLACK) > max {
        return Err(ANSWER_TOO_LARGE.to_owned());
    }
    Ok(json)
}

/// The answer to `query` on `doc`, as JSON, however large.
fn read(doc: &Document, query: &Query) -> Result<String, String> {
    let code = |error: laminapdf::Error| error.code().to_owned();
    let json = match query {
        Query::WouldViolate { log } => {
            let ops = OpLog::from_json(log).map_err(|e| code(e.into()))?.into_ops();
            // Each op is checked against the document as it is, as the web reader's worker does.
            let mut found = Vec::new();
            for op in &ops {
                found.extend(doc.would_violate(op).map_err(code)?.iter().map(ViolationData::from));
            }
            serde_json::to_string(&found)
        }
        Query::PageBoxes { index } => serde_json::to_string(&BoxesData::from(doc.page_boxes(*index).map_err(code)?)),
        Query::LabelRanges => serde_json::to_string(&doc.label_ranges().map_err(code)?),
        Query::Outline => serde_json::to_string(
            &doc.outline()
                .map_err(code)?
                .iter()
                .map(OutlineData::from)
                .collect::<Vec<_>>(),
        ),
        Query::NamedDestination { name } => {
            serde_json::to_string(&doc.named_destination(name).map_err(code)?.map(TargetData::from))
        }
        Query::NamedDestinations => serde_json::to_string(
            &doc.named_destinations()
                .map_err(code)?
                .iter()
                .map(NamedDestinationData::from)
                .collect::<Vec<_>>(),
        ),
        Query::InitialView => serde_json::to_string(&InitialViewData::from(&doc.initial_view().map_err(code)?)),
        Query::Attachments => {
            let pages: Vec<_> = doc.page_infos().map_err(code)?.into_iter().map(|p| p.id).collect();
            let files = doc.attachments().map_err(code)?;
            serde_json::to_string(
                &files
                    .into_iter()
                    .map(|f| AttachmentData::new(&pages, f))
                    .collect::<Vec<_>>(),
            )
        }
        Query::AttachmentLimit => serde_json::to_string(&doc.attachment_limit()),
        Query::AttachmentChecksum { id } => {
            let id = id.parse().map_err(|_| "invalid-argument".to_owned())?;
            let file = doc.attachment_bytes(&id).map_err(code)?;
            serde_json::to_string(match file.checksum {
                laminapdf::Checksum::Matches => "matches",
                laminapdf::Checksum::Mismatch => "mismatch",
                _ => "absent",
            })
        }
        Query::XmpPacket => serde_json::to_string(&XmpData::from(doc.xmp_packet().map_err(code)?)),
        Query::PageText { index } => serde_json::to_string(&PageGlyphsData::from(
            &doc.page_text(*index, &TextOptions::new()).map_err(code)?,
        )),
        Query::AddedObjects { index } => serde_json::to_string(&doc.added_objects(*index).map_err(code)?),
        Query::PageMarks => {
            let pages = doc.page_count().map_err(code)?;
            let marks = (0..pages)
                .map(|index| doc.page_marks(index))
                .collect::<Result<Vec<_>, _>>();
            serde_json::to_string(&marks.map_err(code)?)
        }
        Query::Metadata => serde_json::to_string(&doc.metadata().map_err(code)?),
        Query::ContentObjects { index } => serde_json::to_string(
            &doc.content_objects(*index)
                .map_err(code)?
                .iter()
                .map(PageObjectData::from)
                .collect::<Vec<_>>(),
        ),
        Query::PathDetails { index, object } => {
            let object = serde_json::from_str(object).map_err(|_| "invalid-argument".to_owned())?;
            serde_json::to_string(&PathDetailsData::from(doc.path_details(*index, object).map_err(code)?))
        }
        Query::TextRuns { index } => serde_json::to_string(
            &doc.text_runs(*index)
                .map_err(code)?
                .iter()
                .map(TextRunData::from)
                .collect::<Vec<_>>(),
        ),
        Query::PlanEditText { op } => {
            let op: EditText = serde_json::from_str(op).map_err(|_| "invalid-argument".to_owned())?;
            serde_json::to_string(&doc.plan_edit_text(&op).map_err(code)?)
        }
        // Nothing cancels a read: the webview drops an answer it no longer wants, as for the others.
        Query::Reflow => serde_json::to_string(&doc.reflow(&CancelToken::new()).map_err(code)?),
    };
    json.map_err(|_| "internal".to_owned())
}

/// A page's text as `@laminapdf/viewer` reads it (`PageGlyphs`): the runs, every glyph's quad in
/// page space (8 numbers each) and every glyph's text, as one string with the UTF-16 offset of
/// each glyph in it. It crosses as JSON, so the numbers are plain arrays; the webview copies them
/// into typed arrays.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PageGlyphsData {
    runs: Vec<RunData>,
    quads: Vec<f32>,
    glyph_text: String,
    glyph_offsets: Vec<u32>,
}

/// One text run: glyphs of one font and size on one baseline, in logical order (`TextRunData`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RunData {
    text: String,
    size: f64,
    vertical: bool,
    actual_text: bool,
    invisible: bool,
    /// `[start, end)` into the page's glyphs.
    glyph_range: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    mcid: Option<u32>,
}

/// A number JavaScript can use: a malformed file's huge or non-finite value becomes 0.
fn finite(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}

/// A coordinate as `f32`, clamped to its range (a finite `f64` past `f32::MAX` would otherwise
/// become an infinity, which JSON writes as `null`) and 0 when not finite.
fn coordinate(x: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "clamped to the f32 range first")]
    let v = finite(x).clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32;
    v
}

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

impl From<&PageText> for PageGlyphsData {
    fn from(text: &PageText) -> Self {
        let runs = text
            .runs
            .iter()
            .map(|r| RunData {
                text: r.text.clone(),
                size: finite(r.font_size),
                vertical: r.vertical,
                actual_text: r.actual_text,
                invisible: r.invisible,
                glyph_range: [index(r.glyphs.start), index(r.glyphs.end)],
                mcid: r.mcid.and_then(|m| u32::try_from(m).ok()),
            })
            .collect();
        let quads = text
            .glyphs
            .iter()
            .flat_map(|g| {
                g.quad
                    .iter()
                    .flat_map(|p| [coordinate(p.x.get()), coordinate(p.y.get())])
            })
            .collect();
        let mut glyph_text = String::new();
        let mut glyph_offsets = Vec::with_capacity(text.glyphs.len() + 1);
        let mut utf16 = 0_usize;
        glyph_offsets.push(0);
        for g in &text.glyphs {
            glyph_text.push_str(&g.text);
            utf16 += g.text.encode_utf16().count();
            glyph_offsets.push(index(utf16));
        }
        Self {
            runs,
            quads,
            glyph_text,
            glyph_offsets,
        }
    }
}

/// `@laminapdf/sdk`'s `Violation`: a change a signature's restriction forbids.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ViolationData {
    class: ModificationClass,
    /// `docMdp`, `fieldMdp`, `usageRights`, `signedBytes`, `signedWidget` or `certifyNotFirst`.
    restriction: &'static str,
    /// The certification's `/P`, for a `docMdp` restriction.
    #[serde(skip_serializing_if = "Option::is_none")]
    permission: Option<u8>,
    signature: SignatureData,
    /// The form field the change touches: whose widget a page edit deletes or reshows, or
    /// which a form or authoring edit changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
}

impl From<&Violation> for ViolationData {
    fn from(v: &Violation) -> Self {
        let permission = match v.restriction {
            Restriction::DocMdp(p) => Some(p.p()),
            _ => None,
        };
        Self {
            class: v.class,
            restriction: v.restriction.name(),
            permission,
            signature: SignatureData::from(&v.signature),
            field: v.field.as_ref().map(ToString::to_string),
        }
    }
}

/// `@laminapdf/sdk`'s `SignatureSummary`: the signature that carries a restriction.
#[derive(Debug, Serialize)]
struct SignatureData {
    /// `approval`, `certification`, `docTimeStamp` or `usageRights`.
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    /// The 1-based revision the signature closes.
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<u32>,
}

impl From<&SignatureInfo> for SignatureData {
    fn from(s: &SignatureInfo) -> Self {
        Self {
            kind: s.kind.name(),
            field: s.field.as_ref().map(ToString::to_string),
            revision: s.revision.and_then(|r| u32::try_from(r).ok()),
        }
    }
}

/// `@laminapdf/sdk`'s `PageBoxesRead`: a page's boxes in user space, `[x0, y0, x1, y1]`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BoxesData {
    media: [f64; 4],
    crop: [f64; 4],
    bleed: [f64; 4],
    trim: [f64; 4],
    art: [f64; 4],
    /// Which of the bleed, trim and art boxes the page sets itself.
    own: OwnData,
    user_unit: f64,
}

#[derive(Debug, Serialize)]
struct OwnData {
    bleed: bool,
    trim: bool,
    art: bool,
}

const fn corners(r: UserSpaceRect) -> [f64; 4] {
    [r.x0, r.y0, r.x1, r.y1]
}

impl From<PageGeometry> for BoxesData {
    fn from(g: PageGeometry) -> Self {
        Self {
            media: corners(g.media),
            crop: corners(g.crop),
            bleed: corners(g.bleed),
            trim: corners(g.trim),
            art: corners(g.art),
            own: OwnData {
                bleed: g.own.bleed,
                trim: g.own.trim,
                art: g.own.art,
            },
            user_unit: g.user_unit,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn open(name: &str) -> Document {
        let bytes = laminapdf_test_fixtures::fixture(name);
        Document::open_bytes(bytes, laminapdf::OpenOptions::default()).expect("the fixture opens")
    }

    fn json(doc: &Document, query: &Query) -> Value {
        serde_json::from_str(&answer(doc, query).expect("answers")).expect("is JSON")
    }

    /// An op log that deletes the first page of `doc`.
    fn delete_first(doc: &Document) -> Query {
        let pages = doc.page_infos().expect("reads its pages");
        let id = pages.first().map(|p| p.id.to_string()).expect("has a page");
        Query::WouldViolate {
            log: format!(
                r#"{{"v":1,"ops":[{{"op":"deletePages","args":{{"pages":["{id}"],"references":"retarget"}}}}]}}"#
            ),
        }
    }

    #[test]
    fn page_text_should_answer_the_runs_and_every_glyphs_quad_and_text() {
        let page = json(&open("golden/hello.pdf"), &Query::PageText { index: 0 });
        let runs = page["runs"].as_array().expect("has runs");
        let glyphs = page["glyphOffsets"].as_array().expect("has offsets").len() - 1;
        let spelled: String = runs.iter().filter_map(|r| r["text"].as_str()).collect();
        assert!(!spelled.is_empty(), "no text read");
        // One quad of 8 numbers per glyph, and glyph text that spells the runs' text.
        assert_eq!(page["quads"].as_array().map(Vec::len), Some(glyphs * 8));
        assert_eq!(page["glyphText"].as_str().map(str::to_owned), Some(spelled));
        assert_eq!(runs[0]["glyphRange"], serde_json::json!([0, glyphs]));
    }

    /// The keys of `value`, an object, sorted.
    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .map_or_else(Vec::new, |o| o.keys().map(String::as_str).collect());
        keys.sort_unstable();
        keys
    }

    #[test]
    fn edit_modes_reads_should_answer_in_the_sdk_shapes() {
        let doc = open("golden/vectors.pdf");
        let objects = json(&doc, &Query::ContentObjects { index: 0 });
        let path = objects
            .as_array()
            .and_then(|all| all.iter().find(|o| o["kind"] == "path"))
            .expect("the page draws a path");
        let details = json(
            &doc,
            &Query::PathDetails {
                index: 0,
                object: path["object"].to_string(),
            },
        );
        let runs = json(&open("golden/hello.pdf"), &Query::TextRuns { index: 0 });
        // The webview reads these names (`PageObjectJs`, `PathDetailsJs`, `ContentTextRunJs`).
        assert_eq!(
            (keys(path), keys(&path["object"]), keys(&details), keys(&runs[0])),
            (
                vec!["bounds", "clipped", "kind", "masked", "object"],
                vec!["hash", "ordinal"],
                vec!["dash", "fill", "lineWidth", "path", "stroke"],
                vec!["bounds", "fontName", "fontSize", "line", "run", "text"],
            )
        );
    }

    #[test]
    fn an_answer_past_one_frame_should_answer_its_code() {
        let page = answer(&open("golden/hello.pdf"), &Query::PageText { index: 0 }).expect("answers");
        // The same answer, with a frame just too small to carry it.
        assert_eq!(
            within_frame(page.clone(), page.len() + FRAME_SLACK - 1),
            Err(ANSWER_TOO_LARGE.to_owned())
        );
    }

    #[test]
    fn page_text_past_the_end_should_answer_its_code() {
        assert_eq!(
            answer(&open("golden/hello.pdf"), &Query::PageText { index: 99 }),
            Err("page-index-out-of-range".to_owned())
        );
    }

    #[test]
    fn page_boxes_should_answer_in_the_sdk_shape() {
        let boxes = json(&open("golden/metadata.pdf"), &Query::PageBoxes { index: 0 });
        assert_eq!(
            (
                boxes["media"].as_array().map(Vec::len),
                boxes["own"]["trim"].as_bool(),
                boxes["userUnit"].as_f64()
            ),
            (Some(4), Some(false), Some(1.0))
        );
    }

    #[test]
    fn a_page_past_the_end_should_answer_its_code() {
        assert_eq!(
            answer(&open("golden/metadata.pdf"), &Query::PageBoxes { index: 99 }),
            Err("page-index-out-of-range".to_owned())
        );
    }

    #[test]
    fn an_unlabelled_document_should_have_no_label_ranges() {
        assert_eq!(
            answer(&open("golden/metadata.pdf"), &Query::LabelRanges),
            Ok("[]".to_owned())
        );
    }

    #[test]
    fn deleting_a_page_of_a_certified_file_should_break_its_certification() {
        let doc = open("signed/certified-p1.pdf");
        let found = json(&doc, &delete_first(&doc));
        assert_eq!(
            (
                found[0]["restriction"].as_str(),
                found[0]["permission"].as_u64(),
                found[0]["signature"]["kind"].as_str()
            ),
            (Some("docMdp"), Some(1), Some("certification"))
        );
    }

    #[test]
    fn an_unsigned_document_should_break_nothing() {
        let doc = open("golden/metadata.pdf");
        assert_eq!(answer(&doc, &delete_first(&doc)), Ok("[]".to_owned()));
    }

    #[test]
    fn a_log_that_is_not_one_should_be_an_invalid_op_log() {
        let query = Query::WouldViolate { log: "{}".into() };
        assert_eq!(
            answer(&open("golden/metadata.pdf"), &query),
            Err("invalid-op-log".to_owned())
        );
    }

    #[test]
    fn the_outline_should_answer_the_sdks_node_shape() {
        let nodes = json(&open("corpus/outline.pdf"), &Query::Outline);
        let first = &nodes[0];
        assert_eq!(
            (
                first["id"].as_str().map(|id| id.starts_with('o')),
                first["title"].is_string(),
                first["open"].is_boolean(),
                first["bold"].is_boolean(),
                first["children"].is_array(),
                first["target"]["view"]["kind"].is_string(),
            ),
            (Some(true), true, true, true, true, true)
        );
    }

    #[test]
    fn a_document_without_an_outline_should_answer_none() {
        assert_eq!(
            answer(&open("golden/metadata.pdf"), &Query::Outline),
            Ok("[]".to_owned())
        );
    }

    #[test]
    fn a_named_destination_should_answer_its_target_or_null() {
        let doc = open("corpus/outline.pdf");
        let names = json(&doc, &Query::NamedDestinations);
        let name = names[0]["name"]
            .as_str()
            .expect("the fixture names a destination")
            .to_owned();
        let target = json(&doc, &Query::NamedDestination { name });
        assert_eq!(
            (target["page"].is_u64(), target["view"]["kind"].is_string()),
            (true, true)
        );
        assert_eq!(
            answer(
                &doc,
                &Query::NamedDestination {
                    name: "no such name".into()
                }
            ),
            Ok("null".to_owned())
        );
    }

    #[test]
    fn the_initial_view_should_answer_the_sdks_shape_and_follow_the_edits() {
        let mut doc = open("corpus/hello.pdf");
        let before = json(&doc, &Query::InitialView);
        assert_eq!(
            (
                before["open"]["kind"].as_str(),
                before["preferences"]["fitWindow"].as_bool()
            ),
            (Some("default"), Some(false))
        );
        let op: laminapdf::Op =
            serde_json::from_slice(&laminapdf_test_fixtures::fixture("ops/v1/set-initial-view.json")).expect("an op");
        doc.apply(vec![op]).expect("applies");
        let after = json(&doc, &Query::InitialView);
        assert_eq!(
            (
                after["open"]["kind"].as_str(),
                after["pageMode"].as_str(),
                after["pageLayout"].as_str(),
                after["preferences"]["fitWindow"].as_bool()
            ),
            (Some("page"), Some("outlines"), Some("oneColumn"), Some(true))
        );
    }

    #[test]
    fn the_attachments_should_answer_the_sdks_shape() {
        let files = json(&open("attachments/associated.pdf"), &Query::Attachments);
        let file = &files[0];
        assert_eq!(
            (
                file["id"].as_str().map(|id| id.starts_with('e')),
                file["hasChecksum"].is_boolean(),
                file["embedded"].is_boolean(),
                file["holders"][0]["kind"].is_string(),
            ),
            (Some(true), true, true, true)
        );
    }

    #[test]
    fn the_attachment_limit_should_answer_a_number_of_bytes() {
        let limit = json(&open("attachments/associated.pdf"), &Query::AttachmentLimit);
        assert!(limit.as_u64().is_some_and(|bytes| bytes > 0), "{limit}");
    }

    #[test]
    fn an_embedded_files_checksum_should_answer_its_verdict() {
        let doc = open("attachments/associated.pdf");
        let files = json(&doc, &Query::Attachments);
        let id = files[0]["id"].as_str().expect("has an ID").to_owned();
        let verdict = json(&doc, &Query::AttachmentChecksum { id });
        let expected = if files[0]["hasChecksum"] == true {
            "matches"
        } else {
            "absent"
        };
        assert_eq!(verdict.as_str(), Some(expected), "{verdict}");
    }

    #[test]
    fn a_checksum_of_something_that_is_not_an_attachment_should_be_refused() {
        let doc = open("attachments/associated.pdf");
        assert_eq!(
            (
                answer(&doc, &Query::AttachmentChecksum { id: "nonsense".into() }),
                answer(&doc, &Query::AttachmentChecksum { id: "e9999".into() }).is_err()
            ),
            (Err("invalid-argument".to_owned()), true)
        );
    }

    #[test]
    fn the_reflow_of_a_tagged_file_should_read_from_its_tags() {
        let reflow = json(&open("golden/tagged-report.pdf"), &Query::Reflow);
        assert_eq!(
            (&reflow["available"], &reflow["source"]),
            (&Value::Bool(true), &Value::from("tags")),
            "{reflow}"
        );
    }

    #[test]
    fn the_reflow_of_an_untagged_file_should_be_approximate() {
        let reflow = json(&open("reading-order/two-columns-reversed.pdf"), &Query::Reflow);
        assert_eq!(reflow["source"], "approximate", "{reflow}");
    }

    #[test]
    fn the_metadata_should_answer_the_authors_with_the_edits_so_far() {
        let metadata = json(&open("golden/metadata.pdf"), &Query::Metadata);
        assert!(
            metadata["authors"]
                .as_array()
                .is_some_and(|authors| authors.iter().any(|a| a.as_str() == Some("Ada Lovelace"))),
            "{metadata}"
        );
    }

    #[test]
    fn the_xmp_packet_should_answer_its_status() {
        let packet = json(&open("golden/metadata.pdf"), &Query::XmpPacket);
        assert_eq!(packet["status"].as_str(), Some("parsed"), "{packet}");
        assert!(
            packet["xml"].as_str().is_some_and(|xml| xml.contains("Ada Lovelace")),
            "{packet}"
        );
    }

    #[test]
    fn the_navigation_reads_should_work_on_a_signed_file() {
        let doc = open("signed/certified-p1.pdf");
        for query in [
            Query::Outline,
            Query::NamedDestinations,
            Query::InitialView,
            Query::Attachments,
            Query::XmpPacket,
        ] {
            assert!(answer(&doc, &query).is_ok(), "{query:?}");
        }
    }
}
