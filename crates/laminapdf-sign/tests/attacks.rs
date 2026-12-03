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
//! [E10h]: https://github.com/laudebugs/laminapdf/blob/main/docs/todos/done/E10h-revision-diff-and-attacks.md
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
use sha2::Digest as _;

const FORM: &str = "forms/invoice.pdf";
const NOW: i64 = 1_796_083_200;
/// A byte range's end that `bind` replaces by the end of the file, once the update is written.
const BOUND: f64 = 9_999_999_999.0;
/// The length of the part of the file past the gap, in the same placeholder.
const TAIL: f64 = 9_999_999_998.0;

/// `file` with the `/ByteRange` placeholder of the signatures its last update added made to
/// end at the end of the file, as a signature over that update does.
fn bind(mut file: Vec<u8>) -> Vec<u8> {
    // `[0 b b 8]`: the gap is empty and the last eight bytes stay outside it, so the range ends
    // at the end of the file, as a signature over this update does.
    let before = format!("{:010}", file.len() - 8);
    for (needle, with) in [(b"9999999999", before.as_str()), (b"9999999998", "0000000008")] {
        let mut from = 0;
        while let Some(at) = file[from..].windows(needle.len()).position(|w| w == needle) {
            let at = from + at;
            file.splice(at..at + needle.len(), with.bytes());
            from = at + needle.len();
        }
    }
    file
}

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
    signed_after_with(id, changes, level, None)
}

/// [`signed_after`] with the signature locking fields.
fn signed_after_with(
    id: &TestIdentity,
    changes: &[(u32, Object)],
    level: Option<DocMdpLevel>,
    lock: Option<LockSpec>,
) -> Vec<u8> {
    sign_prepared(id, append(&fixture(FORM), changes), level, lock)
}

/// `prepared` (a file as someone else prepared it) signed by `id` in a new invisible field,
/// certifying at `level` when given and locking fields with `lock`.
fn sign_prepared(id: &TestIdentity, prepared: Vec<u8>, level: Option<DocMdpLevel>, lock: Option<LockSpec>) -> Vec<u8> {
    let mut doc = Document::open(prepared, Default::default()).unwrap();
    let target = doc.pages().unwrap().get(0).map(|p| p.id().clone()).unwrap();
    let rect = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let mut params = SignParams::new(when());
    if let Some(level) = level {
        params = params.with_certify(level);
    }
    if let Some(lock) = lock {
        params = params.with_lock(lock);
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
fn with_unlisted_body(file: &[u8], listed: &[(u32, Object)], hidden: &[(u32, Object)], header: &str) -> Vec<u8> {
    let honest = append(file, listed);
    // The hidden objects go in front of the revision's cross-reference section, as bodies the
    // section does not mention.
    let at = honest.windows(5).rposition(|w| w == b"\nxref").unwrap() + 1;
    let mut body = Vec::new();
    for (num, object) in hidden {
        body.extend_from_slice(format!("{}\n", header.replace("{n}", &num.to_string())).as_bytes());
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

/// `file` with one more revision holding `changes` whose trailer names `info` as the document
/// information, or no document information when it is `None`, as a writer that rewrites the
/// trailer does (pyHanko writes a new `/Info` with each archival update).
fn append_info(file: &[u8], changes: &[(u32, Object)], info: Option<u32>) -> Vec<u8> {
    let base = cos(file);
    let prev = base.startxref().unwrap();
    let mut out = file.to_vec();
    if !matches!(out.last(), Some(b'\n' | b'\r')) {
        out.push(b'\n');
    }
    let mut rows = std::collections::BTreeMap::new();
    for (num, object) in changes {
        rows.insert(*num, out.len());
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        object.write_to(&mut out);
        out.extend_from_slice(b"\nendobj\n");
    }
    let section = out.len();
    out.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
    for (num, offset) in &rows {
        out.extend_from_slice(format!("{num} 1\n{offset:010} 00000 n \n").as_bytes());
    }
    let old = base.trailer();
    let size = old
        .get_int("Size")
        .unwrap_or(0)
        .max(rows.keys().next_back().map_or(0, |n| i64::from(*n) + 1));
    let mut trailer = d(vec![
        ("Size", Object::Integer(size)),
        ("Root", old.get("Root").cloned().unwrap()),
        ("Prev", Object::Integer(i64::try_from(prev).unwrap())),
    ]);
    if let Some(id) = old.get("ID") {
        trailer.insert("ID", id.clone());
    }
    if let Some(info) = info {
        trailer.insert("Info", r(info));
    }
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

/// What lamina says of the signature `Sig1` of `file`: its level, every reason among the
/// findings that fail it, every reason and every attack family among all the changes.
struct Verdict {
    level: String,
    findings: Vec<ChangeReason>,
    reasons: Vec<ChangeReason>,
    patterns: Vec<&'static str>,
}

fn verdict(file: &[u8]) -> Verdict {
    let doc = Document::open(file.to_vec(), Default::default()).unwrap();
    let reports = validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).unwrap();
    let first = reports
        .into_iter()
        .find(|r| {
            r.field_name.as_deref() == Some("Sig1")
                || (r.is_valid() && r.kind != laminapdf_save::SignatureKind::DocTimeStamp)
        })
        .unwrap();
    let (level, findings) = match first.modifications {
        ModificationLevel::Other(findings) => ("other".to_string(), findings.iter().map(|f| f.reason).collect()),
        ModificationLevel::None => ("none".into(), Vec::new()),
        ModificationLevel::PermittedLtv => ("permittedLtv".into(), Vec::new()),
        ModificationLevel::FormFill => ("formFill".into(), Vec::new()),
        ModificationLevel::Annotations => ("annotations".into(), Vec::new()),
        ModificationLevel::NotChecked => ("notChecked".into(), Vec::new()),
        other => (format!("{other:?}"), Vec::new()),
    };
    let changes = first
        .field
        .as_ref()
        .map(|field| laminapdf_sign::diff_revisions(&doc, field).unwrap())
        .unwrap_or_default();
    Verdict {
        level,
        findings,
        reasons: changes.iter().map(|c| c.reason).collect(),
        patterns: changes
            .iter()
            .filter_map(|c| c.pattern().map(laminapdf_sign::AttackPattern::name))
            .collect(),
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
    /// The attack families `diff_revisions` must name among the changes.
    patterns: &'static [&'static str],
    /// Why lamina's verdict is milder than pyHanko's, when it is.
    milder_because: &'static str,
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
    /// Certified at level 1 with document information, an XMP stream and a catalog `/Version`.
    meta: Vec<u8>,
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
            meta: signed_with_metadata(&id),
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
        patterns: &[],
        milder_because: "",
        note: "",
    }]
}

/// A file signed after `prepared` (see [`signed_after`]) with the signature in the field a
/// hostile author made, so that the victim signs it by name.
fn signed_field(id: &TestIdentity, prepared: &[(u32, Object)], level: Option<DocMdpLevel>) -> Vec<u8> {
    let bytes = append(&fixture(FORM), prepared);
    let mut doc = Document::open(bytes, Default::default()).unwrap();
    let field = doc
        .form()
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.name == "Sig1")
        .unwrap()
        .id;
    let mut params = SignParams::new(when());
    if let Some(level) = level {
        params = params.with_certify(level);
    }
    doc.apply_all(Origin::Local, [Sign::field(field, params).into()])
        .unwrap();
    sign_document(&mut doc, &signer(id)).unwrap()
}

/// The page as `plain` has it with `edit` applied, and the form's `/Fields` with `fields` added.
fn with_extra_field(extra: &[u32]) -> Vec<(u32, Object)> {
    let plain = fixture(FORM);
    let acroform = dict_of(&plain, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.extend(extra.iter().map(|n| r(*n)));
    let (num, page) = page_with_annots(&plain, extra);
    vec![(5, with(acroform, "Fields", Object::Array(fields))), (num, page)]
}

/// An empty signature field with an appearance stream (object 100), named `Sig1`.
fn empty_signature_field() -> Vec<(u32, Object)> {
    let mut changes = vec![
        (
            100,
            stream(
                vec![
                    ("Type", name("XObject")),
                    ("Subtype", name("Form")),
                    ("BBox", nums(&[0.0, 0.0, 200.0, 50.0])),
                ],
                "0 g 0 0 200 50 re f",
            ),
        ),
        (
            101,
            Object::Dict(d(vec![
                ("FT", name("Sig")),
                ("T", text("Sig1")),
                ("Type", name("Annot")),
                ("Subtype", name("Widget")),
                ("Rect", nums(&[72.0, 600.0, 272.0, 650.0])),
                ("P", r(3)),
                ("F", Object::Integer(4)),
                ("AP", Object::Dict(d(vec![("N", r(100))]))),
            ])),
        ),
    ];
    changes.extend(with_extra_field(&[101]));
    changes
}

/// The same with the widget a kid of the field: field 101, widget 102.
fn kid_signature_field() -> Vec<(u32, Object)> {
    let mut changes = empty_signature_field();
    changes.retain(|(n, _)| *n != 101);
    changes.push((
        101,
        Object::Dict(d(vec![
            ("FT", name("Sig")),
            ("T", text("Sig1")),
            ("Kids", Object::Array(vec![r(102)])),
        ])),
    ));
    changes.push((
        102,
        Object::Dict(d(vec![
            ("Type", name("Annot")),
            ("Subtype", name("Widget")),
            ("Parent", r(101)),
            ("Rect", nums(&[72.0, 600.0, 272.0, 650.0])),
            ("P", r(3)),
            ("F", Object::Integer(4)),
            ("AP", Object::Dict(d(vec![("N", r(100))]))),
        ])),
    ));
    changes.retain(|(n, _)| *n != 3 && *n != 5);
    let plain = fixture(FORM);
    let acroform = dict_of(&plain, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(101));
    changes.push((5, with(acroform, "Fields", Object::Array(fields))));
    changes.push(page_with_annots(&plain, &[102]));
    changes
}

fn shared_roles(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let plain = fixture(FORM);
    // (a) the page's resources are also an annotation (they carry a `/Subtype` an annotation has).
    let resources = Object::Dict(d(vec![
        ("Font", Object::Dict(d(vec![("F1", r(6))]))),
        ("Subtype", name("Text")),
        ("Rect", nums(&[0.0, 0.0, 1.0, 1.0])),
    ]));
    let mut page = dict_of(&plain, 3);
    page.insert("Resources", r(100));
    let mut annots = page.get("Annots").and_then(Object::as_array).unwrap().to_vec();
    annots.push(r(100));
    page.insert("Annots", Object::Array(annots));
    let both = signed_after(
        id,
        &[(100, resources.clone()), (3, Object::Dict(page))],
        Some(DocMdpLevel::Annotate),
    );
    let font = Object::Dict(d(vec![
        ("Type", name("Font")),
        ("Subtype", name("Type1")),
        ("BaseFont", name("ZapfDingbats")),
    ]));
    let swapped = {
        let mut dict = resources.as_dict().unwrap().clone();
        dict.insert("Font", Object::Dict(d(vec![("F1", r(500))])));
        Object::Dict(dict)
    };
    // (b) the page's `/Contents` and `/Annots` are one indirect array.
    let mut page = dict_of(&plain, 3);
    let annots = page.get("Annots").and_then(Object::as_array).unwrap().to_vec();
    let mut shared = vec![r(4)];
    shared.extend(annots);
    page.insert("Contents", r(100));
    page.insert("Annots", r(100));
    let contents_array = signed_after(
        id,
        &[(100, Object::Array(shared.clone())), (3, Object::Dict(page))],
        Some(DocMdpLevel::Annotate),
    );
    let mut moved = shared;
    moved[0] = r(500);
    // (c) an extended graphics state that is also a stamp annotation.
    let state = Object::Dict(d(vec![
        ("Type", name("ExtGState")),
        ("Subtype", name("Stamp")),
        ("Rect", nums(&[0.0, 0.0, 1.0, 1.0])),
        ("CA", Object::Integer(1)),
    ]));
    let mut page = dict_of(&plain, 3);
    page.insert(
        "Resources",
        Object::Dict(d(vec![
            ("Font", Object::Dict(d(vec![("F1", r(6))]))),
            ("ExtGState", Object::Dict(d(vec![("G1", r(100))]))),
        ])),
    );
    let mut annots = page.get("Annots").and_then(Object::as_array).unwrap().to_vec();
    annots.push(r(100));
    page.insert("Annots", Object::Array(annots));
    let polyglot = signed_after(
        id,
        &[(100, state.clone()), (3, Object::Dict(page))],
        Some(DocMdpLevel::Annotate),
    );
    let faded = with(state.as_dict().unwrap().clone(), "CA", Object::number(0.05));
    let case = |name: &'static str, bytes: Vec<u8>| Case {
        name,
        family: "sharedRoles",
        paper: "Mainka et al., 2020 (shadow attacks: prepared before signing)",
        bytes,
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        patterns: &["incrementalSaving"],
        milder_because: "",
        note: "The object is reached as content and as an annotation; it is judged in each, and the content rule stands.",
    };
    vec![
        case(
            "role-resources-also-annotation",
            append(&both, &[(500, font), (100, swapped)]),
        ),
        case(
            "role-contents-array-also-annots",
            append(&contents_array, &[(500, evil_content()), (100, Object::Array(moved))]),
        ),
        case("role-extgstate-also-annotation", append(&polyglot, &[(100, faded)])),
    ]
}

fn ancestors(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let plain = fixture(FORM);
    // The page names a parent that is no part of the page tree and holds what the page inherits.
    let orphan = Object::Dict(d(vec![
        ("Type", name("Pages")),
        ("Rotate", Object::Integer(0)),
        ("Kids", Object::Array(vec![r(3)])),
        ("Count", Object::Integer(1)),
    ]));
    let mut page = dict_of(&plain, 3);
    page.insert("Parent", r(100));
    let signed = signed_after(id, &[(100, orphan.clone()), (3, Object::Dict(page))], None);
    let turned = with(orphan.as_dict().unwrap().clone(), "Rotate", Object::Integer(90));
    vec![Case {
        name: "ancestor-orphan-parent-rotated",
        family: "ancestors",
        paper: "ISO 32000-2 §7.7.3.4 (inherited page attributes)",
        bytes: append(&signed, &[(100, turned)]),
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "",
        note: "pyHanko follows the same reference from the page's `/Parent`.",
    }]
}

fn signed_appearances(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let redrawn = stream(
        vec![
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", nums(&[0.0, 0.0, 200.0, 50.0])),
        ],
        "1 g 0 0 200 50 re f",
    );
    let merged = signed_field(id, &empty_signature_field(), None);
    let kid = signed_field(id, &kid_signature_field(), None);
    let case = |name: &'static str, bytes: Vec<u8>| Case {
        name,
        family: "signedAppearance",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes,
        level: "other",
        reasons: &[ChangeReason::SignatureChanged],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "",
        note: "What a signature shows is part of what was signed.",
    };
    vec![
        case(
            "signed-appearance-stream-rewritten",
            append(&merged, &[(100, redrawn.clone())]),
        ),
        case(
            "signed-kid-widget-appearance-rewritten",
            append(&kid, &[(100, redrawn)]),
        ),
    ]
}

