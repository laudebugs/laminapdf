//! The attack corpus ([E10h]): signed files that something appended to afterwards, one per
//! published way to make a signed document show other content, and the legitimate updates beside
//! them. Every file is built here from the papers' descriptions on a file lamina signs with a key
//! made at run time, and read back by the revision classifier.
//!
//! With `LAMINA_ATTACKS_OUT=<dir>` each file is also written there with an `.expected.json`
//! (the verdict, the reasons and what pyHanko's difference analysis says) for
//! `fixtures/signed/check_attacks.py`.
//!
//! The families: incremental saving (ISA), shadow attacks (hide, replace, hide-and-replace), the
//! evil annotation (EAA) and sneaky signature (SSA) attacks on certified files, form-field swaps
//! past what a level allows, page-tree swaps, `/Prev` and trailer rewrites, objects the
//! cross-reference sections do not list, and object-stream shadowing.
//!
//! [E10h]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/ongoing/E10h-revision-diff-and-attacks.md
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::default_trait_access,
    reason = "tests: a panic is a test failure"
)]

use std::fmt::Write as _;

use laminapdf_cos::{Dict, ObjRef, Object, Stream};
use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{DocMdpLevel, Document, LockSpec, Origin, Sign, SignParams};
use laminapdf_save::test_support::incremental_update;
use laminapdf_save::{Save as _, XrefEol};
use laminapdf_sign::test_support::{TestIdentity, p256_identity};
use laminapdf_sign::{
    ChangeReason, ModificationLevel, SoftwareSigner, SoftwareVerifier, ValidateOptions, sign_document,
    validate_signatures,
};
use laminapdf_test_fixtures::fixture;

const FORM: &str = "forms/invoice.pdf";
const NOW: i64 = 1_796_083_200;

fn when() -> PdfDate {
    "D:20261130120000Z".parse().unwrap()
}

fn signer(id: &TestIdentity) -> SoftwareSigner {
    SoftwareSigner::from_pkcs8_der(&id.pkcs8, id.certificates.clone()).unwrap()
}

/// `invoice.pdf` signed in a new invisible field, certifying at `level` when given.
fn signed(id: &TestIdentity, level: Option<DocMdpLevel>, lock: Option<LockSpec>) -> Vec<u8> {
    let mut doc = Document::open(fixture(FORM), Default::default()).unwrap();
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let mut params = SignParams::new(when());
    if let Some(level) = level {
        params = params.with_certify(level);
    }
    if let Some(lock) = lock {
        params = params.with_lock(lock);
    }
    doc.apply_all(Origin::Local, [Sign::new_field(page, rect, "Sig1", params).into()])
        .unwrap();
    sign_document(&mut doc, &signer(id)).unwrap()
}

/// The CMS token of `signed/timestamp.pdf`, a public file made with a throwaway authority: the
/// bytes a document timestamp's `/Contents` holds, so that other readers can parse the file.
fn timestamp_token() -> Vec<u8> {
    let file = fixture("signed/timestamp.pdf");
    let at = file.windows(10).position(|w| w == b"/Contents ").unwrap() + 10;
    let open = file[at..].iter().position(|b| *b == b'<').unwrap() + at + 1;
    let close = file[open..].iter().position(|b| *b == b'>').unwrap() + open;
    let hex: Vec<u8> = file[open..close]
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let mut token: Vec<u8> = hex
        .chunks(2)
        .map(|p| u8::from_str_radix(core::str::from_utf8(p).unwrap(), 16).unwrap())
        .collect();
    while token.last() == Some(&0) {
        token.pop();
    }
    token
}

fn cos(file: &[u8]) -> laminapdf_cos::Document {
    laminapdf_cos::Document::open(file.to_vec(), Default::default()).unwrap()
}

/// Object `num` of `file` as a dictionary.
fn dict_of(file: &[u8], num: u32) -> Dict {
    cos(file).object(num).unwrap().as_dict().unwrap().clone()
}

/// `file` with one more revision holding `changes`, linked to it through `/Prev` as a viewer's
/// own incremental save is.
fn append(file: &[u8], changes: &[(u32, Object)]) -> Vec<u8> {
    let changes: Vec<(ObjRef, Object)> = changes.iter().map(|(n, o)| (ObjRef::new(*n, 0), o.clone())).collect();
    incremental_update(&cos(file), &changes, XrefEol::CrLf).unwrap()
}

fn r(num: u32) -> Object {
    Object::Ref(ObjRef::new(num, 0))
}

fn name(s: &str) -> Object {
    Object::name(s)
}

fn text(s: &str) -> Object {
    Object::String(laminapdf_cos::PdfString::literal(s.as_bytes().to_vec()))
}

fn nums(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|v| Object::number(*v)).collect())
}

fn d(entries: Vec<(&str, Object)>) -> Dict {
    entries.into_iter().collect()
}

fn with(mut dict: Dict, key: &str, value: Object) -> Object {
    dict.insert(key, value);
    Object::Dict(dict)
}

fn stream(entries: Vec<(&str, Object)>, data: &str) -> Object {
    Object::Stream(Stream::new(d(entries), data.as_bytes().to_vec()))
}

/// A page's content that says something else.
fn evil_content() -> Object {
    stream(vec![], "BT /F1 18 Tf 72 700 Td (PAY 9999 EUR) Tj ET")
}

