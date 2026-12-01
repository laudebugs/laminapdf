//! The sanitiser's third review (E11d): targets of internal action types that leave the file in
//! ways the first check missed, the cost of checking many links that share one target, an XMP
//! packet referenced twice, rich media in a direct annotation, reference counts through nested
//! arrays, duplicate parent-tree keys, and coalesced sanitises.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

use crate::common::{classic_with_root, open};
use laminapdf_model::{Action, TargetCheck};
use laminapdf_ops::{Document, Origin, Sanitise, SanitiseReport, StripActiveContent, StripAnnotations, StripMetadata};

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// A one-page file whose page lists one link with `/A action`, then `more` objects from 5.
fn link(action: &str, more: &[&str]) -> Document {
    let annot = format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A {action} >>");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>",
        annot.as_str(),
    ];
    objects.extend_from_slice(more);
    open(&classic_with_root(&objects, ""))
}

/// The disclosure scan (what `laminapdf reveal` reads) counts the link's action, and the strip
/// takes its `/A`.
fn flagged_and_removed(action: &str, more: &[&str]) {
    let mut doc = link(action, more);
    assert!(
        doc.disclosure().unwrap().actions.iter().any(Action::is_active_content),
        "reveal flags {action}"
    );
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("A"), "{action}");
}

/// F1: an `/EF` on the action, or an empty one on its file specification, embeds nothing.
#[test]
fn an_empty_or_misplaced_ef_hides_no_target() {
    for action in [
        "<< /S /GoToE /F (evil.pdf) /EF << >> /D [0 /Fit] >>",
        "<< /S /Thread /F (evil.pdf) /EF << >> /D 0 >>",
        "<< /S /GoToE /F << /Type /Filespec /F (evil.pdf) /EF << >> >> /D [0 /Fit] >>",
        "<< /S /GoToE /F << /Type /Filespec /F (evil.pdf) /EF << /F (not-a-stream) >> >> /D [0 /Fit] >>",
    ] {
        flagged_and_removed(action, &[]);
    }
}

/// F2: a media clip whose data is a file specification string (a UNC path leaks credentials).
#[test]
fn a_media_clip_string_target_leaves_the_file() {
    flagged_and_removed(
        r"<< /S /Rendition /OP 0 /R << /S /MR /C << /S /MCD /CT (video/mp4) /D (\\\\attacker\\share\\x.mp4) >> >> >>",
        &[],
    );
}

/// F3: a selector rendition's choices are an array, direct or indirect.
#[test]
fn a_selector_rendition_array_is_followed() {
    flagged_and_removed(
        "<< /S /Rendition /OP 0 /R << /S /SR /R [ << /S /MR /C << /S /MCD /D << /FS /URL /F (http://example.com/x) >> >> >> ] >> >>",
        &[],
    );
    flagged_and_removed(
        "<< /S /Rendition /OP 0 /R << /S /SR /R 5 0 R >> >>",
        &["[ << /S /MR /C << /S /MCD /D << /FS /URL /F (http://example.com/x) >> >> >> ]"],
    );
}

/// F4: the platform file names of a file specification.
#[test]
fn platform_file_names_leave_the_file() {
    flagged_and_removed(
        r"<< /S /GoToE /F << /Type /Filespec /Unix (/tmp/evil.pdf) /DOS (C:\\evil.pdf) >> /D [0 /Fit] >>",
        &[],
    );
}

/// F5: many actions sharing one target, which holds a big array, are checked once: the steps
/// the check takes stay near the target's size plus one per action, not their product.
#[test]
fn a_shared_target_is_checked_once() {
    // An array under a key the check follows, which it reads item by item.
    let numbers = "0 ".repeat(10_000);
    let target = format!("<< /Type /Filespec /F (a.pdf) /EF << /F 6 0 R >> /UF [{numbers}] >>");
    let stream = "<< /Length 1 >> stream\nx\nendstream";
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_owned(),
        target,
        "<< /Type /Annot >>".to_owned(),
        stream.to_owned(),
    ];
    let actions: u32 = 5_000;
    for _ in 0..actions {
        objects.push("<< /S /GoToE /F 4 0 R /D [0 /Fit] >>".to_owned());
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let doc = open(&classic_with_root(&refs, ""));
    let mut check = TargetCheck::new();
    for n in 0..actions {
        let action = doc.object(7 + n).unwrap();
        assert!(
            !doc.action_reaches_outside(action.as_dict().unwrap(), &mut check)
                .unwrap()
        );
    }
    assert!(
        check.steps() < 10_000 + 20 * u64::from(actions),
        "{} steps",
        check.steps()
    );
}