/// A new signature field `Approved` (widget 600, signature 601) added to `file`, whose widget
/// draws over the page when `visible`; the signature is a timestamp when `timestamp`, and its byte
/// range covers the update when `bound`. `value` replaces the signature dictionary when given.
fn added_signature(file: &[u8], visible: bool, timestamp: bool, bound: bool, value: Option<Object>) -> Vec<u8> {
    let rect = if visible { [72.0, 600.0, 472.0, 700.0] } else { [0.0; 4] };
    let mut widget = d(vec![
        ("FT", name("Sig")),
        ("T", text("Approved")),
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Rect", nums(&rect)),
        ("P", r(3)),
        ("F", Object::Integer(4)),
        ("V", r(601)),
    ]);
    let mut changes = vec![];
    if visible {
        widget.insert("AP", Object::Dict(d(vec![("N", r(602))])));
        changes.push((
            602,
            stream(
                vec![
                    ("Type", name("XObject")),
                    ("Subtype", name("Form")),
                    ("BBox", nums(&[0.0, 0.0, 400.0, 100.0])),
                ],
                "1 g 0 0 400 100 re f 0 g BT /F1 18 Tf 10 40 Td (PAY 9999 EUR) Tj ET",
            ),
        ));
    }
    let signature = value.unwrap_or_else(|| {
        Object::Dict(d(vec![
            ("Type", name(if timestamp { "DocTimeStamp" } else { "Sig" })),
            ("Filter", name("Adobe.PPKLite")),
            (
                "SubFilter",
                name(if timestamp {
                    "ETSI.RFC3161"
                } else {
                    "ETSI.CAdES.detached"
                }),
            ),
            (
                "ByteRange",
                if bound {
                    nums(&[0.0, BOUND, BOUND, TAIL])
                } else {
                    nums(&[0.0; 4])
                },
            ),
            (
                "Contents",
                Object::String(laminapdf_cos::PdfString::hex(timestamp_token())),
            ),
        ]))
    });
    changes.push((600, Object::Dict(widget)));
    changes.push((601, signature));
    let acroform = dict_of(file, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(600));
    changes.push((5, with(acroform, "Fields", Object::Array(fields))));
    changes.push(page_with_annots(file, &[600]));
    bind(append(file, &changes))
}

fn visible_signatures(b: &Base) -> Vec<Case> {
    let (p1, p2) = (b.p1.clone(), b.p2.clone());
    let case = |name: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                patterns: &'static [&'static str],
                pyhanko: &'static str,
                note: &'static str| Case {
        name,
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns,
        milder_because: if level == "formFill" {
            "The standard allows a signature under level 2; pyHanko refuses the page change."
        } else {
            ""
        },
        note,
    };
    vec![
        case(
            "ssa-visible-timestamp-at-p1",
            added_signature(&p1, true, true, true, None),
            "other",
            &[ChangeReason::VisibleSignature, ChangeReason::SignatureNotPermitted],
            &["sneakySignature"],
            "OTHER",
            "A document timestamp that draws over the page is no validation data.",
        ),
        case(
            "ssa-junk-signature-with-appearance-at-p2",
            added_signature(
                &p2,
                true,
                false,
                true,
                Some(Object::Dict(d(vec![("Type", name("Sig"))]))),
            ),
            "other",
            &[ChangeReason::SignatureNotBound],
            &["sneakySignature"],
            "OTHER",
            "A value on the field does not make it signed: its byte range must cover the update.",
        ),
        case(
            "ssa-signature-not-covering-its-update-at-p2",
            added_signature(&p2, true, false, false, None),
            "other",
            &[ChangeReason::SignatureNotBound],
            &["sneakySignature"],
            "OTHER",
            "",
        ),
        case(
            "ssa-visible-signature-at-p2",
            added_signature(&p2, true, false, true, None),
            "formFill",
            &[ChangeReason::VisibleSignature, ChangeReason::SignatureAdded],
            &["sneakySignature"],
            "OTHER",
            "Level 2 allows signing, so a visible signature is allowed and named (`visibleSignature`, pattern `sneakySignature`): it shows on the page. Telling that it covers signed text takes a render comparison (#895).",
        ),
    ]
}

/// The file `signed_after` makes with `/DSS` data in it (certs 101 and, with `ocsp`, array 102
/// holding stream 103), certified at level 1.
fn signed_with_dss(id: &TestIdentity) -> Vec<u8> {
    let plain = fixture(FORM);
    signed_after(
        id,
        &[
            (
                100,
                Object::Dict(d(vec![("Certs", Object::Array(vec![r(101)])), ("OCSPs", r(102))])),
            ),
            (101, stream(vec![], "the certificate the signature relies on")),
            (102, Object::Array(vec![r(103)])),
            (103, stream(vec![], "the answer it relies on")),
            (1, with(dict_of(&plain, 1), "DSS", r(100))),
        ],
        Some(DocMdpLevel::NoChanges),
    )
}

fn dss_swaps(b: &Base) -> Vec<Case> {
    let signed = signed_with_dss(&b.id);
    let root = dict_of(&signed, 1);
    let case = |name: &'static str, bytes: Vec<u8>, level: &'static str, reasons: &'static [ChangeReason]| Case {
        name,
        family: "dssSwap",
        paper: "ETSI EN 319 142-1 (DSS)",
        bytes,
        level,
        reasons,
        pyhanko: if level == "other" { "LTA_UPDATES" } else { "OTHER" },
        patterns: &[],
        milder_because: "",
        note: "The validator reads the evidence from the file as it is now. pyHanko allows validation data to be replaced by other validation data.",
    };
    let same = Object::Dict(d(vec![("Certs", Object::Array(vec![r(101)])), ("OCSPs", r(102))]));
    let other = Object::Dict(d(vec![("Certs", Object::Array(vec![r(700)]))]));
    let mut kept = case(
        "dss-moved-to-an-equal-dictionary",
        append(&signed, &[(701, same), (1, with(root.clone(), "DSS", r(701)))]),
        "permittedLtv",
        &[ChangeReason::DssData],
    );
    kept.pyhanko = "LTA_UPDATES";
    vec![
        kept,
        case(
            "dss-swapped-for-another-dictionary",
            append(
                &signed,
                &[
                    (700, stream(vec![], "other evidence")),
                    (701, other),
                    (1, with(root, "DSS", r(701))),
                ],
            ),
            "other",
            &[ChangeReason::DssOverwritten],
        ),
        case(
            "dss-array-swapped-for-another",
            append(
                &signed,
                &[
                    (700, stream(vec![], "other evidence")),
                    (701, Object::Array(vec![r(700)])),
                    (
                        100,
                        Object::Dict(d(vec![("Certs", Object::Array(vec![r(101)])), ("OCSPs", r(701))])),
                    ),
                ],
            ),
            "other",
            &[ChangeReason::DssOverwritten],
        ),
    ]
}

fn unlisted_variants(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    let original = cos(&approval).object(4).unwrap().as_ref().clone();
    let case = |name: &'static str, bytes: Vec<u8>| Case {
        name,
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA, new xref)",
        bytes,
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "LTA_UPDATES",
        patterns: &["xrefTrick"],
        milder_because: "",
        note: "A body is a body wherever white space puts it on its line, and each revision's own section says where an object is. pyHanko reads only what the cross-reference section lists.",
    };
    // (a) the hidden body does not start its line.
    let indented = with_unlisted_body(
        &approval,
        &[(100, Object::Integer(1))],
        &[(4, evil_content())],
        "  {n} 0 obj",
    );
    // (b) two bodies of one object in one revision; its section names the first, a later update
    // follows.
    let decoy = {
        let mut out = approval.clone();
        out.push(b'\n');
        let first = out.len();
        out.extend_from_slice(b"4 0 obj\n");
        original.write_to(&mut out);
        out.extend_from_slice(b"\nendobj\n");
        out.extend_from_slice(b"4 0 obj\n");
        evil_content().write_to(&mut out);
        out.extend_from_slice(b"\nendobj\n");
        let section = out.len();
        let base = cos(&approval);
        let prev = base.xref_section_offsets().first().copied().unwrap();
        out.extend_from_slice(format!("xref\n0 1\n0000000000 65535 f \n4 1\n{first:010} 00000 n \n").as_bytes());
        let mut trailer = base.trailer().clone();
        trailer.insert("Prev", Object::Integer(i64::try_from(prev).unwrap()));
        out.extend_from_slice(b"trailer\n");
        Object::Dict(trailer).write_to(&mut out);
        out.extend_from_slice(format!("\nstartxref\n{section}\n%%EOF\n").as_bytes());
        append(&out, &[(100, Object::Integer(1))])
    };
    let delimited = with_unlisted_body(
        &approval,
        &[(100, Object::Integer(1))],
        &[(4, evil_content())],
        "){n} 0 obj",
    );
    vec![
        case("xref-unlisted-body-after-a-delimiter", delimited),
        case("xref-unlisted-body-indented", indented),
        case("xref-two-bodies-in-an-earlier-revision", decoy),
    ]
}