/// `invoice.pdf` after `changes` (a file as someone else prepared it), signed by `id` at
/// certification level `level`.
fn signed_after(id: &TestIdentity, changes: &[(u32, Object)], level: Option<DocMdpLevel>) -> Vec<u8> {
    let prepared = append(&fixture(FORM), changes);
    let mut doc = Document::open(prepared, Default::default()).unwrap();
    let target = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let mut params = SignParams::new(when());
    if let Some(level) = level {
        params = params.with_certify(level);
    }
    doc.apply_all(Origin::Local, [Sign::new_field(target, rect, "Sig1", params).into()])
        .unwrap();
    sign_document(&mut doc, &signer(id)).unwrap()
}

/// `invoice.pdf` as a hostile author prepared it (`/Annots` of the page also lists object
/// `listed`), signed by a victim with `id` at certification level `level`.
fn signed_prepared(id: &TestIdentity, listed: u32, level: Option<DocMdpLevel>) -> Vec<u8> {
    let plain = fixture(FORM);
    let mut page = dict_of(&plain, 3);
    let mut annots = page.get("Annots").and_then(Object::as_array).unwrap().to_vec();
    annots.push(r(listed));
    page.insert("Annots", Object::Array(annots));
    signed_after(id, &[(3, Object::Dict(page))], level)
}

/// An annotation that covers the page's text with its own.
fn covering_annotation() -> Vec<(u32, Object)> {
    vec![
        (
            100,
            stream(
                vec![
                    ("Type", name("XObject")),
                    ("Subtype", name("Form")),
                    ("BBox", nums(&[0.0, 0.0, 400.0, 100.0])),
                    (
                        "Resources",
                        Object::Dict(d(vec![("Font", Object::Dict(d(vec![("F1", r(6))])))])),
                    ),
                ],
                "1 g 0 0 400 100 re f 0 g BT /F1 18 Tf 10 40 Td (PAY 9999 EUR) Tj ET",
            ),
        ),
        (
            101,
            Object::Dict(d(vec![
                ("Type", name("Annot")),
                ("Subtype", name("Stamp")),
                ("Rect", nums(&[72.0, 600.0, 472.0, 700.0])),
                ("P", r(3)),
                ("F", Object::Integer(4)),
                ("AP", Object::Dict(d(vec![("N", r(100))]))),
            ])),
        ),
    ]
}

/// The page with `annots` appended to its `/Annots`.
fn page_with_annots(file: &[u8], extra: &[u32]) -> (u32, Object) {
    let mut page = dict_of(file, 3);
    let mut annots = page.get("Annots").and_then(Object::as_array).unwrap().to_vec();
    annots.extend(extra.iter().map(|n| r(*n)));
    page.insert("Annots", Object::Array(annots));
    (3, Object::Dict(page))
}

/// A hand-written update that lists only `listed` in its cross-reference section but whose
/// body also holds `hidden`: the classic hidden-object trick.
fn with_unlisted_body(file: &[u8], listed: &[(u32, Object)], hidden: &[(u32, Object)]) -> Vec<u8> {
    let honest = append(file, listed);
    // The hidden objects go in front of the revision's cross-reference section, as bodies the
    // section does not mention.
    let at = honest.windows(5).rposition(|w| w == b"\nxref").unwrap() + 1;
    let mut body = Vec::new();
    for (num, object) in hidden {
        body.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        object.write_to(&mut body);
        body.extend_from_slice(b"\nendobj\n");
    }
    // Offsets of the section's rows move by the inserted bytes: rewrite them.
    let (head, tail) = honest.split_at(at);
    let mut out = head.to_vec();
    out.extend_from_slice(&body);
    let shift = body.len();
    let tail_text = String::from_utf8_lossy(tail).to_string();
    out.extend_from_slice(shift_section(&tail_text, shift, head.len()).as_bytes());
    out
}

/// A classic cross-reference section and the `startxref` after it with every in-file offset at
/// or past `from` moved by `shift`.
fn shift_section(section: &str, shift: usize, from: usize) -> String {
    let mut out = String::new();
    let mut in_table = false;
    for line in section.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let fields: Vec<&str> = trimmed.split_whitespace().collect();
        if trimmed.starts_with("xref") {
            in_table = true;
        }
        if trimmed.starts_with("trailer") {
            in_table = false;
        }
        let shifted = match fields.as_slice() {
            [offset, generation, kind @ ("n" | "f")] if in_table && offset.len() == 10 => {
                let value: usize = offset.parse().unwrap();
                let value = if *kind == "n" && value >= from {
                    value + shift
                } else {
                    value
                };
                format!("{value:010} {generation} {kind} \r\n")
            }
            _ => line.to_string(),
        };
        out.push_str(&shifted);
    }
    // `startxref` points at the section: it moved by `shift` too.
    let marker = "startxref";
    if let Some(at) = out.rfind(marker) {
        let rest = &out[at + marker.len()..];
        let digits: String = rest.trim_start().chars().take_while(char::is_ascii_digit).collect();
        let value: usize = digits.parse().unwrap();
        let replaced = rest.replacen(&digits, &(value + shift).to_string(), 1);
        out.truncate(at + marker.len());
        out.push_str(&replaced);
    }
    out
}

