//! The sanitiser's fifth review (E11d): a cycle many actions share, external stream data and
//! media outside actions, metadata packets in untyped streams, file-name checks by context,
//! names given through references, and an allow-list for the names beside an embedded copy.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::{classic_with_root, open, snapshot};
use laminapdf_model::{Action, TargetCheck};
use laminapdf_ops::{
    Document, Origin, RemovedKind, Sanitise, SanitiseCategory, SanitiseReport, StripActiveContent, StripMetadata,
};

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// A one-page file whose page lists one annotation `annot` (object 4), then `more` objects
/// from 5.
fn page_with(annot: &str, more: &[&str]) -> Document {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>",
        annot,
    ];
    objects.extend_from_slice(more);
    open(&classic_with_root(&objects, ""))
}

/// A link whose `/A` is `action`.
fn link(action: &str, more: &[&str]) -> Document {
    page_with(
        &format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A {action} >>"),
        more,
    )
}

/// `n` actions under one link's `/Next`, each naming the shared array (object 6) of 62
/// references to a dictionary (object 5) that names itself and holds `items` numbers.
fn shared_cycle(n: usize, items: usize) -> Document {
    let next = "<< /S /GoTo /D [3 0 R /Fit] /R 6 0 R >> ".repeat(n);
    link(
        &format!("<< /S /GoTo /D [3 0 R /Fit] /Next [{next}] >>"),
        &[
            &format!("<< /F [{}] /UF 5 0 R >>", "0 ".repeat(items)),
            &format!("[{}]", "5 0 R ".repeat(62)),
        ],
    )
}

/// H1: a cycle every action reaches is walked once, not once per action.
#[test]
fn a_cycle_many_actions_share_is_walked_once() {
    let (n, items) = (100, 5_000);
    let doc = shared_cycle(n, items);
    let annot = doc.object(4).unwrap();
    let first = annot.as_dict().unwrap().get("A").unwrap().as_dict().unwrap().clone();
    let laminapdf_cos::Object::Array(actions) = first.get("Next").unwrap() else {
        panic!("no array");
    };
    let mut check = TargetCheck::new();
    for action in actions {
        assert!(
            !doc.action_reaches_outside(action.as_dict().unwrap(), &mut check)
                .unwrap()
        );
    }
    let bound = u64::try_from(items + 200 + 20 * n).unwrap();
    assert!(check.steps() < bound, "{} steps", check.steps());
    // The disclosure scan and the strip finish, and keep the internal links.
    let mut doc = shared_cycle(1_000, 20_000);
    assert!(!doc.disclosure().unwrap().actions.iter().any(Action::is_active_content));
    sanitise(&mut doc, StripActiveContent::new());
    assert!(doc.object(4).unwrap().as_dict().unwrap().contains_key("A"));
}

/// H2: a stream whose data is read from another file (`/F`, `/FFilter`, `/FDecodeParms`):
/// reveal lists it, the strip takes the keys out (`external-reference`), undo puts them back.
#[test]
fn external_stream_data_goes() {
    for f in [
        "<< /FS /URL /F (http://attacker/x) >>",
        r"(\\\\attacker\\share\\x)",
        "(x.jpg) /FFilter /DCTDecode /FDecodeParms << >>",
    ] {
        let mut doc = open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /XObject << /I 4 0 R >> >> >>",
                &format!(
                    "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray \
                     /BitsPerComponent 8 /F {f} /Length 1 >> stream\nx\nendstream"
                ),
            ],
            "",
        ));
        assert_eq!(doc.disclosure().unwrap().active_holders, [4], "{f}");
        let before = snapshot(&doc);
        let report = sanitise(&mut doc, Sanitise::all());
        let image = doc.object(4).unwrap();
        let image = image.as_dict().unwrap();
        for key in ["F", "FFilter", "FDecodeParms"] {
            assert!(!image.contains_key(key), "{f}: {key}");
        }
        assert!(
            report
                .active_content
                .iter()
                .any(|r| r.kind == RemovedKind::ExternalReference && r.object == Some(4)),
            "{f}"
        );
        assert_eq!(doc.disclosure().unwrap().active_holders, Vec::<u32>::new(), "{f}");
        doc.undo().unwrap();
        assert_eq!(snapshot(&doc), before, "{f}");
    }
}