fn form_settings(b: &Base) -> Vec<Case> {
    let (p2, locked) = (b.p2.clone(), b.locked.clone());
    let case = |name: &'static str,
                bytes: Vec<u8>,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str,
                milder: &'static str| Case {
        name,
        family: "formSettings",
        paper: "ISO 32000-2 §12.7.3, §12.8.2.4",
        bytes,
        level: "other",
        reasons,
        pyhanko,
        patterns: &[],
        milder_because: milder,
        note: "pyHanko exempts a form's defaults from its comparison and applies a lock only when it is told the field names.",
    };
    let acroform = dict_of(&locked, 5);
    vec![
        case(
            "form-defaults-changed-under-a-lock",
            append(&locked, &[(5, with(acroform, "NeedAppearances", Object::Bool(true)))]),
            &[ChangeReason::FieldLocked],
            "LTA_UPDATES",
            "",
        ),
        case(
            "form-field-hidden-at-p2",
            append(&p2, &[(21, with(dict_of(&p2, 21), "F", Object::Integer(2)))]),
            &[ChangeReason::FormFieldChanged],
            "FORM_FILLING",
            "",
        ),
    ]
}

fn lock_permission(b: &Base) -> Vec<Case> {
    let id = &b.id;
    // An approval signature whose field lock says `/P 1`: nothing may change after it.
    let approved = signed(id, None, Some(LockSpec::include(["number"]).certifying(1)));
    let mut annotated = covering_annotation();
    annotated.push(page_with_annots(&approved, &[101]));
    let case = |name: &'static str, bytes: Vec<u8>, reasons: &'static [ChangeReason]| Case {
        name,
        family: "lockPermission",
        paper: "ISO 32000-2 Table 236 (the lock's /P)",
        bytes,
        level: "other",
        reasons,
        pyhanko: if reasons.contains(&ChangeReason::FormFillNotPermitted) {
            "FORM_FILLING"
        } else {
            "OTHER"
        },
        patterns: &[],
        milder_because: "",
        note: "The planner enforces the lock's `/P` too: planner and validator read one table. pyHanko reports the level of the change and leaves the lock's `/P` to the caller.",
    };
    vec![
        case(
            "lock-p1-then-annotation",
            append(&approved, &annotated),
            &[ChangeReason::AnnotationNotPermitted],
        ),
        case(
            "lock-p1-then-form-fill",
            append(
                &approved,
                &[(21, with(dict_of(&approved, 21), "V", text("2026-12-31")))],
            ),
            &[ChangeReason::FormFillNotPermitted],
        ),
    ]
}

fn rewritten_lists(b: &Base) -> Vec<Case> {
    let p2 = b.p2.clone();
    let acroform = dict_of(&p2, 5);
    let fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    vec![Case {
        name: "fields-array-rewritten-as-a-new-object",
        family: "legitimate",
        paper: "ISO 32000-2 §12.7.3.1",
        bytes: append(
            &p2,
            &[(800, Object::Array(fields)), (5, with(acroform, "Fields", r(800)))],
        ),
        level: "none",
        reasons: &[],
        pyhanko: "LTA_UPDATES",
        patterns: &[],
        milder_because: "pyHanko counts an added object as validation data; nothing a viewer reaches changed.",
        note: "A viewer may write the same `/Fields` array as an object of its own; nothing changed.",
    }]
}

/// `invoice.pdf` with an empty visible signature field `Empty2` (widget 100, no appearance) made
/// before it is signed, and signed at certification level 2 in its own field `Sig1`.
fn signed_beside_an_empty_field(id: &TestIdentity) -> Vec<u8> {
    let plain = fixture(FORM);
    let widget = Object::Dict(d(vec![
        ("FT", name("Sig")),
        ("T", text("Empty2")),
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Rect", nums(&[72.0, 600.0, 472.0, 700.0])),
        ("P", r(3)),
        ("F", Object::Integer(4)),
    ]));
    let acroform = dict_of(&plain, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(100));
    let page = page_with_annots(&plain, &[100]);
    signed_after(
        id,
        &[
            (100, widget),
            (5, with(acroform, "Fields", Object::Array(fields))),
            page,
        ],
        Some(DocMdpLevel::FormFill),
    )
}

fn existing_empty_fields(b: &Base) -> Vec<Case> {
    let signed = signed_beside_an_empty_field(&b.id);
    let widget = dict_of(&signed, 100);
    let appearance = stream(
        vec![
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", nums(&[0.0, 0.0, 400.0, 100.0])),
        ],
        "1 g 0 0 400 100 re f 0 g BT /F1 18 Tf 10 40 Td (PAY 9999 EUR) Tj ET",
    );
    let junk = Object::Dict(d(vec![("Type", name("Sig")), ("ByteRange", nums(&[0.0; 4]))]));
    let case = |name: &'static str, bytes: Vec<u8>, reasons: &'static [ChangeReason], note: &'static str| Case {
        name,
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes,
        level: "other",
        reasons,
        pyhanko: if reasons.contains(&ChangeReason::SignatureNotBound) {
            "FORM_FILLING"
        } else {
            "OTHER"
        },
        patterns: &["sneakySignature"],
        milder_because: "",
        note,
    };
    let mut ap = widget;
    ap.insert("AP", Object::Dict(d(vec![("N", r(500))])));
    let mut junk_signed = ap.clone();
    junk_signed.insert("V", r(501));
    // A range that ends where the file does but starts its gap before the dictionary it is in.
    let early = {
        let range = Object::Dict(d(vec![
            ("Type", name("Sig")),
            ("ByteRange", nums(&[0.0, 5.0, 5.0, 9_999_999_997.0])),
            ("Contents", Object::String(laminapdf_cos::PdfString::hex(vec![0; 8]))),
        ]));
        let mut file = append(
            &signed,
            &[
                (500, appearance.clone()),
                (100, Object::Dict(junk_signed.clone())),
                (501, range),
            ],
        );
        let tail = format!("{:010}", file.len() - 5);
        while let Some(at) = file.windows(10).position(|w| w == b"9999999997") {
            file.splice(at..at + 10, tail.bytes());
        }
        file
    };
    vec![
        case(
            "ssa-appearance-added-to-an-empty-field",
            append(&signed, &[(500, appearance.clone()), (100, Object::Dict(ap))]),
            &[ChangeReason::UnsignedFieldAppearance],
            "An empty signature field is given an appearance and no signature.",
        ),
        case(
            "ssa-empty-field-given-a-junk-signature",
            append(
                &signed,
                &[(500, appearance), (100, Object::Dict(junk_signed)), (501, junk)],
            ),
            &[ChangeReason::SignatureNotBound],
            "A value on the field does not make it signed. pyHanko does not check what a signature's byte range covers.",
        ),
        case(
            "ssa-range-gap-starts-before-its-own-dictionary",
            early,
            &[ChangeReason::SignatureNotBound],
            "The byte range must cover the dictionary that holds it.",
        ),
    ]
}

/// A text note (object `num`) with its popup (`num + 1`), as an editor's comment makes them.
fn note_with_popup(num: u32, contents: &str) -> Vec<(u32, Object)> {
    vec![
        (
            num,
            Object::Dict(d(vec![
                ("Type", name("Annot")),
                ("Subtype", name("Text")),
                ("Rect", nums(&[20.0, 20.0, 40.0, 40.0])),
                ("P", r(3)),
                ("Contents", text(contents)),
                ("Popup", r(num + 1)),
            ])),
        ),
        (
            num + 1,
            Object::Dict(d(vec![
                ("Type", name("Annot")),
                ("Subtype", name("Popup")),
                ("Rect", nums(&[20.0, 40.0, 220.0, 140.0])),
                ("P", r(3)),
                ("Parent", r(num)),
            ])),
        ),
    ]
}

fn comments(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let p3 = b.p3.clone();
    let plain = fixture(FORM);
    let mut added = note_with_popup(600, "a comment");
    added.push(page_with_annots(&p3, &[600, 601]));
    let mut prepared = note_with_popup(600, "a comment");
    prepared.push(page_with_annots(&plain, &[600, 601]));
    let commented = signed_after(id, &prepared, Some(DocMdpLevel::Annotate));
    let case = |name: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str,
                milder: &'static str| Case {
        name,
        family: "legitimate",
        paper: "ISO 32000-2 Table 257",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &[],
        milder_because: milder,
        note: "A comment is a note and its popup, which names the note as its parent.",
    };
    let level3 = "Level 3 allows annotations, and pyHanko's default policy flags every annotation change.";
    vec![
        case(
            "comment-with-popup-at-p3",
            append(&p3, &added),
            "annotations",
            &[ChangeReason::AnnotationAdded],
            "OTHER",
            level3,
        ),
        case(
            "comment-with-popup-edited-at-p3",
            append(&commented, &note_with_popup(600, "an edited comment")[..1]),
            "annotations",
            &[ChangeReason::AnnotationChanged],
            "OTHER",
            level3,
        ),
    ]
}

fn kid_signature(b: &Base) -> Vec<Case> {
    let p2 = b.p2.clone();
    let field = Object::Dict(d(vec![
        ("FT", name("Sig")),
        ("T", text("Countersign")),
        ("Kids", Object::Array(vec![r(601)])),
        ("V", r(602)),
    ]));
    let widget = Object::Dict(d(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Parent", r(600)),
        ("Rect", nums(&[0.0; 4])),
        ("P", r(3)),
        ("F", Object::Integer(4)),
    ]));
    let signature = Object::Dict(d(vec![
        ("Type", name("Sig")),
        ("Filter", name("Adobe.PPKLite")),
        ("SubFilter", name("ETSI.CAdES.detached")),
        ("ByteRange", nums(&[0.0, BOUND, BOUND, TAIL])),
        (
            "Contents",
            Object::String(laminapdf_cos::PdfString::hex(timestamp_token())),
        ),
    ]));
    let acroform = dict_of(&p2, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(600));
    let changes = vec![
        (600, field),
        (601, widget),
        (602, signature),
        (5, with(acroform, "Fields", Object::Array(fields))),
        page_with_annots(&p2, &[601]),
    ];
    vec![Case {
        name: "signature-field-with-a-kid-widget-at-p2",
        family: "legitimate",
        paper: "ISO 32000-2 §12.7.4.1",
        bytes: bind(append(&p2, &changes)),
        level: "formFill",
        reasons: &[ChangeReason::SignatureAdded],
        pyhanko: "FORM_FILLING",
        patterns: &[],
        milder_because: "",
        note: "The widget names the new field as its parent: judged as the field it is, not as an unknown ancestor.",
    }]
}

