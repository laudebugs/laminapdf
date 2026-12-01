//! The sanitiser on large files and on what an action can reach (E11d, second review): many
//! internal links or bookmarks, a big structure tree, actions whose targets leave the file
//! whatever their type, metadata keys that point at objects something else uses, many comments,
//! and reports of two strip ops in one transaction.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

use crate::common::{classic_with_root, open};
use laminapdf_ops::{
    Document, Origin, RemovedKind, Sanitise, SanitiseReport, StripActiveContent, StripAnnotations, StripMetadata,
};

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// A one-page file whose page lists `annots` and whose catalog has `catalog` added, then `more`.
fn file(catalog: &str, annots: &[String], more: Vec<String>) -> Document {
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [{}] >>",
            annots.join(" ")
        ),
    ];
    objects.extend(more);
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    open(&classic_with_root(&refs, ""))
}

/// R1: more internal links than the disclosure scan lists: nothing outward, so the strip succeeds.
#[test]
fn ten_thousand_internal_links_are_no_residue() {
    let n = 10_050;
    let annots: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + i)).collect();
    let more = (0..n)
        .map(|_| "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /GoTo /D [3 0 R /Fit] >> >>".to_owned())
        .collect();
    let mut doc = file("", &annots, more);
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert_eq!(report.active_content, Vec::new());
}

/// R1: more bookmarks than the outline walk reads.
#[test]
fn a_hundred_thousand_bookmarks_are_no_residue() {
    let n = 100_001_u32;
    let first = 5;
    let mut more = vec![format!(
        "<< /Type /Outlines /First {first} 0 R /Last {} 0 R /Count {n} >>",
        first + n - 1
    )];
    for i in 0..n {
        let next = if i + 1 < n {
            format!("/Next {} 0 R", first + i + 1)
        } else {
            String::new()
        };
        more.push(format!(
            "<< /Title (b) /Parent 4 0 R {next} /A << /S /GoTo /D [3 0 R /Fit] >> >>"
        ));
    }
    let mut doc = file("/Outlines 4 0 R", &[], more);
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert_eq!(report.active_content, Vec::new());
}

/// R2: a big structure tree is ordinary work, not a limit.
#[test]
fn a_structure_tree_of_four_hundred_thousand_elements_sanitises() {
    let n = 400_000_u32;
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + i)).collect();
    let mut more = vec![format!("<< /Type /StructTreeRoot /K [{}] >>", kids.join(" "))];
    // Each element as a tagged page's are: its page, marked-content kids and attributes.
    more.extend((0..n).map(|_| {
        "<< /Type /StructElem /S /P /P 4 0 R /Pg 3 0 R /K [0 1 2 3 4 5] /A << /O /Layout /Placement /Block >> >>"
            .to_owned()
    }));
    let mut doc = file("/StructTreeRoot 4 0 R", &[], more);
    sanitise(&mut doc, Sanitise::all());
}

/// R3: actions whose type looks internal but whose target is another file or the web, and a
/// named action no standard defines. Each goes, and the disclosure scan counts each first.
#[test]
fn actions_that_reach_outside_the_file_go_whatever_their_type() {
    let actions = [
        "<< /S /Thread /F (other.pdf) /D 0 >>",
        "<< /S /GoToE /F (other.pdf) /D [0 /Fit] /T << /R /C /N (x) >> >>",
        "<< /S /Rendition /OP 0 /R << /S /MR /C << /S /MCD /D << /FS /URL /F (http://example.com/x) >> >> >> >>",
        "<< /S /Movie /T (clip) /Annotation << /Movie << /F (http://example.com/clip.mov) >> >> >>",
        "<< /S /Sound /Sound << /F (http://example.com/a.wav) /R 8000 /Length 0 >> >>",
        "<< /S /Named /N /Print >>",
    ];
    for action in actions {
        let annot = format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A {action} >>");
        let mut doc = file("", &["4 0 R".to_owned()], vec![annot]);
        assert!(
            doc.disclosure()
                .unwrap()
                .actions
                .iter()
                .any(laminapdf_model::Action::is_active_content),
            "the scan counts {action}"
        );
        let report = sanitise(&mut doc, StripActiveContent::new());
        assert_eq!(report.active_content.len(), 1, "{action}");
        assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("A"), "{action}");
    }
}

/// R3: internal moves stay.
#[test]
fn page_moves_stay() {
    for action in [
        "<< /S /Named /N /NextPage >>",
        "<< /S /GoTo /D [3 0 R /Fit] >>",
        "<< /S /GoToE /D [0 /Fit] /T << /R /C /N (x) >> >>",
    ] {
        let annot = format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A {action} >>");
        let mut doc = file("", &["4 0 R".to_owned()], vec![annot]);
        let report = sanitise(&mut doc, StripActiveContent::new());
        assert_eq!(report.active_content, Vec::new(), "{action}");
    }
}

