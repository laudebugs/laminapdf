//! References to things outside the file: output intents' profiles and OPI images named by
//! reference, file names that a system may read as another place, and metadata packets passed
//! off as another kind of stream.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

use crate::common::{classic, classic_with_root, open, stream_body};
use laminapdf_model::Action;
use laminapdf_ops::{Document, Origin, RemovedKind, SanitiseReport, StripActiveContent, StripMetadata};

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// Object `num` as it is written.
fn written(doc: &Document, num: u32) -> String {
    String::from_utf8_lossy(&doc.object(num).unwrap().to_bytes()).into_owned()
}

#[test]
fn profiles_and_images_named_by_reference_are_listed_and_go() {
    let image = String::from_utf8(stream_body(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 \
         /OPI << /2.0 << /Type /OPI /Version 2.0 /F (//host/high-res.tif) >> >>",
        b"x",
    ))
    .unwrap();
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /OutputIntents [<< /Type /OutputIntent /S /GTS_PDFX \
             /OutputConditionIdentifier (Press) /DestOutputProfileRef << /ProfileName (Press) \
             /URLs [<< /FS /URL /F (http://example.com/press.icc) >>] >> >>] >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /XObject << /Im 4 0 R >> >> >>",
            &image,
            // A key of the same name on something that is no XObject is left alone.
            "<< /OPI (mine) >>",
        ],
        "",
    ));
    assert_eq!(doc.disclosure().unwrap().active_holders, [1, 4]);
    let report = sanitise(&mut doc, StripActiveContent::new());
    let gone: Vec<(Option<u32>, Option<&str>)> = report
        .active_content
        .iter()
        .filter(|r| r.kind == RemovedKind::ExternalReference)
        .map(|r| (r.holder, r.subtype.as_deref()))
        .collect();
    assert_eq!(gone, [(Some(1), Some("DestOutputProfileRef")), (Some(4), Some("OPI"))]);
    assert!(!written(&doc, 1).contains("press.icc"), "{}", written(&doc, 1));
    assert!(written(&doc, 1).contains("(Press)"));
    assert!(!written(&doc, 4).contains("/OPI"), "{}", written(&doc, 4));
    assert!(written(&doc, 5).contains("(mine)"));
    assert_eq!(doc.disclosure().unwrap().active_holders, Vec::<u32>::new());
}

/// A link to an embedded copy that also names the file `name`.
fn embedded_go_to(name: &str) -> Document {
    use std::fmt::Write as _;
    let utf16 = name.encode_utf16().fold("<FEFF".to_owned(), |mut out, u| {
        write!(out, "{u:04X}").unwrap();
        out
    }) + ">";
    open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>",
            &format!(
                "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /GoToE /F << /Type /Filespec \
                 /F (a.pdf) /UF {utf16} /EF << /F 5 0 R >> >> /D [0 /Fit] >> >>"
            ),
            "<< /Length 1 >> stream\nx\nendstream",
        ],
        "",
    ))
}

fn reaches_outside(name: &str) -> bool {
    embedded_go_to(name)
        .disclosure()
        .unwrap()
        .actions
        .iter()
        .any(Action::is_active_content)
}

#[test]
fn look_alike_dots_tildes_and_escapes_and_device_names_reach_outside() {
    for name in [
        "\u{ff0e}\u{ff0e}/x.pdf",
        "a/\u{2025}/b.pdf",
        "a/\u{2024}\u{2024}/b.pdf",
        "a/\u{fe52}/b.pdf",
        "\u{ff5e}/x.pdf",
        "a\u{ff05}2e.pdf",
        "a%\u{ff12}\u{ff25}.pdf",
        "NUL",
        "con.txt",
        "sub/Com1.pdf",
        "LPT\u{b9}",
        "aux .pdf",
        "CONIN$",
    ] {
        assert!(reaches_outside(name), "{name:?}");
    }
}

#[test]
fn names_that_only_resemble_those_stay() {
    for name in [
        "notes\u{2026}.pdf",
        "1\u{ff5e}3.pdf",
        "\u{ff11}\u{ff12}.pdf",
        "COM10.pdf",
        "COM0.pdf",
        "console.pdf",
        "nul-report.pdf",
        "a.nul",
    ] {
        assert!(!reaches_outside(name), "{name:?}");
    }
}

/// One key a packet's stream carries doesn't pass it off as something else: the kind needs the
/// keys it can't do without.
#[test]
fn a_packet_passed_off_with_one_key_fails_the_strip() {
    let mut late = vec![b' '; 70 * 1024];
    late.extend_from_slice(b"<x:xmpmeta xmlns:x='adobe:ns:meta/'>SECRET</x:xmpmeta>");
    for dict in [
        "/Length1 0",
        "/Type /XRef",
        "/Type /ObjStm",
        "/Type /XObject",
        "/Type /Pattern",
        "/Subtype /Image",
        "/Subtype /Form",
        "/PatternType 1",
        "/FunctionType 4",
        "/ShadingType 4",
    ] {
        let stream = stream_body(dict, &late);
        let mut doc = open(&classic(
            &[
                b"<< /Type /Catalog /Pages 2 0 R /Metadata 3 0 R /Extra 3 0 R >>",
                b"<< /Type /Pages /Kids [] /Count 0 >>",
                &stream,
            ],
            "<< /Size 4 /Root 1 0 R >>",
        ));
        let err = doc.apply_all(Origin::Local, [StripMetadata::new().into()]).unwrap_err();
        assert_eq!(err.code(), "sanitise-incomplete", "{dict}");
    }
}