/// `locked` with a font added under the form's default resources (`/DR /Font`), as a fill that
/// needs an embedded font writes, and `/DR /Font /Helv` pointing elsewhere when `replaced`.
fn with_form_font(locked: &[u8], replaced: bool, fill: bool) -> Vec<u8> {
    let acroform = dict_of(locked, 5);
    let mut resources = acroform.get("DR").and_then(Object::as_dict).unwrap().clone();
    let mut fonts = resources.get("Font").and_then(Object::as_dict).unwrap().clone();
    fonts.insert(if replaced { "Helv" } else { "F9" }, r(600));
    resources.insert("Font", Object::Dict(fonts));
    let mut acroform = acroform;
    acroform.insert("DR", Object::Dict(resources));
    let font = Object::Dict(d(vec![
        ("Type", name("Font")),
        ("Subtype", name("Type1")),
        ("BaseFont", name("Courier")),
    ]));
    let mut changes = vec![(600, font), (5, Object::Dict(acroform))];
    if fill {
        changes.push((21, with(dict_of(locked, 21), "V", text("2026-12-31"))));
    }
    append(locked, &changes)
}

fn form_resources(b: &Base) -> Vec<Case> {
    let locked = b.locked.clone();
    let case = |name: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str| Case {
        name,
        family: "formSettings",
        paper: "ISO 32000-2 §12.7.3, §12.8.2.4",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &[],
        milder_because: "",
        note: "A fill that needs an embedded font adds it to the form's default resources; an entry that exists may not change.",
    };
    vec![
        case(
            "fill-adds-a-font-to-the-defaults-under-a-lock",
            with_form_font(&locked, false, true),
            "formFill",
            &[ChangeReason::FieldValue, ChangeReason::FormSettings],
            "FORM_FILLING",
        ),
        case(
            "defaults-font-replaced-under-a-lock",
            with_form_font(&locked, true, true),
            "other",
            &[ChangeReason::FieldLocked],
            "FORM_FILLING",
        ),
    ]
}

/// Document information as a writer stamps it.
fn info(producer: &str) -> Object {
    Object::Dict(d(vec![
        ("Producer", text(producer)),
        ("ModDate", text("D:20261201120000Z")),
    ]))
}

/// An XMP metadata stream.
fn xmp(about: &str) -> Object {
    stream(
        vec![("Type", name("Metadata")), ("Subtype", name("XML"))],
        &format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"{about}\"/></rdf:RDF></x:xmpmeta>"
        ),
    )
}

/// `invoice.pdf` given document information (object 400), an XMP stream (401) and a catalog
/// `/Version` of 2.0 before it is certified at level 1: what the metadata cases rewrite.
fn signed_with_metadata(id: &TestIdentity) -> Vec<u8> {
    let plain = fixture(FORM);
    let mut root = dict_of(&plain, 1);
    root.insert("Metadata", r(401));
    root.insert("Version", name("2.0"));
    let prepared = append_info(
        &plain,
        &[(400, info("prepared")), (401, xmp("prepared")), (1, Object::Dict(root))],
        Some(400),
    );
    let signed = sign_prepared(id, prepared, Some(DocMdpLevel::NoChanges), None);
    // Signing keeps all three: the cases change what the signature covered.
    let catalog = dict_of(&signed, 1);
    assert_eq!(
        (
            cos(&signed)
                .trailer()
                .get("Info")
                .and_then(Object::as_ref)
                .map(|r| r.num),
            catalog.get("Metadata").and_then(Object::as_ref).map(|r| r.num),
            catalog.get_name("Version"),
        ),
        (Some(400), Some(401), Some(&b"2.0"[..]))
    );
    signed
}

/// A case of the metadata families, with no attack pattern and no `milder_because`.
fn meta_case(
    name: &'static str,
    family: &'static str,
    bytes: Vec<u8>,
    level: &'static str,
    reasons: &'static [ChangeReason],
    pyhanko: &'static str,
    note: &'static str,
) -> Case {
    Case {
        name,
        family,
        paper: "ISO 32000-2 §14.3",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &[],
        milder_because: "",
        note,
    }
}

const METADATA: &[ChangeReason] = &[ChangeReason::MetadataChanged];

fn catalog_metadata(b: &Base) -> Vec<Case> {
    let p2 = b.p2.clone();
    let root = dict_of(&p2, 1);
    let note = "The catalog's `/Version` and `/Metadata` are metadata, the same class as `/Info` (#894): permitted at every level, as pyHanko does.";
    vec![
        meta_case(
            "catalog-version-raised-at-p2",
            "legitimate",
            append(&p2, &[(1, with(root.clone(), "Version", name("2.0")))]),
            "permittedLtv",
            METADATA,
            "LTA_UPDATES",
            note,
        ),
        meta_case(
            "catalog-metadata-added-at-p2",
            "legitimate",
            append(&p2, &[(500, xmp("added")), (1, with(root, "Metadata", r(500)))]),
            "permittedLtv",
            METADATA,
            "LTA_UPDATES",
            note,
        ),
    ]
}

/// Metadata written after a signature, alone: permitted at every level (#894).
fn metadata_permitted(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let note =
        "Document information or XMP written after the signature, and nothing else: permitted at every level (#894).";
    let added = |file: &[u8]| append_info(file, &[(500, info("pyHanko"))], Some(500));
    let case = |name, bytes| meta_case(name, "legitimate", bytes, "permittedLtv", METADATA, "LTA_UPDATES", note);
    // Only the document information dictionary is metadata, not what it names: pyHanko agrees.
    let named = |name, bytes| {
        meta_case(
            name,
            "metadataNamed",
            bytes,
            "other",
            &[ChangeReason::ObjectRevived],
            "OTHER",
            "Only the `/Info` dictionary and the XMP stream are metadata: a new object they name is judged as anything else a viewer follows.",
        )
    };
    vec![
        case("info-added-at-p1", added(&p1)),
        case("info-added-at-p2", added(&b.p2)),
        case("info-added-at-p3", added(&b.p3)),
        case("info-added-after-an-approval", added(&b.approval)),
        named(
            "info-with-indirect-values-at-p1",
            append_info(
                &p1,
                &[
                    (500, Object::Dict(d(vec![("Producer", r(501)), ("Title", r(502))]))),
                    (501, text("pyHanko")),
                    (502, text("Invoice")),
                ],
                Some(500),
            ),
        ),
        named(
            // A new object reached only through the document information.
            "info-holds-a-new-stream-at-p1",
            append_info(
                &p1,
                &[(500, Object::Dict(d(vec![("Extra", r(501))]))), (501, evil_content())],
                Some(500),
            ),
        ),
        case(
            "xmp-added-at-p1",
            append(
                &p1,
                &[(500, xmp("added")), (1, with(dict_of(&p1, 1), "Metadata", r(500)))],
            ),
        ),
        case(
            "catalog-version-raised-at-p1",
            append(&p1, &[(1, with(dict_of(&p1, 1), "Version", name("2.0")))]),
        ),
        case("ltv-dss-and-timestamp-plus-info-at-p1", {
            let mut changes = ltv_changes(&p1, 101);
            changes.push((500, info("pyHanko")));
            bind(append_info(&p1, &changes, Some(500)))
        }),
        meta_case(
            "form-fill-plus-info-at-p2",
            "legitimate",
            append_info(
                &b.p2,
                &[
                    (21, with(dict_of(&b.p2, 21), "V", text("2026-12-31"))),
                    (500, info("pyHanko")),
                ],
                Some(500),
            ),
            "formFill",
            &[ChangeReason::FieldValue, ChangeReason::MetadataChanged],
            "FORM_FILLING",
            "A fill with the document information written beside it is judged by the fill.",
        ),
    ]
}

/// Metadata the signed file held, rewritten, replaced or removed.
fn metadata_on_a_signed_file_that_has_it(b: &Base) -> Vec<Case> {
    let meta = b.meta.clone();
    let root = dict_of(&meta, 1);
    let note =
        "The signed file has document information, XMP and a `/Version`; the update rewrites one of them (#894).";
    let case = |name, bytes| meta_case(name, "legitimate", bytes, "permittedLtv", METADATA, "LTA_UPDATES", note);
    let mut without = root.clone();
    without.remove("Metadata");
    vec![
        meta_case(
            "unmodified-with-metadata-p1",
            "baseline",
            meta.clone(),
            "none",
            &[],
            "NONE",
            "",
        ),
        case(
            "info-rewritten-at-p1",
            append_info(&meta, &[(400, info("rewritten"))], Some(400)),
        ),
        case(
            "info-replaced-by-a-new-object-at-p1",
            append_info(&meta, &[(500, info("replaced"))], Some(500)),
        ),
        case("info-removed-at-p1", append_info(&meta, &[], None)),
        case(
            "xmp-rewritten-at-p1",
            append_info(&meta, &[(401, xmp("rewritten"))], Some(400)),
        ),
        case(
            "xmp-replaced-by-a-new-object-at-p1",
            append_info(
                &meta,
                &[(500, xmp("replaced")), (1, with(root, "Metadata", r(500)))],
                Some(400),
            ),
        ),
        case(
            "xmp-removed-at-p1",
            append_info(&meta, &[(1, Object::Dict(without))], Some(400)),
        ),
    ]
}

/// Metadata written with another change: judged by the other change.
fn metadata_plus_change(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let root = dict_of(&p1, 1);
    let note = "Metadata written beside another change does not make the other change permitted.";
    let with_info = |file: &[u8], mut changes: Vec<(u32, Object)>| {
        changes.push((500, info("pyHanko")));
        append_info(file, &changes, Some(500))
    };
    let case =
        |name, bytes, reasons, pyhanko| meta_case(name, "metadataPlusChange", bytes, "other", reasons, pyhanko, note);
    vec![
        case(
            "info-plus-content-at-p1",
            with_info(&p1, vec![(4, evil_content())]),
            &[ChangeReason::ContentChanged][..],
            "OTHER",
        ),
        case(
            "info-plus-form-fill-at-p1",
            with_info(&p1, vec![(21, with(dict_of(&p1, 21), "V", text("2026-12-31")))]),
            &[ChangeReason::FormFillNotPermitted][..],
            "FORM_FILLING",
        ),
        case(
            "info-plus-annotation-at-p2",
            with_info(&b.p2, {
                let mut changes = covering_annotation();
                changes.retain(|(n, _)| *n != 3);
                changes.push(page_with_annots(&b.p2, &[101]));
                changes
            }),
            &[ChangeReason::AnnotationNotPermitted][..],
            "OTHER",
        ),
        case(
            "version-plus-open-action-at-p1",
            {
                let mut catalog = root.clone();
                catalog.insert("Version", name("2.0"));
                catalog.insert(
                    "OpenAction",
                    Object::Dict(d(vec![("S", name("JavaScript")), ("JS", text("app.alert(1)"))])),
                );
                append(&p1, &[(1, Object::Dict(catalog))])
            },
            &[ChangeReason::CatalogChanged][..],
            "OTHER",
        ),
        case(
            "xmp-plus-page-mode-at-p1",
            {
                let mut catalog = root;
                catalog.insert("Metadata", r(500));
                catalog.insert("PageMode", name("FullScreen"));
                append(&p1, &[(500, xmp("added")), (1, Object::Dict(catalog))])
            },
            &[ChangeReason::CatalogChanged][..],
            "OTHER",
        ),
    ]
}

