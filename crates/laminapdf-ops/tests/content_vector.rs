//! `EditContent`'s edits to vector objects (todo E7h, B.07, B.11): the points of a path, its
//! paint, the clip around an object and the mask on one.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::{classic, fixture, open, stream_body};
use laminapdf_content::{ContentObjectKind, ContentOps, ContentOwner, interpret_page};
use laminapdf_cos::Object;
use laminapdf_model::{PageId, RectPt};
use laminapdf_ops::{
    AnnotColor, ContentEdit, Document, EditContent, Error, LineSetting, ObjectRef, Op, Origin, Outline, OutlineStep,
    PaintSetting, StrokeDash,
};
use laminapdf_save::{Save, SaveOptions};

/// A blue square, an image with a soft mask, a clip with a red square under it, and a green
/// square drawn under a soft mask a graphics state sets.
const CONTENT: &[u8] = b"0 0 1 rg 10 10 50 50 re f\n\
q 40 0 0 40 100 100 cm /Im1 Do Q\n\
q 0 0 100 100 re W n 1 0 0 rg 20 20 30 30 re f Q\n\
/GS1 gs 0 1 0 rg 70 70 20 20 re f\n";

/// Two 200 × 200 pages that draw the same masked image (object 7, its mask 8).
fn masked() -> Document {
    let image = stream_body(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /SMask 8 0 R",
        b"\x80",
    );
    let mask = stream_body(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8",
        b"\xff",
    );
    let group = stream_body("/Type /XObject /Subtype /Form /BBox [0 0 200 200]", b"");
    let first = stream_body("", CONTENT);
    let second = stream_body("", b"q 40 0 0 40 100 100 cm /Im1 Do Q\n");
    let resources = "/Resources << /XObject << /Im1 7 0 R >> /ExtGState << /GS1 << /SMask << /Type /Mask /S /Alpha /G 9 0 R >> >> >> >>";
    let page = |contents: u8| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents {contents} 0 R {resources} >>")
    };
    let (a, b) = (page(5), page(6));
    let objects: [&[u8]; 9] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        a.as_bytes(),
        b.as_bytes(),
        &first,
        &second,
        &image,
        &mask,
        &group,
    ];
    open(&classic(&objects, "<< /Size 10 /Root 1 0 R >>"))
}

fn page(doc: &Document, index: usize) -> PageId {
    doc.pages().unwrap().get(index).unwrap().id().clone()
}

/// The page's objects as an editor lists them: kind, lasting name and box.
fn objects(doc: &Document, index: usize) -> Vec<(ContentObjectKind, ObjectRef, Option<RectPt>)> {
    let pages = doc.pages().unwrap();
    let page = pages.get(index).unwrap();
    let mut ir = ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())).unwrap();
    interpret_page(doc, &page, &mut ir.recorder(page.frame().unwrap())).unwrap();
    ir.objects()
        .iter()
        .map(|o| (o.kind(), ObjectRef::from(&ir.reference(o.id()).unwrap()), o.bounds()))
        .collect()
}

fn object(doc: &Document, index: usize, ordinal: usize) -> ObjectRef {
    objects(doc, index)[ordinal].1
}

fn edit(
    doc: &mut Document,
    index: usize,
    edits: impl FnOnce(&Document) -> Vec<ContentEdit>,
) -> laminapdf_ops::Result<()> {
    let op = EditContent::new(page(doc, index), edits(doc));
    doc.apply_all(Origin::Local, [Op::from(op)]).map(drop)
}

fn content_of(doc: &Document, index: usize) -> String {
    let pages = doc.pages().unwrap();
    String::from_utf8(doc.page_content(pages.get(index).unwrap().cos()).unwrap()).unwrap()
}

fn xobject_names(doc: &Document, index: usize) -> Vec<String> {
    let pages = doc.pages().unwrap();
    let resources = pages.get(index).unwrap().cos().resources_dict().cloned().unwrap();
    let xobjects = doc.deref(resources.get("XObject").unwrap()).unwrap();
    match &*xobjects {
        Object::Dict(d) => d
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(k.as_bytes()).into_owned())
            .collect(),
        _ => Vec::new(),
    }
}

/// The image the page draws under `name`: whether it has a soft mask.
fn has_soft_mask(doc: &Document, index: usize, name: &str) -> bool {
    let pages = doc.pages().unwrap();
    let resources = pages.get(index).unwrap().cos().resources_dict().cloned().unwrap();
    let xobjects = doc.deref(resources.get("XObject").unwrap()).unwrap();
    let image = doc.deref(xobjects.as_dict().unwrap().get(name).unwrap()).unwrap();
    match &*image {
        Object::Stream(s) => s.dict.contains_key("SMask"),
        _ => false,
    }
}

fn triangle() -> Outline {
    Outline::new(vec![
        OutlineStep::Move([100.0, 20.0]),
        OutlineStep::Line([140.0, 20.0]),
        OutlineStep::Line([120.0, 60.0]),
        OutlineStep::Close,
    ])
}