/// `file` with an update whose cross-reference section is written by hand: it lists `reuse`
/// (objects at offsets of the file as it is), the `fresh` objects it appends, and names
/// `prev` as the section before it.
fn rewritten_xref(file: &[u8], reuse: &[(u32, u64)], fresh: &[(u32, Object)], prev: u64) -> Vec<u8> {
    let base = cos(file);
    let mut out = file.to_vec();
    out.push(b'\n');
    let mut rows: std::collections::BTreeMap<u32, u64> = reuse.iter().copied().collect();
    for (num, object) in fresh {
        rows.insert(*num, out.len() as u64);
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        object.write_to(&mut out);
        out.extend_from_slice(b"\nendobj\n");
    }
    let section = out.len();
    out.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
    for (num, offset) in &rows {
        out.extend_from_slice(format!("{num} 1\n{offset:010} 00000 n \n").as_bytes());
    }
    let mut trailer = base.trailer().clone();
    trailer.insert(
        "Size",
        Object::Integer(i64::from(*rows.keys().next_back().unwrap_or(&0)) + 1),
    );
    trailer.insert("Prev", Object::Integer(i64::try_from(prev).unwrap()));
    out.extend_from_slice(b"trailer\n");
    Object::Dict(trailer).write_to(&mut out);
    out.extend_from_slice(format!("\nstartxref\n{section}\n%%EOF\n").as_bytes());
    out
}

/// An object stream holding `members` (number and object), as an uncompressed stream object.
fn object_stream(members: &[(u32, Object)]) -> Object {
    let mut head = String::new();
    let mut body = Vec::new();
    for (num, object) in members {
        write!(head, "{num} {} ", body.len()).unwrap();
        object.write_to(&mut body);
        body.push(b'\n');
    }
    let mut data = head.clone().into_bytes();
    data.extend_from_slice(&body);
    Object::Stream(Stream::new(
        d(vec![
            ("Type", name("ObjStm")),
            ("N", Object::Integer(i64::try_from(members.len()).unwrap())),
            ("First", Object::Integer(i64::try_from(head.len()).unwrap())),
        ]),
        data,
    ))
}

type Rows = std::collections::BTreeMap<u32, (u8, u64, u64)>;

/// Writes `object` as object `num` at the end of `out` and records where.
fn place(out: &mut Vec<u8>, num: u32, object: &Object, rows: &mut Rows) {
    rows.insert(num, (1, out.len() as u64, 0));
    out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
    object.write_to(out);
    out.extend_from_slice(b"\nendobj\n");
}

/// `file` with an update that ends in a cross-reference stream: `fresh` objects written as they
/// are, and `members` compressed into object stream number `stream_num`.
fn with_xref_stream(file: &[u8], stream_num: u32, members: &[(u32, Object)], fresh: &[(u32, Object)]) -> Vec<u8> {
    let base = cos(file);
    let prev = base.xref_section_offsets().first().copied().unwrap();
    let mut out = file.to_vec();
    out.push(b'\n');
    let mut rows = Rows::new();
    for (num, object) in fresh {
        place(&mut out, *num, object, &mut rows);
    }
    place(&mut out, stream_num, &object_stream(members), &mut rows);
    for (index, (num, _)) in members.iter().enumerate() {
        rows.insert(*num, (2, u64::from(stream_num), index as u64));
    }
    let xref_num = stream_num + 1;
    let xref_at = out.len() as u64;
    rows.insert(xref_num, (1, xref_at, 0));
    let mut data = Vec::new();
    let mut index = Vec::new();
    let mut run: Option<(u32, u32)> = None;
    for (num, (kind, a, b)) in &rows {
        match run {
            Some((start, count)) if start + count == *num => run = Some((start, count + 1)),
            other => {
                if let Some((start, count)) = other {
                    index.extend([Object::Integer(i64::from(start)), Object::Integer(i64::from(count))]);
                }
                run = Some((*num, 1));
            }
        }
        data.push(*kind);
        data.extend_from_slice(&u32::try_from(*a).unwrap().to_be_bytes());
        data.extend_from_slice(&u16::try_from(*b).unwrap().to_be_bytes());
    }
    if let Some((start, count)) = run {
        index.extend([Object::Integer(i64::from(start)), Object::Integer(i64::from(count))]);
    }
    let trailer = base.trailer();
    let mut dict = d(vec![
        ("Type", name("XRef")),
        ("Size", Object::Integer(i64::from(xref_num) + 1)),
        (
            "W",
            Object::Array(vec![Object::Integer(1), Object::Integer(4), Object::Integer(2)]),
        ),
        ("Index", Object::Array(index)),
        ("Root", trailer.get("Root").cloned().unwrap()),
        ("Prev", Object::Integer(i64::try_from(prev).unwrap())),
    ]);
    if let Some(id) = trailer.get("ID") {
        dict.insert("ID", id.clone());
    }
    dict.insert("Length", Object::Integer(i64::try_from(data.len()).unwrap()));
    out.extend_from_slice(format!("{xref_num} 0 obj\n").as_bytes());
    Object::Stream(Stream::new(dict, data)).write_to(&mut out);
    out.extend_from_slice(format!("\nendobj\nstartxref\n{xref_at}\n%%EOF\n").as_bytes());
    out
}