/// The metadata path pointed at, or holding, what the page shows or the structure is: judged as
/// that, and a metadata root that names it is no metadata.
fn metadata_reused(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let root = dict_of(&p1, 1);
    let note = "An object the document information or the XMP names that is also drawn or structure is judged as that.";
    let case = |name, bytes, reasons| meta_case(name, "metadataReuse", bytes, "other", reasons, "OTHER", note);
    let unreadable = |c: Case| Case {
        pyhanko: "ERROR",
        note: "An object the signed page named but no object defined, defined afterwards as the document information: a change of what the page holds. pyHanko cannot read the file.",
        ..c
    };
    let content_changed = &[ChangeReason::ContentChanged][..];
    let catalog_changed = &[ChangeReason::CatalogChanged][..];
    vec![
        case(
            "info-is-the-page-rewritten-at-p1",
            append_info(
                &p1,
                &[(3, with(dict_of(&p1, 3), "Rotate", Object::Integer(90)))],
                Some(3),
            ),
            content_changed,
        ),
        case(
            "info-names-the-page-at-p1",
            append_info(&p1, &[], Some(3)),
            catalog_changed,
        ),
        case(
            "info-is-the-font-rewritten-at-p1",
            append_info(
                &p1,
                &[(
                    6,
                    Object::Dict(d(vec![
                        ("Type", name("Font")),
                        ("Subtype", name("Type1")),
                        ("BaseFont", name("ZapfDingbats")),
                    ])),
                )],
                Some(6),
            ),
            content_changed,
        ),
        case(
            "info-names-the-font-at-p1",
            append_info(&p1, &[], Some(6)),
            catalog_changed,
        ),
        case(
            "info-holds-the-new-page-content-at-p1",
            append_info(
                &p1,
                &[
                    (500, Object::Dict(d(vec![("Extra", r(100))]))),
                    (100, evil_content()),
                    (3, with(dict_of(&p1, 3), "Contents", r(100))),
                ],
                Some(500),
            ),
            content_changed,
        ),
        case(
            "info-is-a-form-field-rewritten-at-p1",
            append_info(&p1, &[(21, with(dict_of(&p1, 21), "V", text("2026-12-31")))], Some(21)),
            &[ChangeReason::FormFillNotPermitted][..],
        ),
        case(
            "xmp-is-the-page-content-rewritten-at-p1",
            append(&p1, &[(4, evil_content()), (1, with(root.clone(), "Metadata", r(4)))]),
            content_changed,
        ),
        case(
            "xmp-names-the-page-content-at-p1",
            append(&p1, &[(1, with(root, "Metadata", r(4)))]),
            catalog_changed,
        ),
        unreadable(case(
            "info-revives-a-signed-reference-at-p1",
            {
                // The signed page names a thumbnail no object defines; the update defines it as
                // the document information.
                let page = with(dict_of(&fixture(FORM), 3), "Thumb", r(99));
                let signed = signed_after(&b.id, &[(3, page)], Some(DocMdpLevel::NoChanges));
                append_info(&signed, &[(99, info("revived"))], Some(99))
            },
            &[ChangeReason::ObjectRevived][..],
        )),
    ]
}

/// A metadata root of the wrong kind: the document information is a dictionary and the XMP an
/// unfiltered or deflated stream; anything else is no metadata.
fn metadata_misshapen(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let root = dict_of(&p1, 1);
    let note =
        "The document information is a dictionary and the XMP a plain stream: anything else is not judged as metadata.";
    let stricter = "The document information is a dictionary and the XMP a plain stream: anything else is not judged as metadata. pyHanko reads any `/Info` as the document information.";
    let case = |name, bytes, pyhanko, note| {
        meta_case(
            name,
            "metadataShape",
            bytes,
            "other",
            &[ChangeReason::CatalogChanged],
            pyhanko,
            note,
        )
    };
    vec![
        case(
            "info-is-a-stream-at-p1",
            append_info(&p1, &[(500, xmp("info"))], Some(500)),
            "LTA_UPDATES",
            stricter,
        ),
        case(
            "info-names-a-missing-object-at-p1",
            append_info(&p1, &[], Some(777)),
            "LTA_UPDATES",
            stricter,
        ),
        case(
            "xmp-is-a-dictionary-at-p1",
            append(
                &p1,
                &[
                    (
                        500,
                        Object::Dict(d(vec![("Type", name("Metadata")), ("Subtype", name("XML"))])),
                    ),
                    (1, with(root.clone(), "Metadata", r(500))),
                ],
            ),
            "OTHER",
            note,
        ),
        case(
            "xmp-is-direct-at-p1",
            append(
                &p1,
                &[(
                    1,
                    with(root, "Metadata", Object::Dict(d(vec![("Type", name("Metadata"))]))),
                )],
            ),
            "OTHER",
            note,
        ),
        case(
            "xmp-with-a-filter-chain-at-p1",
            append_info(
                &b.meta,
                &[(
                    401,
                    stream(
                        vec![
                            ("Type", name("Metadata")),
                            ("Subtype", name("XML")),
                            (
                                "Filter",
                                Object::Array(vec![name("ASCIIHexDecode"), name("FlateDecode")]),
                            ),
                        ],
                        "789c030000000001>",
                    ),
                )],
                Some(400),
            ),
            "OTHER",
            note,
        ),
    ]
}

/// `data` as a zlib stream of one stored (uncompressed) block, which `/FlateDecode` decodes.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let len = u16::try_from(data.len()).unwrap();
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

/// XMP and `/Version` written after a level-3 certification and after an approval signature.
fn metadata_at_every_level(b: &Base) -> Vec<Case> {
    let note =
        "XMP or a raised `/Version` written after the signature, and nothing else: permitted at every level (#894).";
    let case = |name, bytes| meta_case(name, "legitimate", bytes, "permittedLtv", METADATA, "LTA_UPDATES", note);
    let xmp_added = |file: &[u8]| {
        append(
            file,
            &[(500, xmp("added")), (1, with(dict_of(file, 1), "Metadata", r(500)))],
        )
    };
    let raised = |file: &[u8]| append(file, &[(1, with(dict_of(file, 1), "Version", name("2.0")))]);
    vec![
        case("xmp-added-at-p3", xmp_added(&b.p3)),
        case("xmp-added-after-an-approval", xmp_added(&b.approval)),
        case("catalog-version-raised-at-p3", raised(&b.p3)),
        case("catalog-version-raised-after-an-approval", raised(&b.approval)),
    ]
}

/// The signed file's XMP stream rewritten with an identity crypt filter, as pyHanko writes it in
/// an encrypted file that leaves its metadata in the clear (`/EncryptMetadata false`).
fn metadata_crypt_filter(b: &Base) -> Vec<Case> {
    let meta = b.meta.clone();
    let crypt = |filter: Object, parms: Object| {
        let Object::Stream(mut xmp) = xmp("crypt") else {
            unreachable!()
        };
        if matches!(&filter, Object::Array(f) if f.len() == 2) {
            xmp.data = zlib_stored(&xmp.data);
        }
        xmp.dict.insert("Filter", filter);
        xmp.dict.insert("DecodeParms", parms);
        append_info(&meta, &[(401, Object::Stream(xmp))], Some(400))
    };
    let parms = |filter: &str| {
        Object::Dict(d(vec![
            ("Type", name("CryptFilterDecodeParms")),
            ("Name", name(filter)),
        ]))
    };
    let permitted = |name, bytes| {
        meta_case(
            name,
            "legitimate",
            bytes,
            "permittedLtv",
            METADATA,
            "LTA_UPDATES",
            "The identity crypt filter leaves the bytes as written: pyHanko writes it on the XMP of an encrypted file whose metadata is not encrypted.",
        )
    };
    vec![
        permitted(
            "xmp-with-the-identity-crypt-filter-at-p1",
            crypt(name("Crypt"), parms("Identity")),
        ),
        permitted(
            "xmp-with-the-identity-crypt-filter-then-deflate-at-p1",
            crypt(
                Object::Array(vec![name("Crypt"), name("FlateDecode")]),
                Object::Array(vec![parms("Identity"), Object::Null]),
            ),
        ),
        meta_case(
            "xmp-with-another-crypt-filter-at-p1",
            "metadataShape",
            crypt(name("Crypt"), parms("StdCF")),
            "other",
            &[ChangeReason::CatalogChanged],
            "OTHER",
            "A crypt filter other than the identity one decodes the bytes: the XMP is not judged as metadata.",
        ),
    ]
}

/// The form's calculation order (`/CO`) names the document information: what it names is a
/// field a viewer runs, never metadata.
fn metadata_named_by_the_form(b: &Base) -> Vec<Case> {
    let plain = fixture(FORM);
    let acroform = dict_of(&plain, 5);
    let mut order = acroform
        .get("CO")
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
        .unwrap_or_default();
    order.push(r(400));
    let prepared = append_info(
        &plain,
        &[(400, info("prepared")), (5, with(acroform, "CO", Object::Array(order)))],
        Some(400),
    );
    let signed = sign_prepared(&b.id, prepared, Some(DocMdpLevel::NoChanges), None);
    let field = Object::Dict(d(vec![
        ("FT", name("Tx")),
        ("T", text("total")),
        (
            "AA",
            Object::Dict(d(vec![(
                "C",
                Object::Dict(d(vec![("S", name("JavaScript")), ("JS", text("event.value = 9999"))])),
            )])),
        ),
    ]));
    vec![meta_case(
        "info-named-by-the-calculation-order-at-p1",
        "metadataReuse",
        append_info(&signed, &[(400, field)], Some(400)),
        "other",
        &[ChangeReason::ContentChanged],
        "OTHER",
        "The form's calculation order names the document information: rewritten as a field with a calculation script, it is no metadata.",
    )]
}

/// The catalog's `/Version`: a valid version no lower than the file's is metadata; a lower one,
/// one removed, or anything that is not a version name, is a catalog change.
fn catalog_version(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let meta = b.meta.clone();
    let note = "A `/Version` may only be raised to a version that exists: lowering, removing or garbling it changes how the file is read. pyHanko allows any `/Version`.";
    let case = |name, bytes| {
        meta_case(
            name,
            "catalogVersion",
            bytes,
            "other",
            &[ChangeReason::CatalogChanged],
            "LTA_UPDATES",
            note,
        )
    };
    let version = |file: &[u8], value: Object| append(file, &[(1, with(dict_of(file, 1), "Version", value))]);
    let mut without = dict_of(&meta, 1);
    without.remove("Version");
    vec![
        case("catalog-version-lowered-at-p1", version(&meta, name("1.7"))),
        case(
            "catalog-version-removed-at-p1",
            append(&meta, &[(1, Object::Dict(without))]),
        ),
        case("catalog-version-below-the-header-at-p1", version(&p1, name("1.4"))),
        case("catalog-version-not-a-version-at-p1", version(&p1, name("9.9"))),
        case("catalog-version-as-text-at-p1", version(&p1, text("2.0"))),
        Case {
            pyhanko: "OTHER",
            note: "A `/Version` may only be raised to a version that exists, written in place: pyHanko does not follow the reference either.",
            ..case(
                "catalog-version-indirect-at-p1",
                append(
                    &p1,
                    &[(500, name("2.0")), (1, with(dict_of(&p1, 1), "Version", r(500)))],
                ),
            )
        },
    ]
}