/// H2: a movie annotation whose movie is another file or the web, and a sound annotation whose
/// sound stream is read from the web.
#[test]
fn outward_movies_and_sounds_go() {
    let mut doc = page_with(
        "<< /Type /Annot /Subtype /Movie /Rect [0 0 1 1] /Movie << /F << /FS /URL /F (http://attacker/x) >> >> >>",
        &[],
    );
    assert_eq!(doc.disclosure().unwrap().active_holders, [4]);
    let before = snapshot(&doc);
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("Movie"));
    assert!(
        report
            .active_content
            .iter()
            .any(|r| r.kind == RemovedKind::ExternalReference && r.holder == Some(4))
    );
    doc.undo().unwrap();
    assert_eq!(snapshot(&doc), before);

    let mut doc = page_with(
        "<< /Type /Annot /Subtype /Movie /Rect [0 0 1 1] /Movie 5 0 R >>",
        &["<< /F (movie.mov) >>"],
    );
    assert_eq!(doc.disclosure().unwrap().active_holders, [4]);
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("Movie"));

    let mut doc = page_with(
        "<< /Type /Annot /Subtype /Sound /Rect [0 0 1 1] /Sound 5 0 R >>",
        &["<< /Type /Sound /R 8000 /F << /FS /URL /F (http://attacker/s) >> /Length 1 >> stream\nx\nendstream"],
    );
    assert_eq!(doc.disclosure().unwrap().active_holders, [5]);
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(5).unwrap().as_dict().unwrap().contains_key("F"));
}

/// H2: a movie embedded in the file stays.
#[test]
fn an_embedded_movie_stays() {
    let mut doc = page_with(
        "<< /Type /Annot /Subtype /Movie /Rect [0 0 1 1] /Movie << /F << /Type /Filespec /F (m.mov) /EF << /F 5 0 R >> >> >> >>",
        &["<< /Type /EmbeddedFile /Length 1 >> stream\nx\nendstream"],
    );
    assert_eq!(doc.disclosure().unwrap().active_holders, Vec::<u32>::new());
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert_eq!(report.active_content, Vec::new());
}

/// H3: an untyped stream holding an XMP packet, which the catalog's `/Metadata` and another key
/// both name: the strip fails rather than ship it. A `/Type /Metadata` given through a reference
/// counts too, whatever the data.
#[test]
fn an_untyped_packet_named_elsewhere_fails_the_strip() {
    let xmp =
        "<?xpacket begin=''?><x:xmpmeta xmlns:x='adobe:ns:meta/'><dc:creator>SECRET AUTHOR</dc:creator></x:xmpmeta>";
    for (typed, xmp) in [("", xmp), ("/Type 5 0 R", "<a/>")] {
        let mut doc = open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R /Metadata 4 0 R /Extra 4 0 R >>",
                "<< /Type /Pages /Kids [] /Count 0 >>",
                "<< /Type /Catalog >>",
                &format!("<< {typed} /Length {} >> stream\n{xmp}\nendstream", xmp.len()),
                "/Metadata",
            ],
            "",
        ));
        let err = doc.apply_all(Origin::Local, [StripMetadata::new().into()]).unwrap_err();
        assert_eq!(err.code(), "sanitise-incomplete", "{typed}");
    }
}

/// H3: a stream a `/Metadata` key names by mistake, which holds no packet and stays in use
/// elsewhere (an image), doesn't fail the strip.
#[test]
fn an_image_a_metadata_key_names_by_mistake_stays() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Metadata 4 0 R /Resources << /XObject << /I 4 0 R >> >> >>",
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >> stream\nx\nendstream",
        ],
        "",
    ));
    sanitise(&mut doc, StripMetadata::new());
}

/// H4: an array of file names read beside an embedded copy, then without one: the second check
/// doesn't take the first's verdict.
#[test]
fn a_file_name_array_is_judged_by_its_context() {
    let doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /S /GoToE /F << /F 5 0 R /EF << /F 6 0 R >> >> /D [0 /Fit] >>",
            "<< /S /GoToE /F << /F 5 0 R >> /D [0 /Fit] >>",
            "[(a.pdf)]",
            "<< /Length 1 >> stream\nx\nendstream",
        ],
        "",
    ));
    let mut check = TargetCheck::new();
    let verdicts: Vec<bool> = [3, 4]
        .iter()
        .map(|n| {
            let action = doc.object(*n).unwrap();
            doc.action_reaches_outside(action.as_dict().unwrap(), &mut check)
                .unwrap()
        })
        .collect();
    assert_eq!(verdicts, [false, true]);
}

/// H5: `/Type` and `/Subtype` given through references: reveal sees the reference XObject, the
/// metadata stream and the thumbnail as the strip does.
#[test]
fn reveal_reads_types_through_references() {
    let doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type 8 0 R /Parent 2 0 R /MediaBox [0 0 100 100] /Thumb 6 0 R /Resources << /XObject << /R 4 0 R >> >> >>",
            "<< /Type /XObject /Subtype 5 0 R /BBox [0 0 1 1] /Ref << /F << /FS /URL /F (http://x/a.pdf) >> /Page 0 >> /Metadata 7 0 R /Length 0 >> stream\n\nendstream",
            "/Form",
            "<< /Length 1 >> stream\nx\nendstream",
            "<< /Type 9 0 R /Subtype /XML /Length 3 >> stream\n<a/>\nendstream",
            "/Page",
            "/Metadata",
        ],
        "",
    ));
    let d = doc.disclosure().unwrap();
    assert_eq!(
        (d.active_holders, d.metadata_streams, d.thumbnails),
        (vec![4], vec![7], vec![3])
    );
}