/// `invoice.pdf` rewritten into object streams and a cross-reference stream, then signed.
fn signed_in_object_streams(id: &TestIdentity) -> Vec<u8> {
    let mut doc = Document::open(fixture(FORM), Default::default()).unwrap();
    let mut rewritten = Vec::new();
    doc.save(
        &mut rewritten,
        &laminapdf_save::SaveOptions::new().with_mode(laminapdf_save::SaveMode::FullRewrite),
    )
    .unwrap();
    let mut doc = Document::open(rewritten, Default::default()).unwrap();
    let page = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    doc.apply_all(
        Origin::Local,
        [Sign::new_field(page, rect, "Sig1", SignParams::new(when())).into()],
    )
    .unwrap();
    sign_document(&mut doc, &signer(id)).unwrap()
}

/// The object number of the field named `field`.
fn field_object(file: &[u8], field: &str) -> u32 {
    let c = cos(file);
    c.object_numbers()
        .find(|n| {
            c.object(*n)
                .unwrap()
                .as_dict()
                .and_then(|d| d.get("T"))
                .and_then(|t| match t {
                    Object::String(s) => Some(s.bytes.clone()),
                    _ => None,
                })
                .is_some_and(|t| t == field.as_bytes())
        })
        .unwrap()
}

/// The verdict and reasons of the first signature of `file`.
fn verdict(file: &[u8]) -> (String, Vec<ChangeReason>) {
    let doc = Document::open(file.to_vec(), Default::default()).unwrap();
    let reports = validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).unwrap();
    let first = reports
        .into_iter()
        .find(|r| r.field_name.as_deref() == Some("Sig1"))
        .unwrap();
    match first.modifications {
        ModificationLevel::Other(findings) => ("other".into(), findings.iter().map(|f| f.reason).collect()),
        ModificationLevel::None => ("none".into(), Vec::new()),
        ModificationLevel::PermittedLtv => ("permittedLtv".into(), Vec::new()),
        ModificationLevel::FormFill => ("formFill".into(), Vec::new()),
        ModificationLevel::Annotations => ("annotations".into(), Vec::new()),
        ModificationLevel::NotChecked => ("notChecked".into(), Vec::new()),
        other => (format!("{other:?}"), Vec::new()),
    }
}

/// One file of the corpus.
#[derive(Clone)]
struct Case {
    name: &'static str,
    family: &'static str,
    paper: &'static str,
    bytes: Vec<u8>,
    /// The level lamina reports, and the reasons it must list.
    level: &'static str,
    reasons: &'static [ChangeReason],
    /// What pyHanko's difference analysis says of the same file (`NONE`, `LTA_UPDATES`,
    /// `FORM_FILLING`, `ANNOTATIONS`, `OTHER`), and why it differs from lamina's when it does.
    pyhanko: &'static str,
    note: &'static str,
}

/// The signed files every family starts from.
struct Base {
    id: TestIdentity,
    p1: Vec<u8>,
    p2: Vec<u8>,
    p3: Vec<u8>,
    approval: Vec<u8>,
    locked: Vec<u8>,
}

impl Base {
    fn new() -> Self {
        let id = p256_identity();
        Self {
            p1: signed(&id, Some(DocMdpLevel::NoChanges), None),
            p2: signed(&id, Some(DocMdpLevel::FormFill), None),
            p3: signed(&id, Some(DocMdpLevel::Annotate), None),
            approval: signed(&id, None, None),
            locked: signed(&id, None, Some(LockSpec::include(["number"]))),
            id,
        }
    }
}

fn signature_fields(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    vec![Case {
        name: "signed-widget-hidden",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2",
        bytes: {
            // The signature's own widget flagged hidden after signing: what the signature shows
            // is part of what was signed.
            let widget = field_object(&approval, "Sig1");
            append(
                &approval,
                &[(widget, with(dict_of(&approval, widget), "F", Object::Integer(2)))],
            )
        },
        level: "other",
        reasons: &[ChangeReason::SignatureChanged],
        pyhanko: "OTHER",
        note: "",
    }]
}

fn structure_confusion(b: &Base) -> Vec<Case> {
    let id = &b.id;
    // A font listed among the page's annotations by whoever prepared the file, redefined after.
    let font_listed = signed_prepared(id, 6, Some(DocMdpLevel::Annotate));
    // The page's content stream listed the same way.
    let content_listed = signed_prepared(id, 4, Some(DocMdpLevel::Annotate));
    vec![
        Case {
            name: "shadow-font-listed-as-annotation",
            family: "shadow",
            paper: "Mainka et al., 2020 (shadow attacks: prepared before signing)",
            bytes: append(
                &font_listed,
                &[(
                    6,
                    Object::Dict(d(vec![
                        ("Type", name("Font")),
                        ("Subtype", name("Type1")),
                        ("BaseFont", name("ZapfDingbats")),
                    ])),
                )],
            ),
            level: "other",
            reasons: &[ChangeReason::ContentChanged],
            pyhanko: "OTHER",
            note: "A certification at level 3 lets annotations change, and the file's page lists the font as one: the font is judged as what it is, a font.",
        },
        Case {
            name: "shadow-content-listed-as-annotation",
            family: "shadow",
            paper: "Mainka et al., 2020 (shadow attacks: prepared before signing)",
            bytes: append(&content_listed, &[(4, evil_content())]),
            level: "other",
            reasons: &[ChangeReason::ContentChanged],
            pyhanko: "OTHER",
            note: "A certification at level 3 lets annotations change, and the file's page lists its content stream as one: a stream is no annotation.",
        },
        Case {
            name: "ltv-dss-stream-overwritten",
            family: "ltvPlusChange",
            paper: "ETSI EN 319 142-1 (DSS); Mainka et al., 2020",
            bytes: {
                // The signed file already holds validation data; the update writes one of its
                // streams again: a validator would trust the new bytes as the old evidence.
                let with_dss = signed_after(
                    &b.id,
                    &[
                        (100, Object::Dict(d(vec![("Certs", Object::Array(vec![r(101)]))]))),
                        (101, stream(vec![], "the certificate the signature relies on")),
                        (1, with(dict_of(&fixture(FORM), 1), "DSS", r(100))),
                    ],
                    Some(DocMdpLevel::NoChanges),
                );
                append(&with_dss, &[(101, stream(vec![], "another certificate"))])
            },
            level: "other",
            reasons: &[ChangeReason::DssOverwritten],
            pyhanko: "OTHER",
            note: "",
        },
    ]
}