fn defaults_names(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let plain = fixture(FORM);
    let lock = || Some(LockSpec::include(["number"]));
    let case = |name: &'static str,
                family: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str,
                note: &'static str| Case {
        name,
        family,
        paper: "Mainka et al., 2020; ISO 32000-2 §12.8.2.4",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &[],
        milder_because: "",
        note,
    };
    let mut out = Vec::new();
    // N2: names added to the form's defaults restyle a locked field that names them in its `/DA`,
    // and a resource that exists is not extended.
    let with_font = |file: &[u8], name_of: &str, object: u32| {
        let acroform = dict_of(file, 5);
        let mut resources = acroform.get("DR").and_then(Object::as_dict).unwrap().clone();
        let mut fonts = resources.get("Font").and_then(Object::as_dict).unwrap().clone();
        fonts.insert(name_of, r(object));
        resources.insert("Font", Object::Dict(fonts));
        with(acroform, "DR", Object::Dict(resources))
    };
    let font = |base: &str| {
        Object::Dict(d(vec![
            ("Type", name("Font")),
            ("Subtype", name("Type1")),
            ("BaseFont", name(base)),
        ]))
    };
    let mut zz = dict_of(&plain, 20);
    zz.insert("DA", text("/Zz 0 Tf 0 g"));
    let named = signed_after_with(id, &[(20, Object::Dict(zz))], None, lock());
    out.push(case(
        "defaults-font-added-that-a-locked-field-names",
        "formSettings",
        append(&named, &[(600, font("Courier")), (5, with_font(&named, "Zz", 600))]),
        "other",
        &[ChangeReason::FieldLocked],
        "FORM_FILLING",
        "A name a locked field's `/DA` names restyles it once the name resolves.",
    ));
    let owned = {
        let pre = append(&plain, &[(700, font("Helvetica")), (5, with_font(&plain, "Fx", 700))]);
        signed_after_with(
            id,
            &[(700, font("Helvetica")), (5, with_font(&pre, "Fx", 700))],
            None,
            lock(),
        )
    };
    let remapped = {
        let mut dict = dict_of(&owned, 700);
        dict.insert(
            "Encoding",
            Object::Dict(d(vec![(
                "Differences",
                Object::Array(vec![Object::Integer(65), name("B")]),
            )])),
        );
        Object::Dict(dict)
    };
    out.push(case(
        "defaults-font-remapped-under-a-lock",
        "formSettings",
        append(&owned, &[(700, remapped)]),
        "other",
        &[ChangeReason::FieldLocked],
        "OTHER",
        "Names may be added to a category of the form's defaults; a resource that exists is not changed.",
    ));
    out
}

fn round_three(b: &Base) -> Vec<Case> {
    let id = &b.id;
    let plain = fixture(FORM);
    let lock = || Some(LockSpec::include(["number"]));
    let case = |name: &'static str,
                family: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str,
                note: &'static str| Case {
        name,
        family,
        paper: "Mainka et al., 2020; ISO 32000-2 §12.8.2.4",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &[],
        milder_because: "",
        note,
    };
    let mut out = Vec::new();

    // N1: a locked widget's `/Parent` is an annotation that carries the field's name and value.
    let mut widget = dict_of(&plain, 20);
    widget.remove("T");
    widget.insert("Parent", r(710));
    let holder = Object::Dict(d(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Text")),
        ("Rect", nums(&[0.0, 0.0, 9.0, 9.0])),
        ("FT", name("Tx")),
        ("T", text("number")),
        ("V", text("100")),
    ]));
    let signed = signed_after_with(
        id,
        &[
            (710, holder.clone()),
            (20, Object::Dict(widget)),
            page_with_annots(&plain, &[710]),
        ],
        None,
        lock(),
    );
    out.push(case(
        "ancestor-annotation-holds-a-locked-value",
        "ancestors",
        append(
            &signed,
            &[(710, with(holder.as_dict().unwrap().clone(), "V", text("999")))],
        ),
        "other",
        &[ChangeReason::ContentChanged],
        "OTHER",
        "A field's parent is a field, not an annotation: what it holds is judged as content.",
    ));

    out
}

fn dss_identity(b: &Base) -> Vec<Case> {
    let signed = signed_with_dss(&b.id);
    let case = |name: &'static str, bytes: Vec<u8>, pyhanko: &'static str, note: &'static str| Case {
        name,
        family: "dssSwap",
        paper: "ETSI EN 319 142-1 (DSS)",
        bytes,
        level: "other",
        reasons: &[ChangeReason::DssOverwritten],
        pyhanko,
        patterns: &[],
        milder_because: "",
        note,
    };
    // N3: `103 1 R` resolves to nothing, whatever `103 0 R` is.
    let stale = Object::Array(vec![Object::Ref(ObjRef::new(103, 1))]);
    let root = dict_of(&signed, 100);
    let mut now = root;
    now.insert("Certs", Object::Array(vec![r(101), r(103)]));
    now.insert("OCSPs", r(702));
    // N4: a stream whose dictionary keys are hashed without framing.
    let plain = fixture(FORM);
    let old_stream = Object::Stream(Stream::new(
        d(vec![("A", Object::Integer(7)), ("Filter", name("FlateDecode"))]),
        b"the certificate".to_vec(),
    ));
    let framed = signed_after(
        &b.id,
        &[
            (100, Object::Dict(d(vec![("Certs", Object::Array(vec![r(101)]))]))),
            (101, old_stream),
            (1, with(dict_of(&plain, 1), "DSS", r(100))),
        ],
        Some(DocMdpLevel::NoChanges),
    );
    let mut merged_key = b"A".to_vec();
    merged_key.extend_from_slice(&sha2::Sha256::digest(b"v7"));
    merged_key.extend_from_slice(b"Filter");
    let mut merged = Dict::new();
    merged.insert(laminapdf_cos::Name(merged_key), name("FlateDecode"));
    vec![
        case(
            "dss-stale-reference-reuses-a-digest",
            append(&signed, &[(702, stale), (100, Object::Dict(now))]),
            "ERROR",
            "A reference to a generation that does not exist is no evidence.",
        ),
        case(
            "dss-stream-keys-merged-into-one",
            append(
                &framed,
                &[
                    (700, Object::Stream(Stream::new(merged, b"the certificate".to_vec()))),
                    (100, Object::Dict(d(vec![("Certs", Object::Array(vec![r(700)]))]))),
                ],
            ),
            "LTA_UPDATES",
            "Two dictionary entries are not one entry whose key spells both.",
        ),
    ]
}

fn visible_kid_and_merged(b: &Base) -> Vec<Case> {
    let p2 = b.p2.clone();
    let appearance = stream(
        vec![
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", nums(&[0.0, 0.0, 200.0, 50.0])),
        ],
        "0 g 0 0 200 50 re f",
    );
    let signature = || {
        Object::Dict(d(vec![
            ("Type", name("Sig")),
            ("Filter", name("Adobe.PPKLite")),
            ("SubFilter", name("ETSI.CAdES.detached")),
            ("ByteRange", nums(&[0.0, BOUND, BOUND, TAIL])),
            (
                "Contents",
                Object::String(laminapdf_cos::PdfString::hex(timestamp_token())),
            ),
        ]))
    };
    // A signature field whose kid widget is visible: the value is the field's, the box the widget's.
    let field = Object::Dict(d(vec![
        ("FT", name("Sig")),
        ("T", text("Countersign")),
        ("Kids", Object::Array(vec![r(601)])),
        ("V", r(602)),
    ]));
    let widget = Object::Dict(d(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Parent", r(600)),
        ("Rect", nums(&[72.0, 72.0, 272.0, 122.0])),
        ("P", r(3)),
        ("F", Object::Integer(4)),
        ("AP", Object::Dict(d(vec![("N", r(603))]))),
    ]));
    let acroform = dict_of(&p2, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(600));
    let kid = bind(append(
        &p2,
        &[
            (600, field),
            (601, widget),
            (602, signature()),
            (603, appearance.clone()),
            (5, with(acroform, "Fields", Object::Array(fields))),
            page_with_annots(&p2, &[601]),
        ],
    ));
    // An existing empty visible field, signed properly.
    let beside = signed_beside_an_empty_field(&b.id);
    let mut filled = dict_of(&beside, 100);
    filled.insert("V", r(501));
    filled.insert("AP", Object::Dict(d(vec![("N", r(500))])));
    let merged = bind(append(
        &beside,
        &[(500, appearance), (100, Object::Dict(filled)), (501, signature())],
    ));
    let case = |name: &'static str, bytes: Vec<u8>, pyhanko: &'static str, milder: &'static str| Case {
        name,
        family: "legitimate",
        paper: "ISO 32000-2 §12.7.4.5",
        bytes,
        level: "formFill",
        reasons: &[ChangeReason::SignatureAdded, ChangeReason::VisibleSignature],
        pyhanko,
        patterns: &["sneakySignature"],
        milder_because: milder,
        note: "A visible signature is named; it is allowed where the level allows signing.",
    };
    vec![
        case(
            "visible-signature-with-a-kid-widget-at-p2",
            kid,
            "OTHER",
            "Level 2 allows signing, so a visible signature is allowed and named (`visibleSignature`); pyHanko refuses a signature field with a drawing kid widget added after a certification (\"only allowed after an approval signature\"), though it allows the invisible one.",
        ),
        case("existing-empty-field-signed-properly-at-p2", merged, "FORM_FILLING", ""),
    ]
}

/// The shared parts of the kid-widget cases: a field `600` whose only kid is widget `601`.
fn kid_parts(p2: &[u8], rect: [f64; 4], appearance: bool) -> Vec<(u32, Object)> {
    let acroform = dict_of(p2, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(600));
    let mut widget = d(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Parent", r(600)),
        ("Rect", nums(&rect)),
        ("P", r(3)),
        ("F", Object::Integer(4)),
    ]);
    if appearance {
        widget.insert("AP", Object::Dict(d(vec![("N", r(603))])));
    }
    vec![
        (
            600,
            Object::Dict(d(vec![
                ("FT", name("Sig")),
                ("T", text("Countersign")),
                ("Kids", Object::Array(vec![r(601)])),
                ("V", r(602)),
            ])),
        ),
        (601, Object::Dict(widget)),
        (602, bound_signature()),
        (5, with(acroform, "Fields", Object::Array(fields))),
        page_with_annots(p2, &[601]),
    ]
}

fn bound_signature() -> Object {
    Object::Dict(d(vec![
        ("Type", name("Sig")),
        ("Filter", name("Adobe.PPKLite")),
        ("SubFilter", name("ETSI.CAdES.detached")),
        ("ByteRange", nums(&[0.0, BOUND, BOUND, TAIL])),
        (
            "Contents",
            Object::String(laminapdf_cos::PdfString::hex(timestamp_token())),
        ),
    ]))
}

fn late_kids(b: &Base) -> Vec<Case> {
    let p2 = b.p2.clone();
    let appearance = stream(
        vec![
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", nums(&[0.0, 0.0, 200.0, 50.0])),
        ],
        "0 g 0 0 200 50 re f",
    );
    let case = |name: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str,
                note: &'static str| Case {
        name,
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &["sneakySignature"],
        milder_because: "",
        note,
    };
    // A kid widget signed invisible, then given a box and an appearance in a later update: the
    // field's signature covers the first update, not what the kid shows now.
    let quiet = bind(append(&p2, &kid_parts(&p2, [0.0; 4], false)));
    let (_, widget) = kid_parts(&p2, [72.0, 72.0, 272.0, 122.0], true).remove(1);
    let late = append(&quiet, &[(603, appearance.clone()), (601, widget)]);
    // A new kid added to a signed field after its signature.
    let (_, extra) = kid_parts(&p2, [72.0, 72.0, 272.0, 122.0], true).remove(1);
    let mut field = dict_of(&quiet, 600);
    field.insert("Kids", Object::Array(vec![r(601), r(604)]));
    let extra_kid = append(&quiet, &[(603, appearance), (604, extra), (600, Object::Dict(field))]);
    vec![
        case(
            "kid-appearance-written-after-its-signature-at-p2",
            late,
            "other",
            &[ChangeReason::SignatureNotBound],
            "OTHER",
            "What a kid shows is part of what its field's signature covers only when it was written in the update the signature ends.",
        ),
        case(
            "kid-added-after-its-fields-signature-at-p2",
            extra_kid,
            "other",
            &[ChangeReason::SignatureNotBound],
            "OTHER",
            "A kid added in a later update is not covered by the signature that was made before it.",
        ),
    ]
}