/// F6: an XMP stream without `/Type /Metadata`, referenced from a second key too: the op fails
/// rather than ship it.
#[test]
fn an_xmp_stream_named_twice_is_not_shipped() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /Metadata 4 0 R /Foo 4 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            "<< /Subtype /XML /Length 22 >> stream\n<x:xmpmeta>LEAK</x:x>\nendstream",
        ],
        "",
    ));
    let err = doc.apply_all(Origin::Local, [StripMetadata::new().into()]).unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete");
}

/// F7 (a): rich media in a direct annotation is seen by the disclosure scan.
#[test]
fn direct_rich_media_is_seen() {
    let doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [<< /Subtype /RichMedia /Rect [0 0 1 1] /RichMediaContent << >> >>] >>",
        ],
        "",
    ));
    assert_eq!(doc.disclosure().unwrap().active_holders, [3]);
}

/// F7 (b): an action of a type no one knows counts as active content, as the strip removes it.
#[test]
fn an_unknown_action_type_is_flagged_and_removed() {
    flagged_and_removed("<< /S /SomethingNew >>", &[]);
}

/// F9: a reference inside an array inside an array keeps its object.
#[test]
fn a_reference_in_a_nested_array_counts() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /Foo [[4 0 R]] >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Thumb 4 0 R >>",
            "<< /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Length 1 >> stream\nA\nendstream",
        ],
        "",
    ));
    sanitise(&mut doc, StripMetadata::new());
    assert!(doc.object_numbers().any(|n| n == 4));
}

/// F11: a parent tree that lists a key twice: the first entry is the one a removal untags.
#[test]
fn a_duplicate_parent_tree_key_resolves_to_the_first() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 5 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>",
            "<< /Type /Annot /Subtype /Text /Rect [0 0 1 1] /StructParent 0 >>",
            "<< /Type /StructTreeRoot /K [7 0 R 8 0 R] /ParentTree 6 0 R >>",
            "<< /Nums [0 7 0 R 0 8 0 R] >>",
            "<< /Type /StructElem /S /Annot /P 5 0 R /K [<< /Type /OBJR /Obj 4 0 R >> 9] >>",
            "<< /Type /StructElem /S /Annot /P 5 0 R /K [10] >>",
        ],
        "",
    ));
    sanitise(&mut doc, StripAnnotations::new());
    let first = doc.object(7).unwrap();
    let kids = first.as_dict().unwrap().get("K").unwrap().as_array().unwrap().to_vec();
    assert_eq!(kids, [laminapdf_cos::Object::Integer(9)]);
}

/// F12: two sanitises coalesced under one key are one undo step, which forgets both.
#[test]
fn coalesced_sanitises_are_forgotten_by_one_undo() {
    let mut doc = open(&crate::common::fixture("sanitise/hidden-everything.pdf"));
    // An edit of its own, so the document stays dirty after the undo.
    let label = laminapdf_ops::SetMetadata::new(laminapdf_ops::MetadataPatch::new().subject(Some("x")), None);
    doc.apply_all(Origin::Local, [label.into()]).unwrap();
    for category in [
        laminapdf_ops::SanitiseCategory::Metadata,
        laminapdf_ops::SanitiseCategory::Annotations,
    ] {
        doc.transact_coalescing("sanitise", |tx| {
            tx.apply(Sanitise::new(vec![category]))?;
            Ok(())
        })
        .unwrap();
    }
    doc.undo().unwrap();
    assert!(doc.pending_changes().sanitised().is_empty());
    assert!(!doc.pending_changes().requires_rewrite());
}
