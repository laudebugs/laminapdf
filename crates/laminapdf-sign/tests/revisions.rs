//! What changed after a signature, classified: the changes each certification level allows are
//! `allowed`, and nothing else is ([E10h]).
//!
//! [E10h]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/ongoing/E10h-revision-diff-and-attacks.md
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_model::{FieldValue, PdfDate};
use laminapdf_ops::{DocMdpLevel, Document, Op, Origin, SetFieldValue, Sign, SignParams};
use laminapdf_save::Save as _;
use laminapdf_sign::test_support::{TestIdentity, p256_identity};
use laminapdf_sign::{ModificationLevel, SoftwareSigner, SoftwareVerifier, ValidateOptions, sign_document};
use laminapdf_test_fixtures::fixture;

const FORM: &str = "forms/invoice.pdf";
const NOW: i64 = 1_796_083_200;

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn open(bytes: Vec<u8>) -> Document {
    Document::open(bytes, Default::default())
        .unwrap()
        .with_appearances(laminapdf_build::AnnotationAppearances)
}

fn signer(id: &TestIdentity) -> SoftwareSigner {
    SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap()
}

fn sign_new(doc: &mut Document, name: &str, params: SignParams) {
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = laminapdf_model::UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(Origin::Local, [Sign::new_field(page, rect, name, params).into()])
        .unwrap();
}

fn certified(level: DocMdpLevel) -> Vec<u8> {
    let mut doc = open(fixture(FORM));
    sign_new(&mut doc, "Certify", SignParams::new(when()).with_certify(level));
    sign_document(&mut doc, &signer(&p256_identity())).unwrap()
}

fn modifications(bytes: &[u8]) -> Vec<ModificationLevel> {
    let doc = open(bytes.to_vec());
    laminapdf_sign::validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier)
        .unwrap()
        .into_iter()
        .map(|r| r.modifications)
        .collect()
}

fn fill(file: Vec<u8>, name: &str, text: &str) -> Vec<u8> {
    let mut doc = open(file);
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == name)
        .unwrap()
        .id;
    doc.apply_all(
        Origin::Local,
        [Op::from(SetFieldValue::new(field, FieldValue::Text(text.into())))],
    )
    .unwrap();
    let mut out = Vec::new();
    doc.save(&mut out, &laminapdf_save::SaveOptions::new()).unwrap();
    out
}

#[test]
fn explore() {
    for level in [DocMdpLevel::FormFill, DocMdpLevel::Annotate] {
        let file = certified(level);
        println!("{level:?} untouched: {:?}", modifications(&file));
        let filled = fill(file, "number", "42");
        println!("{level:?} filled: {:?}", modifications(&filled));
        let mut p1 = filled.clone();
        let at = p1
            .windows(5)
            .position(|w| w == b"/P 2\n" || w == b"/P 2 " || w == b"/P 3\n" || w == b"/P 3 ")
            .unwrap();
        p1[at + 3] = b'1';
        println!("{level:?} filled, patched to P1: {:?}", modifications(&p1));
    }
}

#[test]
fn dump() {
    let file = fill(certified(DocMdpLevel::FormFill), "number", "42");
    let cos = laminapdf_cos::Document::open(file, Default::default()).unwrap();
    for n in [1u32, 2, 3, 4, 5, 6, 7, 8, 20, 21, 22, 62] {
        let o = cos.object(n).unwrap();
        let t = String::from_utf8_lossy(&o.to_bytes()).to_string();
        println!("{n}: {}", &t[..t.len().min(400)]);
    }
    println!("trailer {:?}", cos.trailer());
}

#[test]
fn referrers() {
    let file = fill(certified(DocMdpLevel::FormFill), "number", "42");
    let cos = laminapdf_cos::Document::open(file, Default::default()).unwrap();
    for n in cos.object_numbers().collect::<Vec<_>>() {
        let o = cos.object(n).unwrap();
        let t = String::from_utf8_lossy(&o.to_bytes()).to_string();
        if (t.contains(" 20 0 R") || t.contains("[20 0 R")) && !t.starts_with("<< /Type /XObject") {
            println!("{n}: {}", &t[..t.len().min(300)]);
        }
    }
}