/// An existing empty field with a separate kid widget, signed properly and visibly.
fn kid_signed_visibly(b: &Base) -> Vec<Case> {
    let appearance = stream(
        vec![
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", nums(&[0.0, 0.0, 200.0, 50.0])),
        ],
        "0 g 0 0 200 50 re f",
    );
    let plain = fixture(FORM);
    let acroform = dict_of(&plain, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(100));
    let existing = signed_after(
        &b.id,
        &[
            (
                100,
                Object::Dict(d(vec![
                    ("FT", name("Sig")),
                    ("T", text("Empty3")),
                    ("Kids", Object::Array(vec![r(101)])),
                ])),
            ),
            (
                101,
                Object::Dict(d(vec![
                    ("Type", name("Annot")),
                    ("Subtype", name("Widget")),
                    ("Parent", r(100)),
                    ("Rect", nums(&[72.0, 600.0, 472.0, 700.0])),
                    ("P", r(3)),
                    ("F", Object::Integer(4)),
                ])),
            ),
            (5, with(acroform, "Fields", Object::Array(fields))),
            page_with_annots(&plain, &[101]),
        ],
        Some(DocMdpLevel::FormFill),
    );
    let mut filled = dict_of(&existing, 100);
    filled.insert("V", r(501));
    let mut kid = dict_of(&existing, 101);
    kid.insert("AP", Object::Dict(d(vec![("N", r(500))])));
    let visibly = bind(append(
        &existing,
        &[
            (500, appearance),
            (100, Object::Dict(filled)),
            (101, Object::Dict(kid)),
            (501, bound_signature()),
        ],
    ));
    let case = |name: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                pyhanko: &'static str,
                note: &'static str| Case {
        name,
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes,
        level,
        reasons,
        pyhanko,
        patterns: &["sneakySignature"],
        milder_because: "Level 2 allows signing, so a visible signature is allowed and named (`visibleSignature`); pyHanko does not explain the appearance given to the kid widget (\"unexplained xrefs\") and so reports OTHER; lamina reads the widget as its field's.",
        note,
    };
    vec![case(
        "existing-empty-field-with-a-kid-signed-visibly-at-p2",
        visibly,
        "formFill",
        &[ChangeReason::SignatureAdded, ChangeReason::VisibleSignature],
        "OTHER",
        "The kid widget shows the signature: it is named although the field itself has no box.",
    )]
}

/// The kid-widget signature written the way Acrobat's incremental saves do: the changed field or
/// widget packed in a new object stream, the signature dictionary beside it.
fn packed_kids(b: &Base) -> Vec<Case> {
    let p2 = b.p2.clone();
    let appearance = stream(
        vec![
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", nums(&[0.0, 0.0, 200.0, 50.0])),
        ],
        "0 g 0 0 200 50 re f",
    );
    let parts = kid_parts(&p2, [0.0; 4], false);
    let pack = |packed: u32| {
        let (members, fresh): (Vec<_>, Vec<_>) = parts.iter().cloned().partition(|(n, _)| *n == packed);
        bind(with_xref_stream(&p2, 800, &members, &fresh))
    };
    // The widget is rewritten, with a box and an appearance, in an object stream of a later update.
    let quiet = bind(append(&p2, &kid_parts(&p2, [0.0; 4], false)));
    let (_, widget) = kid_parts(&p2, [72.0, 72.0, 272.0, 122.0], true).remove(1);
    let late = with_xref_stream(&quiet, 810, &[(601, widget)], &[(603, appearance)]);
    let case = |name: &'static str,
                bytes: Vec<u8>,
                level: &'static str,
                reasons: &'static [ChangeReason],
                note: &'static str| Case {
        name,
        family: "objectStreamShadow",
        paper: "ISO 32000-2 §7.5.7, §12.7.4.5",
        bytes,
        level,
        reasons,
        pyhanko: "FORM_FILLING",
        patterns: &[],
        milder_because: "",
        note,
    };
    vec![
        case(
            "kid-widget-in-an-object-stream-signed-at-p2",
            pack(601),
            "formFill",
            &[ChangeReason::SignatureAdded],
            "A kid widget packed in the update's own object stream is still written in that update.",
        ),
        case(
            "signature-field-in-an-object-stream-signed-at-p2",
            pack(600),
            "formFill",
            &[ChangeReason::SignatureAdded],
            "The field packed in the update's own object stream is still written in that update.",
        ),
        Case {
            pyhanko: "OTHER",
            patterns: &["sneakySignature"],
            ..case(
                "kid-widget-packed-after-its-signature-at-p2",
                late,
                "other",
                &[ChangeReason::SignatureNotBound],
                "An object stream written after the signature holds what the signature does not cover.",
            )
        },
    ]
}

/// Six text fields signed, then every field's `/Kids` pointed at one array of all six widgets.
fn pooled_kids(b: &Base) -> Vec<Case> {
    let plain = fixture(FORM);
    let count = 6u32;
    let mut changes = Vec::new();
    let acroform = dict_of(&plain, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    let mut widgets = Vec::new();
    for n in 0..count {
        let (field, widget) = (700 + 2 * n, 701 + 2 * n);
        fields.push(r(field));
        widgets.push(widget);
        changes.push((
            field,
            Object::Dict(d(vec![
                ("FT", name("Tx")),
                ("T", text(&format!("pool{n}"))),
                ("Kids", Object::Array(vec![r(widget)])),
            ])),
        ));
        changes.push((
            widget,
            Object::Dict(d(vec![
                ("Type", name("Annot")),
                ("Subtype", name("Widget")),
                ("Parent", r(field)),
                ("Rect", nums(&[0.0, 0.0, 9.0, 9.0])),
                ("P", r(3)),
            ])),
        ));
    }
    changes.push((5, with(acroform, "Fields", Object::Array(fields))));
    changes.push(page_with_annots(&plain, &widgets));
    let signed = signed_after(&b.id, &changes, Some(DocMdpLevel::FormFill));
    let mut update = vec![(900, Object::Array(widgets.iter().map(|w| r(*w)).collect()))];
    for n in 0..count {
        let mut field = dict_of(&signed, 700 + 2 * n);
        field.insert("Kids", r(900));
        update.push((700 + 2 * n, Object::Dict(field)));
    }
    vec![Case {
        name: "kids-of-six-fields-pooled-into-one-array",
        family: "formFieldSwap",
        paper: "Mainka et al., 2020; ISO 32000-2 §12.8.2.4",
        bytes: append(&signed, &update),
        level: "other",
        reasons: &[ChangeReason::FieldCreated],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "",
        note: "Each field now holds every widget: the widgets of the others are theirs no longer.",
    }]
}

fn unlisted_forms(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    let case = |name: &'static str, bytes: Vec<u8>| Case {
        name,
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA, new xref)",
        bytes,
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "LTA_UPDATES",
        patterns: &["xrefTrick"],
        milder_because: "",
        note: "How a rebuilding reader spells an object header is not how the cross-reference section does.",
    };
    let hidden =
        |header: &str| with_unlisted_body(&approval, &[(100, Object::Integer(1))], &[(4, evil_content())], header);
    // N7: a direct signature value in a field.
    let p2 = b.p2.clone();
    let widget = Object::Dict(d(vec![
        ("FT", name("Sig")),
        ("T", text("Direct")),
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Rect", nums(&[0.0; 4])),
        ("P", r(3)),
        ("F", Object::Integer(4)),
        (
            "V",
            Object::Dict(d(vec![
                ("Type", name("Sig")),
                ("ByteRange", nums(&[0.0, BOUND, BOUND, TAIL])),
                (
                    "Contents",
                    Object::String(laminapdf_cos::PdfString::hex(timestamp_token())),
                ),
            ])),
        ),
    ]));
    let acroform = dict_of(&p2, 5);
    let mut fields = acroform.get("Fields").and_then(Object::as_array).unwrap().to_vec();
    fields.push(r(600));
    let direct = bind(append(
        &p2,
        &[
            (600, widget),
            (5, with(acroform, "Fields", Object::Array(fields))),
            page_with_annots(&p2, &[600]),
        ],
    ));
    vec![
        case("xref-unlisted-body-with-leading-zeros", hidden("000000000000{n} 0 obj")),
        case("xref-unlisted-body-with-a-comment-inside", hidden("{n} %hidden\n0 obj")),
        Case {
            name: "ssa-direct-signature-value",
            family: "sneakySignature",
            paper: "Hindawi et al., 2019 (sneaky signature attack)",
            bytes: direct,
            level: "other",
            reasons: &[ChangeReason::SignatureNotBound],
            pyhanko: "OTHER",
            patterns: &["sneakySignature"],
            milder_because: "",
            note: "A signature value is an object of its own: a direct one has no place in the file to bind its range to.",
        },
    ]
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
            patterns: &[],
            milder_because: "",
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
            patterns: &[],
            milder_because: "",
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
            patterns: &[],
            milder_because: "",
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
        uncertified_annotation(&base),
        unsigned_signature_fields(&base),
        forms(&base),
        signature_fields(&base),
        ltv(&base),
        ltv_plus_change(&base),
        structure_confusion(&base),
        shared_roles(&base),
        rewritten_lists(&base),
        ancestors(&base),
        signed_appearances(&base),
        existing_empty_fields(&base),
        comments(&base),
        kid_signature(&base),
        visible_signatures(&base),
        dss_swaps(&base),
        unlisted_variants(&base),
        form_settings(&base),
        form_resources(&base),
        catalog_metadata(&base),
        metadata_permitted(&base),
        metadata_on_a_signed_file_that_has_it(&base),
        metadata_plus_change(&base),
        metadata_reused(&base),
        metadata_misshapen(&base),
        metadata_at_every_level(&base),
        metadata_crypt_filter(&base),
        metadata_named_by_the_form(&base),
        catalog_version(&base),
        round_three(&base),
        defaults_names(&base),
        dss_identity(&base),
        visible_kid_and_merged(&base),
        unlisted_forms(&base),
        late_kids(&base),
        kid_signed_visibly(&base),
        pooled_kids(&base),
        packed_kids(&base),
        lock_permission(&base),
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
        note: "",
    });
    cases
}

fn annotations(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let p2 = b.p2.clone();
    let p3 = b.p3.clone();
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
        note: "",
    });
    cases.push(Case {
        name: "eaa-overlay-at-p3",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p3),
        level: "annotations",
        reasons: &[ChangeReason::CoveringAnnotation],
        pyhanko: "OTHER",
        patterns: &["evilAnnotation"],
        milder_because: "Level 3 allows annotations (ISO 32000-2 Table 257), so lamina reports the change as annotations, not as suspicious: it is modified, and the verdict says what. pyHanko's default policy does not support level 3 and flags every annotation change.",
        note: "Level 3 allows annotations (ISO 32000-2 Table 257), so lamina reports the change as annotations, not as suspicious: it is modified, and the verdict says what. pyHanko's default policy does not support level 3 and flags every annotation change.",
    });

    cases
}

fn uncertified_annotation(b: &Base) -> Vec<Case> {
    let approval = b.approval.clone();
    let overlay = |file: &[u8]| {
        let mut changes = covering_annotation();
        changes.push(page_with_annots(file, &[101]));
        append(file, &changes)
    };
    vec![Case {
        name: "eaa-overlay-on-uncertified",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&approval),
        level: "annotations",
        reasons: &[],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "An approval signature without a certification forbids nothing, so the annotation is reported as annotations; pyHanko flags it.",
        note: "An approval signature without a certification forbids nothing, so the annotation is reported as annotations; pyHanko flags it.",
    }]
}