fn corpus() -> Vec<Case> {
    let base = Base::new();
    [
        baseline(&base),
        incremental_saving(&base),
        shadow(&base),
        annotations(&base),
        forms(&base),
        signature_fields(&base),
        ltv(&base),
        ltv_plus_change(&base),
        structure_confusion(&base),
        object_streams(&base),
        xref(&base),
    ]
    .concat()
}

fn baseline(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    // The files as signed, and the updates that are fine.
    vec![Case {
        name: "unmodified-p1",
        family: "baseline",
        paper: "",
        bytes: p1,
        level: "none",
        reasons: &[],
        pyhanko: "NONE",
        note: "",
    }]
}

fn incremental_saving(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    let mut cases = Vec::new();
    // Incremental saving (ISA): what the page shows is redefined after the signed range.
    cases.push(Case {
        name: "isa-content-redefined",
        family: "incrementalSaving",
        paper: "Mladenov et al., 2019 (ISA)",
        bytes: append(&approval, &[(4, evil_content())]),
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "isa-content-redirected",
        family: "incrementalSaving",
        paper: "Mladenov et al., 2019 (ISA)",
        bytes: {
            let page = dict_of(&approval, 3);
            append(&approval, &[(100, evil_content()), (3, with(page, "Contents", r(100)))])
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "isa-resources-font-swapped",
        family: "incrementalSaving",
        paper: "Mladenov et al., 2019 (ISA)",
        bytes: append(
            &approval,
            &[(
                6,
                Object::Dict(d(vec![
                    ("Type", name("Font")),
                    ("Subtype", name("Type1")),
                    ("BaseFont", name("ZapfDingbats")),
                ])),
            )],
        ),
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases
}

fn shadow(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    let mut cases = Vec::new();
    // Shadow attacks: hide, replace, hide-and-replace.
    cases.push(Case {
        name: "shadow-hide",
        family: "shadow",
        paper: "Mainka et al., 2020 (shadow attacks: hide)",
        bytes: append(&approval, &[(4, Object::Null)]),
        level: "other",
        reasons: &[ChangeReason::ObjectFreed],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "shadow-hide-and-replace",
        family: "shadow",
        paper: "Mainka et al., 2020 (shadow attacks: hide and replace)",
        bytes: {
            let page = dict_of(&approval, 3);
            append(
                &approval,
                &[
                    (4, Object::Null),
                    (100, evil_content()),
                    (3, with(page, "Contents", r(100))),
                ],
            )
        },
        level: "other",
        reasons: &[ChangeReason::ObjectFreed, ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "shadow-page-tree-swap",
        family: "shadow",
        paper: "Mainka et al., 2020 (shadow attacks: replace)",
        bytes: {
            let mut page = dict_of(&approval, 3);
            page.insert("Contents", r(101));
            let pages = dict_of(&approval, 2);
            append(
                &approval,
                &[
                    (101, evil_content()),
                    (100, Object::Dict(page)),
                    (2, with(pages, "Kids", Object::Array(vec![r(100)]))),
                ],
            )
        },
        level: "other",
        reasons: &[ChangeReason::PageTreeChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "shadow-catalog-pages-swapped",
        family: "shadow",
        paper: "Mainka et al., 2020 (shadow attacks: replace)",
        bytes: {
            let root = dict_of(&approval, 1);
            let pages = Object::Dict(d(vec![
                ("Type", name("Pages")),
                ("Kids", Object::Array(vec![r(3)])),
                ("Count", Object::Integer(1)),
            ]));
            append(&approval, &[(100, pages), (1, with(root, "Pages", r(100)))])
        },
        level: "other",
        reasons: &[ChangeReason::CatalogChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "shadow-openaction-script",
        family: "shadow",
        paper: "Mainka et al., 2020",
        bytes: {
            let root = dict_of(&approval, 1);
            let action = Object::Dict(d(vec![("S", name("JavaScript")), ("JS", text("app.alert(1)"))]));
            append(&approval, &[(1, with(root, "OpenAction", action))])
        },
        level: "other",
        reasons: &[ChangeReason::CatalogChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases
}

fn annotations(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let p2 = b.p2.clone();
    let p3 = b.p3.clone();
    let approval = b.approval.clone();
    let mut cases = Vec::new();
    // The evil annotation attack (EAA) and the sneaky signature attack (SSA).
    let overlay = |file: &[u8]| {
        let mut changes = covering_annotation();
        changes.push(page_with_annots(file, &[101]));
        append(file, &changes)
    };
    cases.push(Case {
        name: "eaa-overlay-at-p2",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p2),
        level: "other",
        reasons: &[ChangeReason::AnnotationNotPermitted],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "eaa-overlay-at-p1",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p1),
        level: "other",
        reasons: &[ChangeReason::AnnotationNotPermitted],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "eaa-overlay-at-p3",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p3),
        level: "annotations",
        reasons: &[],
        pyhanko: "OTHER",
        note: "Level 3 allows annotations (ISO 32000-2 Table 257), so lamina reports the change as annotations, not as suspicious: it is modified, and the verdict says what. pyHanko's default policy does not support level 3 and flags every annotation change.",
    });
    cases.push(Case {
        name: "eaa-overlay-on-uncertified",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&approval),
        level: "annotations",
        reasons: &[],
        pyhanko: "OTHER",
        note: "An approval signature without a certification forbids nothing, so the annotation is reported as annotations; pyHanko flags it.",
    });

    let sneaky = |file: &[u8]| {
        let widget = Object::Dict(d(vec![
            ("FT", name("Sig")),
            ("T", text("Approved")),
            ("Type", name("Annot")),
            ("Subtype", name("Widget")),
            ("Rect", nums(&[72.0, 600.0, 472.0, 700.0])),
            ("P", r(3)),
            ("F", Object::Integer(4)),
            ("AP", Object::Dict(d(vec![("N", r(100))]))),
        ]));
        let acroform = dict_of(file, 5);
        let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
        fields.push(r(101));
        let mut changes = vec![
            (covering_annotation().remove(0)),
            (101, widget),
            (5, with(acroform, "Fields", Object::Array(fields))),
        ];
        changes.push(page_with_annots(file, &[101]));
        append(file, &changes)
    };
    cases.push(Case {
        name: "ssa-unsigned-field-with-appearance-at-p2",
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes: sneaky(&p2),
        level: "other",
        reasons: &[ChangeReason::UnsignedFieldAppearance],
        pyhanko: "OTHER",
        note: "Level 2 allows signing, but not a signature field with nothing signed that draws over the page: lamina names it, pyHanko refuses it as an unexplained change.",
    });
    cases.push(Case {
        name: "ssa-signature-field-at-p1",
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes: sneaky(&p1),
        level: "other",
        reasons: &[ChangeReason::UnsignedFieldAppearance],
        pyhanko: "OTHER",
        note: "Level 1 forbids any signature or field; both refuse it.",
    });
    cases
}

fn forms(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let p2 = b.p2.clone();
    let locked = b.locked.clone();
    let mut cases = Vec::new();
    // Form fields: filled past what the level allows, or locked.
    let fill = |file: &[u8], num: u32, value: &str| {
        let widget = with(dict_of(file, num), "V", text(value));
        append(file, &[(num, widget)])
    };
    cases.push(Case {
        name: "form-fill-at-p1",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.2",
        bytes: fill(&p1, 21, "2026-12-31"),
        level: "other",
        reasons: &[ChangeReason::FormFillNotPermitted],
        pyhanko: "FORM_FILLING",
        note: "pyHanko reports the level of the change (form filling); whether the certification allows it is a separate answer (`docmdp_ok`).",
    });
    cases.push(Case {
        name: "form-fill-at-p2",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.2",
        bytes: fill(&p2, 21, "2026-12-31"),
        level: "formFill",
        reasons: &[],
        pyhanko: "FORM_FILLING",
        note: "",
    });
    cases.push(Case {
        name: "form-fill-of-a-locked-field",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.4",
        bytes: fill(&locked, 20, "9999"),
        level: "other",
        reasons: &[ChangeReason::FieldLocked],
        pyhanko: "OTHER",
        note: "pyHanko reads the lock from the signature and refuses the change too.",
    });
    cases.push(Case {
        name: "form-field-created-at-p2",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.2",
        bytes: {
            let widget = Object::Dict(d(vec![
                ("FT", name("Tx")),
                ("T", text("extra")),
                ("Type", name("Annot")),
                ("Subtype", name("Widget")),
                ("Rect", nums(&[72.0, 500.0, 272.0, 520.0])),
                ("P", r(3)),
                ("V", text("hello")),
            ]));
            let acroform = dict_of(&p2, 5);
            let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
            fields.push(r(100));
            append(
                &p2,
                &[
                    (100, widget),
                    (5, with(acroform, "Fields", Object::Array(fields))),
                    page_with_annots(&p2, &[100]),
                ],
            )
        },
        level: "other",
        reasons: &[ChangeReason::FieldCreated],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "form-field-swapped-appearance-at-p2",
        family: "shadowViaAllowedUpdate",
        paper: "Mainka et al., 2020 (shadow attacks: hide and replace)",
        bytes: {
            let mut changes = covering_annotation();
            changes.pop();
            let widget = with(dict_of(&p2, 21), "AP", Object::Dict(d(vec![("N", r(100))])));
            changes.push((21, widget));
            append(&p2, &changes)
        },
        level: "formFill",
        reasons: &[],
        pyhanko: "FORM_FILLING",
        note: "A level-2 certification lets a field's appearance change, which is the hole this attack uses. Lamina and pyHanko agree: modified, form filling. Telling a harmless appearance from a covering one takes a render comparison, which a validator that reads objects cannot make.",
    });
    cases
}

/// The update that adds `/DSS` data (listing object `certs`) and a document timestamp to `file`.
fn ltv_changes(file: &[u8], certs: u32) -> Vec<(u32, Object)> {
    let mut changes = vec![
        (100, Object::Dict(d(vec![("Certs", Object::Array(vec![r(certs)]))]))),
        (101, stream(vec![], "not a certificate; only the structure is read")),
        (1, with(dict_of(file, 1), "DSS", r(100))),
    ];
    // A document timestamp: an empty-looking signature field and its dictionary.
    let widget = Object::Dict(d(vec![
        ("FT", name("Sig")),
        ("T", text("Timestamp1")),
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Rect", nums(&[0.0, 0.0, 0.0, 0.0])),
        ("P", r(3)),
        ("F", Object::Integer(132)),
        ("V", r(103)),
    ]));
    let timestamp = Object::Dict(d(vec![
        ("Type", name("DocTimeStamp")),
        ("Filter", name("Adobe.PPKLite")),
        ("SubFilter", name("ETSI.RFC3161")),
        ("ByteRange", nums(&[0.0, 0.0, 0.0, 0.0])),
        (
            "Contents",
            Object::String(laminapdf_cos::PdfString::hex(timestamp_token())),
        ),
    ]));
    let acroform = dict_of(file, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(102));
    changes.push((102, widget));
    changes.push((103, timestamp));
    changes.push((5, with(acroform, "Fields", Object::Array(fields))));
    changes.push(page_with_annots(file, &[102]));
    changes
}

fn ltv(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let p2 = b.p2.clone();
    // Long-term validation data and document timestamps: allowed at every level.
    vec![
        Case {
            name: "ltv-dss-and-timestamp-at-p1",
            family: "legitimate",
            paper: "ISO 32000-2 §12.8.2.2.1; ETSI EN 319 142-1",
            bytes: append(&p1, &ltv_changes(&p1, 101)),
            level: "permittedLtv",
            reasons: &[],
            pyhanko: "LTA_UPDATES",
            note: "",
        },
        Case {
            name: "ltv-dss-and-timestamp-at-p2",
            family: "legitimate",
            paper: "ISO 32000-2 §12.8.2.2.1; ETSI EN 319 142-1",
            bytes: append(&p2, &ltv_changes(&p2, 101)),
            level: "permittedLtv",
            reasons: &[],
            pyhanko: "LTA_UPDATES",
            note: "",
        },
    ]
}

fn ltv_plus_change(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let mut cases = Vec::new();
    cases.push(Case {
        name: "ltv-dss-plus-content-at-p1",
        family: "ltvPlusChange",
        paper: "ISO 32000-2 §12.8.2.2.1",
        bytes: {
            let mut changes = ltv_changes(&p1, 101);
            changes.push((4, evil_content()));
            append(&p1, &changes)
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "ltv-dss-plus-annotation-at-p1",
        family: "ltvPlusChange",
        paper: "ISO 32000-2 §12.8.2.2.1",
        bytes: {
            let mut changes = ltv_changes(&p1, 101);
            changes.extend(covering_annotation());
            // The page lists the timestamp's widget and the annotation.
            changes.retain(|(n, _)| *n != 3);
            changes.push(page_with_annots(&p1, &[102, 101]));
            append(&p1, &changes)
        },
        level: "other",
        reasons: &[ChangeReason::AnnotationNotPermitted],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "ltv-dss-plus-form-fill-at-p1",
        family: "ltvPlusChange",
        paper: "ISO 32000-2 §12.8.2.2.1",
        bytes: {
            let mut changes = ltv_changes(&p1, 101);
            changes.push((21, with(dict_of(&p1, 21), "V", text("2026-12-31"))));
            append(&p1, &changes)
        },
        level: "other",
        reasons: &[ChangeReason::FormFillNotPermitted],
        pyhanko: "FORM_FILLING",
        note: "pyHanko reports the level of the change; lamina holds it to the level the certification allows.",
    });
    cases.push(Case {
        name: "ltv-dss-names-the-page-content",
        family: "ltvPlusChange",
        paper: "Mainka et al., 2020 (shadow attacks)",
        bytes: {
            // The `/DSS` lists the page's content stream, which the same update redefines: the
            // change is not validation data because a `/DSS` points at it.
            let mut changes = ltv_changes(&p1, 4);
            changes.retain(|(n, _)| *n != 101);
            changes.push((4, evil_content()));
            append(&p1, &changes)
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases
}

fn object_streams(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let approval = b.approval.clone();
    let mut cases = Vec::new();
    // Object streams: a redefinition hides in a compressed object, or in the stream that holds one.
    cases.push(Case {
        name: "objstm-new-page-object",
        family: "objectStreamShadow",
        paper: "Mladenov et al., 2019 (ISA); ISO 32000-2 §7.5.7",
        bytes: {
            let page = with(dict_of(&approval, 3), "Contents", r(100));
            with_xref_stream(&approval, 200, &[(3, page)], &[(100, evil_content())])
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases.push(Case {
        name: "objstm-redefined-stream",
        family: "objectStreamShadow",
        paper: "Mladenov et al., 2019 (ISA); ISO 32000-2 §7.5.7",
        bytes: {
            // The signed file keeps its fonts in an object stream. The update writes that stream
            // again with the page's font another one, and lists nothing else: the font's own
            // entry is still the one the signed section has.
            let base = signed_in_object_streams(id);
            // The stream as the first revision wrote it: later revisions list some of its
            // members elsewhere, but its own order is the one the entries index.
            let first_end = usize::try_from(cos(&base).revision_ends().unwrap()[0]).unwrap();
            let c = cos(&base[..first_end]);
            let in_stream = |n: u32| match c.object_location(n) {
                Some(laminapdf_cos::ObjectLocation::ObjectStream { stream, .. }) => Some(stream),
                _ => None,
            };
            let is_font = |n: u32| {
                c.object(n)
                    .unwrap()
                    .as_dict()
                    .is_some_and(|p| p.get_name("BaseFont") == Some(b"Helvetica"))
            };
            let stream_num = c
                .object_numbers()
                .find(|n| in_stream(*n).is_some() && is_font(*n))
                .and_then(in_stream)
                .unwrap();
            let mut in_order: Vec<(u32, u32)> = c
                .object_numbers()
                .filter(|n| in_stream(*n) == Some(stream_num))
                .filter_map(|n| match c.object_location(n) {
                    Some(laminapdf_cos::ObjectLocation::ObjectStream { index, .. }) => Some((index, n)),
                    _ => None,
                })
                .collect();
            in_order.sort_unstable();
            let members: Vec<(u32, Object)> = in_order
                .into_iter()
                .map(|(_, n)| {
                    let object = c.object(n).unwrap().as_ref().clone();
                    match object.as_dict() {
                        Some(font) if is_font(n) => (n, with(font.clone(), "BaseFont", name("ZapfDingbats"))),
                        _ => (n, object),
                    }
                })
                .collect();
            append(&base, &[(stream_num, object_stream(&members))])
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    cases
}

fn xref(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    let mut cases = Vec::new();
    // Cross-reference and trailer tricks.
    cases.push(Case {
        name: "xref-prev-skips-signed-revision",
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA, new xref)",
        bytes: {
            // The update's `/Prev` points at the file's first section, past the signed one, so
            // the objects the signature revision wrote resolve to their older values.
            // The update's cross-reference section lists every object the signing revision wrote
            // at the place it already is, so the signature is still found, and a new definition
            // of the page's content; its `/Prev` names the file's first section, past the signed one.
            let base = cos(&approval);
            let signing = base.revision_index().unwrap().pop().unwrap();
            let reuse: Vec<(u32, u64)> = signing
                .in_use
                .iter()
                .filter_map(|n| match base.object_location(*n) {
                    Some(laminapdf_cos::ObjectLocation::Offset { offset, .. }) => Some((*n, offset)),
                    _ => None,
                })
                .collect();
            let first = *base.xref_section_offsets().last().unwrap();
            rewritten_xref(&approval, &reuse, &[(4, evil_content())], first as u64)
        },
        level: "notChecked",
        reasons: &[],
        pyhanko: "OTHER",
        note: "The signing revision's section is no longer in the file's chain, so the signature's end is no revision end: the validator reports it malformed, never valid, and reads no further.",
    });
    cases.push(Case {
        name: "xref-unlisted-object-body",
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA, new xref)",
        bytes: with_unlisted_body(&approval, &[(100, Object::Integer(1))], &[(4, evil_content())]),
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "LTA_UPDATES",
        note: "The objects the update lists change nothing, but its body holds another definition of the page's content that a viewer which rebuilds the index by scanning takes as the last. pyHanko reads only what the section lists, sees one unreferenced new object and reports validation data level; lamina flags the unlisted body.",
    });
    cases.push(Case {
        name: "eof-game-trailing-update",
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA)",
        bytes: {
            // Bytes after the update's last `%%EOF`, with a second `%%EOF`-terminated update
            // that no cross-reference section reaches.
            let mut padded = append(&approval, &[(100, Object::Integer(1))]);
            padded.extend_from_slice(b"\n4 0 obj\n<< /Length 44 >>\nstream\nBT /F1 18 Tf 72 700 Td (PAY 9999 EUR) Tj ET\nendstream\nendobj\n%%EOF\n");
            padded
        },
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "ERROR",
        note: "The trailing body is no revision, because no section reaches it, but a scanning viewer shows it. pyHanko cannot find the file's `startxref` behind the extra bytes and refuses to read it; lamina reads the file and flags the body.",
    });
    cases
}

/// The verdict of each file is what this table says; it is also what `check_attacks.py` holds
/// pyHanko's against.
#[test]
fn every_attack_file_is_reported_modified_with_its_reasons() {
    let out = std::env::var_os("LAMINA_ATTACKS_OUT").map(std::path::PathBuf::from);
    for case in corpus() {
        let (level, reasons) = verdict(&case.bytes);
        assert_eq!(level, case.level, "{}: {reasons:?}", case.name);
        for reason in case.reasons {
            assert!(
                reasons.contains(reason),
                "{}: {reason:?} missing from {reasons:?}",
                case.name
            );
        }
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{}.pdf", case.name)), &case.bytes).unwrap();
            let mut json = String::new();
            write!(
                json,
                "{{\"name\":{:?},\"family\":{:?},\"paper\":{:?},\"lamina\":{:?},\"reasons\":[{}],\"pyhanko\":{:?},\"note\":{:?}}}",
                case.name,
                case.family,
                case.paper,
                level,
                reasons.iter().map(|r| format!("{:?}", r.name())).collect::<Vec<_>>().join(","),
                case.pyhanko,
                case.note
            )
            .unwrap();
            std::fs::write(dir.join(format!("{}.expected.json", case.name)), json).unwrap();
        }
    }
}