#[test]
fn the_fixture_should_hold_the_paths_the_edits_work_on() {
    use ContentObjectKind as K;
    let kinds: Vec<_> = objects(&masked(), 0).into_iter().map(|(k, ..)| k).collect();
    assert_eq!(kinds, [K::Path, K::Image, K::Path, K::Path, K::Path]);
}

#[test]
fn editing_a_path_should_move_its_box_and_leave_the_other_objects_alone() {
    let mut doc = masked();
    let before = objects(&doc, 0);
    edit(&mut doc, 0, |doc| {
        vec![ContentEdit::EditPath {
            object: object(doc, 0, 0),
            path: triangle(),
        }]
    })
    .unwrap();
    let after = objects(&doc, 0);
    let (moved, rest) = (after[0].2.unwrap(), &after[1..]);
    assert_eq!((moved.x0.get(), moved.x1.get()), (100.0, 140.0));
    assert_eq!(
        rest.iter().map(|o| o.2).collect::<Vec<_>>(),
        before[1..].iter().map(|o| o.2).collect::<Vec<_>>()
    );
}

#[test]
fn editing_a_path_that_the_page_names_stale_should_fail_without_changing_the_page() {
    let mut doc = masked();
    let stale = ObjectRef::new(0, 1);
    let before = content_of(&doc, 0);
    let result = edit(&mut doc, 0, |_| {
        vec![ContentEdit::EditPath {
            object: stale,
            path: triangle(),
        }]
    });
    assert!(
        matches!(result, Err(Error::ContentObjectStale { ordinal: 0 })),
        "{result:?}"
    );
    assert_eq!(content_of(&doc, 0), before);
}

#[test]
fn an_outline_that_starts_with_a_line_should_be_refused() {
    let mut doc = masked();
    let result = edit(&mut doc, 0, |doc| {
        vec![ContentEdit::EditPath {
            object: object(doc, 0, 0),
            path: Outline::new(vec![OutlineStep::Line([1.0, 1.0]), OutlineStep::Line([2.0, 2.0])]),
        }]
    });
    assert!(matches!(result, Err(Error::InvalidOp(_))), "{result:?}");
}

#[test]
fn editing_the_points_of_an_image_should_be_refused() {
    let mut doc = masked();
    let result = edit(&mut doc, 0, |doc| {
        vec![ContentEdit::EditPath {
            object: object(doc, 0, 1),
            path: triangle(),
        }]
    });
    assert!(matches!(result, Err(Error::InvalidOp(_))), "{result:?}");
}

#[test]
fn setting_the_paint_should_recolour_the_path_without_moving_it() {
    let mut doc = masked();
    let before = objects(&doc, 0);
    edit(&mut doc, 0, |doc| {
        vec![ContentEdit::SetPaint {
            object: object(doc, 0, 0),
            fill: Some(PaintSetting::Colour(AnnotColor::Rgb(1.0, 0.5, 0.0))),
            stroke: Some(PaintSetting::Colour(AnnotColor::Gray(0.0))),
            line: Some(LineSetting::new().with_width(3.0).with_dash(StrokeDash::Dashed)),
        }]
    })
    .unwrap();
    let content = content_of(&doc, 0);
    assert!(content.contains("1 0.5 0 rg"), "{content}");
    assert!(content.contains("3 w"), "{content}");
    assert!(content.contains("[9 9] 0 d"), "{content}");
    // A stroke on a path that was only filled now paints both.
    assert!(content.contains("\nB\n"), "{content}");
    let after = objects(&doc, 0);
    // The box now holds the 3-point stroke, half of it outside the fill.
    assert_eq!(after[0].2.unwrap().x0.get(), before[0].2.unwrap().x0.get() - 1.5);
    assert_eq!(
        after[1..].iter().map(|o| o.2).collect::<Vec<_>>(),
        before[1..].iter().map(|o| o.2).collect::<Vec<_>>()
    );
}

#[test]
fn a_paint_that_sets_nothing_should_be_refused() {
    let mut doc = masked();
    let result = edit(&mut doc, 0, |doc| {
        vec![ContentEdit::SetPaint {
            object: object(doc, 0, 0),
            fill: None,
            stroke: None,
            line: None,
        }]
    });
    assert!(matches!(result, Err(Error::InvalidOp(_))), "{result:?}");
}

#[test]
fn a_colour_outside_zero_to_one_should_be_refused() {
    let mut doc = masked();
    let result = edit(&mut doc, 0, |doc| {
        vec![ContentEdit::SetPaint {
            object: object(doc, 0, 0),
            fill: Some(PaintSetting::Colour(AnnotColor::Gray(1.5))),
            stroke: None,
            line: None,
        }]
    });
    assert!(matches!(result, Err(Error::InvalidOp(_))), "{result:?}");
}