/// R3: a rich-media annotation's content (its assets hold the scripts and the Flash) goes, and
/// the disclosure scan counts it.
#[test]
fn rich_media_content_goes() {
    let annot = "<< /Type /Annot /Subtype /RichMedia /Rect [0 0 1 1] \
        /RichMediaContent << /Assets << /Names [(a.js) 5 0 R] >> >> \
        /RichMediaSettings << /Activation << /Condition /PO >> >> >>";
    let mut doc = file(
        "",
        &["4 0 R".to_owned()],
        vec![
            annot.to_owned(),
            "<< /Type /Filespec /F (a.js) /EF << /F 6 0 R >> >>".to_owned(),
            "<< /Length 4 >> stream\nLEAK\nendstream".to_owned(),
        ],
    );
    assert_eq!(doc.disclosure().unwrap().active_holders, [4]);
    sanitise(&mut doc, StripActiveContent::new());
    let annot = doc.object(4).unwrap();
    let annot = annot.as_dict().unwrap();
    assert!(!annot.contains_key("RichMediaContent") && !annot.contains_key("RichMediaSettings"));
}

/// R4: a page's `/Thumb` that is also the image the page draws: the key goes, the image stays.
#[test]
fn a_thumbnail_the_page_also_draws_stays() {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Thumb 4 0 R \
         /Resources << /XObject << /Im0 4 0 R >> >> >>"
            .to_owned(),
    ];
    objects.push(
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Length 1 >> stream\nA\nendstream"
            .to_owned(),
    );
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let mut doc = open(&classic_with_root(&refs, ""));
    sanitise(&mut doc, StripMetadata::new());
    assert!(doc.object_numbers().any(|n| n == 4), "the image stays");
    assert!(!doc.object(3).unwrap().as_dict().unwrap().contains_key("Thumb"));
}

/// R4: a malformed `/Metadata` that names the page tree: the key goes, the pages stay.
#[test]
fn a_metadata_key_naming_the_page_tree_deletes_nothing() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /Font << /F1 4 0 R >> >> >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Metadata 2 0 R >>",
        ],
        "",
    ));
    sanitise(&mut doc, StripMetadata::new());
    assert_eq!(doc.pages().unwrap().len(), 1);
}

/// R5: many comments are removed in time linear in their number (the test would pass nextest's
/// timeout only so: at this size a quadratic removal takes minutes).
#[test]
fn a_hundred_thousand_comments_go() {
    let n = 100_000;
    let annots: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + i)).collect();
    let more = (0..n)
        .map(|_| "<< /Type /Annot /Subtype /Text /Rect [0 0 1 1] /Contents (x) >>".to_owned())
        .collect();
    let mut doc = file("", &annots, more);
    let report = sanitise(&mut doc, StripAnnotations::new());
    assert_eq!(report.annotations.len(), n);
}

/// R6: two strip ops in one transaction keep both reports' history.
#[test]
fn two_strip_ops_in_one_transaction_keep_the_trailer_entries() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            "<< /Author (x) >>",
        ],
        "/Info2 4 0 R",
    ));
    let applied = doc
        .apply_all(
            Origin::Local,
            [StripMetadata::new().into(), StripAnnotations::new().into()],
        )
        .unwrap();
    let report = applied.sanitised.unwrap();
    assert!(report.history.iter().any(|r| r.kind == RemovedKind::TrailerEntry));
}

/// R7: undoing a metadata strip with an earlier edit pending leaves nothing of the strip in the
/// pending changes.
#[test]
fn undoing_a_strip_forgets_its_categories() {
    let mut doc = crate::common::corpus("hello.pdf");
    let title = laminapdf_ops::SetMetadata::new(laminapdf_ops::MetadataPatch::new().title(Some("x")), None);
    doc.apply_all(Origin::Local, [title.into()]).unwrap();
    doc.apply_all(Origin::Local, [StripMetadata::new().into()]).unwrap();
    doc.undo().unwrap();
    assert!(doc.pending_changes().sanitised().is_empty());
    assert!(!doc.pending_changes().requires_rewrite());
}

/// R4: a `/Metadata` key whose one reference is to something that isn't a metadata stream: the
/// key goes, the object isn't deleted (the rewrite drops it when nothing else names it).
#[test]
fn a_metadata_key_naming_something_else_deletes_only_the_key() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Metadata 4 0 R >>",
            "<< /Kind /NotMetadata >>",
        ],
        "",
    ));
    sanitise(&mut doc, StripMetadata::new());
    assert!(doc.object_numbers().any(|n| n == 4));
    assert!(!doc.object(3).unwrap().as_dict().unwrap().contains_key("Metadata"));
}