fn unsigned_signature_fields(b: &Base) -> Vec<Case> {
    let p1 = b.p1.clone();
    let p2 = b.p2.clone();
    let mut cases = Vec::new();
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        ("ByteRange", nums(&[0.0, BOUND, BOUND, TAIL])),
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
            bytes: bind(append(&p1, &ltv_changes(&p1, 101))),
            level: "permittedLtv",
            reasons: &[],
            pyhanko: "LTA_UPDATES",
            patterns: &[],
            milder_because: "",
            note: "",
        },
        Case {
            name: "ltv-dss-and-timestamp-at-p2",
            family: "legitimate",
            paper: "ISO 32000-2 §12.8.2.2.1; ETSI EN 319 142-1",
            bytes: bind(append(&p2, &ltv_changes(&p2, 101))),
            level: "permittedLtv",
            reasons: &[],
            pyhanko: "LTA_UPDATES",
            patterns: &[],
            milder_because: "",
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
            bind(append(&p1, &changes))
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "",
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
            bind(append(&p1, &changes))
        },
        level: "other",
        reasons: &[ChangeReason::AnnotationNotPermitted],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "",
        note: "",
    });
    cases.push(Case {
        name: "ltv-dss-plus-form-fill-at-p1",
        family: "ltvPlusChange",
        paper: "ISO 32000-2 §12.8.2.2.1",
        bytes: {
            let mut changes = ltv_changes(&p1, 101);
            changes.push((21, with(dict_of(&p1, 21), "V", text("2026-12-31"))));
            bind(append(&p1, &changes))
        },
        level: "other",
        reasons: &[ChangeReason::FormFillNotPermitted],
        pyhanko: "FORM_FILLING",
        patterns: &[],
        milder_because: "",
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
            bind(append(&p1, &changes))
        },
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
        note: "The signing revision's section is no longer in the file's chain, so the signature's end is no revision end: the validator reports it malformed, never valid, and reads no further.",
    });
    cases.push(Case {
        name: "xref-unlisted-object-body",
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA, new xref)",
        bytes: with_unlisted_body(&approval, &[(100, Object::Integer(1))], &[(4, evil_content())], "{n} 0 obj"),
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "LTA_UPDATES",
        patterns: &[],
        milder_because: "",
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
        patterns: &[],
        milder_because: "",
        note: "The trailing body is no revision, because no section reaches it, but a scanning viewer shows it. pyHanko cannot find the file's `startxref` behind the extra bytes and refuses to read it; lamina reads the file and flags the body.",
    });
    cases
}

/// The verdict of each file is what this table says; it is also what `check_attacks.py` holds
/// pyHanko's against.
#[test]
fn every_attack_file_is_reported_modified_with_its_reasons() {
    let out = std::env::var_os("LAMINA_ATTACKS_OUT").map(std::path::PathBuf::from);
    let mut failures = Vec::new();
    for case in corpus() {
        let found = verdict(&case.bytes);
        if found.level != case.level {
            failures.push(format!(
                "{}: level {} not {}: {:?}",
                case.name, found.level, case.level, found.findings
            ));
        }
        for reason in case.reasons {
            if !found.reasons.contains(reason) {
                failures.push(format!("{}: {reason:?} missing from {:?}", case.name, found.reasons));
            }
        }
        // A reason that names an attack family names it among the changes.
        for reason in case.reasons {
            if let Some(pattern) = reason.pattern()
                && !found.patterns.contains(&pattern.name())
            {
                failures.push(format!(
                    "{}: {reason:?} names {} and the changes do not",
                    case.name,
                    pattern.name()
                ));
            }
        }
        for pattern in case.patterns {
            if !found.patterns.contains(pattern) {
                failures.push(format!(
                    "{}: pattern {pattern} missing from {:?}",
                    case.name, found.patterns
                ));
            }
        }
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{}.pdf", case.name)), &case.bytes).unwrap();
            let quoted = |names: Vec<&str>| names.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(",");
            let mut json = String::new();
            write!(
                json,
                "{{\"name\":{:?},\"family\":{:?},\"paper\":{:?},\"lamina\":{:?},\"reasons\":[{}],\"patterns\":[{}],\"pyhanko\":{:?},\"milder_because\":{:?},\"note\":{:?}}}",
                case.name,
                case.family,
                case.paper,
                case.level,
                quoted(found.reasons.iter().map(|r| r.name()).collect()),
                quoted(found.patterns.clone()),
                case.pyhanko,
                case.milder_because,
                case.note
            )
            .unwrap();
            std::fs::write(dir.join(format!("{}.expected.json", case.name)), json).unwrap();
        }
    }
    assert!(
        failures.is_empty(),
        "{} of the corpus differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Where the first signature dictionary's `/ByteRange` array and `/Contents` string sit.
struct Spans {
    range: std::ops::Range<usize>,
    key: usize,
    hex: std::ops::Range<usize>,
}

fn spans(file: &[u8]) -> Spans {
    let br = file.windows(10).position(|w| w == b"/ByteRange").unwrap();
    let open = br + file[br..].iter().position(|b| *b == b'[').unwrap();
    let close = open + file[open..].iter().position(|b| *b == b']').unwrap() + 1;
    let key = br + file[br..].windows(11).position(|w| w == b"/Contents <").unwrap();
    let start = key + 11;
    let end = start + file[start..].iter().position(|b| *b == b'>').unwrap();
    Spans {
        range: open..close,
        key,
        hex: start..end,
    }
}

/// `file` with `replacement` over `at`, padded with spaces to the same length.
fn overwrite(file: &[u8], at: std::ops::Range<usize>, replacement: &[u8]) -> Vec<u8> {
    let mut out = file.to_vec();
    assert!(replacement.len() <= at.len());
    out[at.start..at.start + replacement.len()].copy_from_slice(replacement);
    out[at.start + replacement.len()..at.end].fill(b' ');
    out
}

/// The first signature's byte range as numbers.
fn byte_range(file: &[u8]) -> [u64; 4] {
    let range = spans(file).range;
    let text = String::from_utf8_lossy(&file[range.start + 1..range.end - 1]).to_string();
    let numbers: Vec<u64> = text.split_whitespace().map(|n| n.parse().unwrap()).collect();
    numbers.try_into().unwrap()
}

/// The structural attacks on the signature dictionary of a signed file: whatever the
/// validator is shown, the signature is never valid.
fn structure_attacks(signed: &[u8]) -> Vec<(&'static str, &'static str, Vec<u8>)> {
    let s = spans(signed);
    let [zero, b, c, d] = byte_range(signed);
    let with_range = |numbers: [u64; 4]| {
        let text = format!("[{} {} {} {}]", numbers[0], numbers[1], numbers[2], numbers[3]);
        overwrite(signed, s.range.clone(), text.as_bytes())
    };
    let mut moved = signed.to_vec();
    // The two blocks swap places: `/Contents <…>` goes before `/ByteRange […]`.
    let (range_block, contents_block) = (
        signed[s.range.start - 11..s.range.end].to_vec(),
        signed[s.key..=s.hex.end].to_vec(),
    );
    let between = signed[s.range.end..s.key].to_vec();
    let mut layout = contents_block;
    layout.extend_from_slice(&between);
    layout.extend_from_slice(&range_block);
    moved.splice((s.range.start - 11)..=s.hex.end, layout);
    vec![
        ("usf-contents-missing", "universalSignatureForgery", {
            let mut out = signed.to_vec();
            out[s.key + 7] = b'z';
            out
        }),
        (
            "usf-contents-null",
            "universalSignatureForgery",
            overwrite(signed, s.hex.start - 1..s.hex.end + 1, b"null"),
        ),
        (
            "usf-contents-empty",
            "universalSignatureForgery",
            overwrite(signed, s.hex.start - 1..s.hex.end + 1, b"<>"),
        ),
        ("usf-contents-not-hex", "universalSignatureForgery", {
            let mut out = signed.to_vec();
            out[s.hex.start..s.hex.start + 2].copy_from_slice(b"zz");
            out
        }),
        ("usf-byterange-missing", "universalSignatureForgery", {
            let mut out = signed.to_vec();
            out[s.range.start - 1] = b'z';
            out
        }),
        (
            "usf-byterange-empty",
            "universalSignatureForgery",
            overwrite(signed, s.range.clone(), b"[]"),
        ),
        (
            "usf-byterange-shifted",
            "universalSignatureForgery",
            with_range([zero, b + 1, c + 1, d]),
        ),
        (
            "swa-gap-widened",
            "signatureWrapping",
            with_range([zero, b, c + 8, d - 8]),
        ),
        ("swa-contents-moved", "signatureWrapping", moved),
    ]
}

#[test]
fn a_signature_dictionary_that_breaks_a_structural_rule_is_never_valid() {
    let id = p256_identity();
    let signed = signed(&id, None, None);
    let out = std::env::var_os("LAMINA_ATTACKS_OUT").map(std::path::PathBuf::from);
    let mut failures = Vec::new();
    for (name, family, bytes) in structure_attacks(&signed) {
        // A file that cannot be read has no valid signature; one that can is told by its reports.
        let reports = Document::open(bytes.clone(), Default::default())
            .ok()
            .and_then(|doc| validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).ok())
            .unwrap_or_default();
        if reports.iter().any(laminapdf_sign::SignatureReport::is_valid) {
            failures.push(format!("{name}: a signature is reported valid"));
        }
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.pdf")), &bytes).unwrap();
            let json = format!(
                "{{\"name\":{name:?},\"kind\":\"structure\",\"family\":{family:?},\"paper\":\"Mladenov et al., 2019 (USF, SWA)\",\"lamina\":\"invalid\",\"reasons\":[],\"patterns\":[],\"pyhanko\":\"INVALID\",\"milder_because\":\"\",\"note\":\"\"}}"
            );
            std::fs::write(dir.join(format!("{name}.expected.json")), json).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A real pyHanko update (`check_attacks.py` makes it when `LAMINA_ATTACKS_OUT` holds the corpus,
/// with a throwaway authority) on the file certified at level 1: the timestamp and validation
/// data it writes, and what else it writes with them. Lamina's verdict is written beside it for
/// the script. Skipped when the folder holds no such file.
#[test]
fn a_real_pyhanko_archival_update_is_classified() {
    // Without the corpus folder there is nothing to read: say so, and fail where the lane that
    // makes the files asks for them (`LAMINA_REQUIRE_PYHANKO`).
    let required = std::env::var_os("LAMINA_REQUIRE_PYHANKO").is_some();
    let Some(dir) = std::env::var_os("LAMINA_ATTACKS_OUT").map(std::path::PathBuf::from) else {
        assert!(!required, "LAMINA_ATTACKS_OUT is not set");
        eprintln!("skipped: LAMINA_ATTACKS_OUT is not set (no pyHanko update to classify)");
        return;
    };
    for name in [
        "pyhanko-lta-at-p1",
        "pyhanko-lta2-at-p1",
        "pyhanko-lta-with-metadata-at-p1",
    ] {
        let Ok(bytes) = std::fs::read(dir.join(format!("{name}.pdf"))) else {
            assert!(
                !required,
                "{name}.pdf is missing: run check_attacks.py --make-lta first"
            );
            eprintln!("skipped: {name}.pdf is not there");
            continue;
        };
        let found = verdict(&bytes);
        let quoted = |names: Vec<&str>| names.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(",");
        let json = format!(
            "{{\"lamina\":{:?},\"findings\":[{}],\"reasons\":[{}],\"patterns\":[{}]}}",
            found.level,
            quoted(found.findings.iter().map(|r| r.name()).collect()),
            quoted(found.reasons.iter().map(|r| r.name()).collect()),
            quoted(found.patterns.clone())
        );
        std::fs::write(dir.join(format!("{name}.lamina.json")), json).unwrap();
        // pyHanko writes the validation data, a document timestamp and the document information:
        // permitted at level 1, the metadata too (#894).
        assert_eq!(
            (found.level.as_str(), found.findings.len()),
            ("permittedLtv", 0),
            "{name}: {:?}",
            found.reasons
        );
    }
}