#[test]
fn clipping_an_image_to_a_path_should_write_the_clip_in_the_images_own_space() {
    let mut doc = masked();
    edit(&mut doc, 0, |doc| {
        vec![ContentEdit::SetClip {
            object: object(doc, 0, 1),
            clip: Some(Outline::new(vec![
                OutlineStep::Move([100.0, 40.0]),
                OutlineStep::Line([120.0, 40.0]),
                OutlineStep::Line([120.0, 60.0]),
                OutlineStep::Close,
            ])),
        }]
    })
    .unwrap();
    let content = content_of(&doc, 0);
    // Page point (100, 40) is user point (100, 160), which is (0, 1.5) in the image's space.
    assert!(content.contains("0 1.5 m"), "{content}");
    assert!(content.contains("W\nn\n/Im1 Do"), "{content}");
}

#[test]
fn releasing_the_clip_should_leave_the_clipped_object_and_its_paint_in_place() {
    let mut doc = masked();
    let clipped = object(&doc, 0, 3);
    edit(&mut doc, 0, |_| {
        vec![ContentEdit::SetClip {
            object: clipped,
            clip: None,
        }]
    })
    .unwrap();
    let content = content_of(&doc, 0);
    assert!(!content.contains(" W"), "{content}");
    assert!(content.contains("1 0 0 rg"), "{content}");
}

#[test]
fn releasing_a_clip_that_nothing_set_should_be_refused() {
    let mut doc = masked();
    let result = edit(&mut doc, 0, |doc| {
        vec![ContentEdit::SetClip {
            object: object(doc, 0, 0),
            clip: None,
        }]
    });
    assert!(matches!(result, Err(Error::InvalidOp(_))), "{result:?}");
}

#[test]
fn removing_an_images_mask_should_copy_the_image_and_leave_the_other_pages_alone() {
    let mut doc = masked();
    edit(&mut doc, 0, |doc| {
        vec![ContentEdit::RemoveMask {
            object: object(doc, 0, 1),
        }]
    })
    .unwrap();
    // The first page draws a copy without the mask; the second still draws the original.
    let names = xobject_names(&doc, 0);
    assert_eq!(names.len(), 1, "{names:?}");
    assert_ne!(names[0], "Im1");
    assert!(!has_soft_mask(&doc, 0, &names[0]));
    assert!(has_soft_mask(&doc, 1, "Im1"));
}

#[test]
fn removing_a_soft_mask_a_graphics_state_sets_should_draw_the_object_under_none() {
    let mut doc = masked();
    edit(&mut doc, 0, |doc| {
        vec![ContentEdit::RemoveMask {
            object: object(doc, 0, 4),
        }]
    })
    .unwrap();
    let content = content_of(&doc, 0);
    assert!(content.contains("/GS1 gs"), "the original gs stays: {content}");
    assert!(content.contains("q\n/Gs1 gs"), "{content}");
}

#[test]
fn removing_a_mask_from_an_object_without_one_should_be_refused() {
    let mut doc = masked();
    let result = edit(&mut doc, 0, |doc| {
        vec![ContentEdit::RemoveMask {
            object: object(doc, 0, 0),
        }]
    });
    assert!(matches!(result, Err(Error::InvalidOp(_))), "{result:?}");
}

fn saved(doc: &mut Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save(&mut out, &SaveOptions::default()).unwrap();
    out
}

#[test]
fn undoing_each_edit_should_leave_the_overlay_empty_and_the_save_unchanged() {
    let object_edits: [fn(&Document) -> ContentEdit; 4] = [
        |doc| ContentEdit::EditPath {
            object: object(doc, 0, 0),
            path: triangle(),
        },
        |doc| ContentEdit::SetPaint {
            object: object(doc, 0, 0),
            fill: Some(PaintSetting::None),
            stroke: None,
            line: None,
        },
        |doc| ContentEdit::SetClip {
            object: object(doc, 0, 3),
            clip: None,
        },
        |doc| ContentEdit::RemoveMask {
            object: object(doc, 0, 1),
        },
    ];
    for make in object_edits {
        let mut doc = masked();
        let before = saved(&mut masked());
        edit(&mut doc, 0, |doc| vec![make(doc)]).unwrap();
        assert!(doc.is_dirty());
        doc.undo().unwrap();
        assert!(!doc.is_dirty());
        assert_eq!(saved(&mut doc), before);
    }
}

/// The frozen wire samples (`fixtures/ops/v1/`), written for [`masked`]'s first page, apply.
#[test]
fn the_frozen_samples_apply_to_the_page_they_were_written_for() {
    for name in ["edit-path", "set-paint", "set-clip", "release-clip", "remove-mask"] {
        let mut doc = masked();
        let op: Op = serde_json::from_slice(&fixture(&format!("ops/v1/{name}.json"))).unwrap();
        let Op::EditContent(ref edit) = op else {
            panic!("{name} is not an editContent op: {op:?}");
        };
        let refs: Vec<ObjectRef> = objects(&doc, 0).into_iter().map(|(_, r, _)| r).collect();
        assert!(
            edit.edits.iter().all(|e| refs.contains(&e.object())),
            "{name}: {refs:?}"
        );
        doc.apply_all(Origin::Local, [op])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