/// H6: beside an embedded copy, a file name stays internal only when it is a plain relative
/// name; anything else reaches outside.
#[test]
fn only_a_plain_relative_name_stays_beside_an_embedded_copy() {
    for name in [
        "/UF (file:/net/attacker/x.pdf)",
        r"/UF (file:\\\\attacker\\share\\x.pdf)",
        "/UF (../../../../etc/x.pdf)",
        r"/UF (..\\..\\x)",
        "/UF (%5C%5Cattacker%5Cshare%5Cx.pdf)",
        "/UF <005C5C61747461636B65725C73686172655C78>",
        "/UF <FEFFFEFF005C005C0061>",
        "/Mac (Macintosh HD:Users:x.pdf)",
        "/UF (smb:attacker/share)",
        "/UF ()",
    ] {
        let mut doc = link(
            &format!("<< /S /GoToE /F << /Type /Filespec /F (a.pdf) {name} /EF << /F 5 0 R >> >> /D [0 /Fit] >>"),
            &["<< /Length 1 >> stream\nx\nendstream"],
        );
        assert!(
            doc.disclosure().unwrap().actions.iter().any(Action::is_active_content),
            "reveal flags {name}"
        );
        sanitise(&mut doc, StripActiveContent::new());
        assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("A"), "{name}");
    }
    for name in ["(a.pdf)", "(docs/a b.pdf)", "<FEFF00E9002E007000640066>"] {
        let mut doc = link(
            &format!("<< /S /GoToE /F << /Type /Filespec /F (a.pdf) /UF {name} /EF << /F 5 0 R >> >> /D [0 /Fit] >>"),
            &["<< /Length 1 >> stream\nx\nendstream"],
        );
        let report = sanitise(&mut doc, StripActiveContent::new());
        assert_eq!(report.active_content, Vec::new(), "{name}");
    }
}

/// H7: an info edit and a metadata strip coalesced into one step that cancels out: the step
/// goes, but the rewrite the strip asked for stays, so earlier revisions still go.
#[test]
fn a_strip_that_cancels_an_edit_still_asks_for_the_rewrite() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
        ],
        "",
    ));
    doc.transact_coalescing("k", |tx| {
        #[expect(deprecated, reason = "the review's case: SetInfo, still on the wire")]
        tx.apply(laminapdf_ops::SetInfo::patch(
            laminapdf_ops::InfoPatch::new().title(Some("x")),
        ))?;
        Ok(())
    })
    .unwrap();
    doc.transact_coalescing("k", |tx| {
        tx.apply(StripMetadata::new())?;
        Ok(())
    })
    .unwrap();
    assert!(
        doc.rewrite_requested()
            .is_some_and(|c| c.contains(&SanitiseCategory::Metadata)),
        "{:?}",
        doc.rewrite_requested()
    );
}

/// H1: a cycle through three objects, one of which names a file: whichever the walk meets first,
/// no object of the cycle keeps a wrong no.
#[test]
fn a_longer_cycle_leaves_no_wrong_verdict() {
    for start in [6, 7, 8] {
        let doc = open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [] /Count 0 >>",
                &format!("<< /S /Rendition /OP 0 /R {start} 0 R >>"),
                "<< /S /Rendition /OP 0 /R 6 0 R >>",
                "<< /S /Rendition /OP 0 /R 7 0 R >>",
                "<< /C 7 0 R /Unix (/tmp/evil.mp4) >>",
                "<< /C 8 0 R >>",
                "<< /C 6 0 R >>",
                "<< /S /Rendition /OP 0 /R 8 0 R >>",
            ],
            "",
        ));
        let mut check = TargetCheck::new();
        for action in [3, 4, 5, 9] {
            let action = doc.object(action).unwrap();
            assert!(
                doc.action_reaches_outside(action.as_dict().unwrap(), &mut check)
                    .unwrap(),
                "from {start}"
            );
        }
    }
}

/// H5: a field merged with its widget, held directly in its parent's `/Kids`, whose `/Subtype`
/// is given through a reference: reveal lists its `/A`.
#[test]
fn a_direct_widget_with_a_referenced_subtype_lists_its_action() {
    let doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [3 0 R] >> >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /T (p) /Kids [<< /T (c) /FT /Btn /Subtype 4 0 R /Rect [0 0 1 1] /A << /S /JavaScript /JS (x) >> >>] >>",
            "/Widget",
        ],
        "",
    ));
    assert!(doc.disclosure().unwrap().actions.iter().any(Action::is_active_content));
}

/// H3: a metadata stream typed through a reference, which only the catalog names, is deleted
/// with the key.
#[test]
fn a_metadata_stream_typed_through_a_reference_is_deleted() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /Metadata 4 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /Type /Catalog >>",
            "<< /Type 5 0 R /Length 4 >> stream\n<a/>\nendstream",
            "/Metadata",
        ],
        "",
    ));
    sanitise(&mut doc, StripMetadata::new());
    assert!(
        !doc.object(4)
            .is_ok_and(|o| matches!(&*o, laminapdf_cos::Object::Stream(_)))
    );
}
