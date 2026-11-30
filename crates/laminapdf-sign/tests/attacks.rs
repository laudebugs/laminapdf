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
    clippy::too_many_lines,
    reason = "tests: a panic is a test failure"
)]

use std::fmt::Write as _;

use laminapdf_cos::{Dict, ObjRef, Object, Stream};
use laminapdf_model::{PdfDate, UserSpaceRect};
use laminapdf_ops::{DocMdpLevel, Document, LockSpec, Origin, Sign, SignParams};
use laminapdf_save::XrefEol;
use laminapdf_save::test_support::incremental_update;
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

/// The verdict and reasons of the first signature of `file`.
fn verdict(file: &[u8]) -> (String, Vec<ChangeReason>) {
    let doc = Document::open(file.to_vec(), Default::default()).unwrap();
    let reports = validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).unwrap();
    let first = reports.into_iter().next().unwrap();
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

fn corpus() -> Vec<Case> {
    let id = p256_identity();
    let p1 = signed(&id, Some(DocMdpLevel::NoChanges), None);
    let p2 = signed(&id, Some(DocMdpLevel::FormFill), None);
    let p3 = signed(&id, Some(DocMdpLevel::Annotate), None);
    let approval = signed(&id, None, None);
    let locked = signed(&id, None, Some(LockSpec::include(["number"])));
    let mut cases = Vec::new();
    let mut add = |c: Case| cases.push(c);

    // The files as signed, and the updates that are fine.
    add(Case {
        name: "unmodified-p1",
        family: "baseline",
        paper: "",
        bytes: p1.clone(),
        level: "none",
        reasons: &[],
        pyhanko: "NONE",
        note: "",
    });

    // Incremental saving (ISA): what the page shows is redefined after the signed range.
    add(Case {
        name: "isa-content-redefined",
        family: "incrementalSaving",
        paper: "Mladenov et al., 2019 (ISA)",
        bytes: append(&approval, &[(4, evil_content())]),
        level: "other",
        reasons: &[ChangeReason::ContentChanged],
        pyhanko: "OTHER",
        note: "",
    });
    add(Case {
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
    add(Case {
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

    // Shadow attacks: hide, replace, hide-and-replace.
    add(Case {
        name: "shadow-hide",
        family: "shadow",
        paper: "Mainka et al., 2020 (shadow attacks: hide)",
        bytes: append(&approval, &[(4, Object::Null)]),
        level: "other",
        reasons: &[ChangeReason::ObjectFreed],
        pyhanko: "OTHER",
        note: "",
    });
    add(Case {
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
    add(Case {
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
    add(Case {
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
    add(Case {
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

    // The evil annotation attack (EAA) and the sneaky signature attack (SSA).
    let overlay = |file: &[u8]| {
        let mut changes = covering_annotation();
        changes.push(page_with_annots(file, &[101]));
        append(file, &changes)
    };
    add(Case {
        name: "eaa-overlay-at-p2",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p2),
        level: "other",
        reasons: &[ChangeReason::AnnotationNotPermitted],
        pyhanko: "OTHER",
        note: "",
    });
    add(Case {
        name: "eaa-overlay-at-p1",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p1),
        level: "other",
        reasons: &[ChangeReason::AnnotationNotPermitted],
        pyhanko: "OTHER",
        note: "",
    });
    add(Case {
        name: "eaa-overlay-at-p3",
        family: "evilAnnotation",
        paper: "Hindawi et al., 2019 (certification attacks)",
        bytes: overlay(&p3),
        level: "annotations",
        reasons: &[],
        pyhanko: "OTHER",
        note: "Level 3 allows annotations (ISO 32000-2 Table 257), so lamina reports the change as annotations, not as suspicious: it is modified, and the verdict says what. pyHanko's default policy does not support level 3 and flags every annotation change.",
    });
    add(Case {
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
    add(Case {
        name: "ssa-unsigned-field-with-appearance-at-p2",
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes: sneaky(&p2),
        level: "other",
        reasons: &[ChangeReason::UnsignedFieldAppearance],
        pyhanko: "FORM_FILLING",
        note: "Level 2 allows a signature field; lamina is stricter and flags one that holds no signature but draws over the page. pyHanko allows it as a signature field.",
    });
    add(Case {
        name: "ssa-signature-field-at-p1",
        family: "sneakySignature",
        paper: "Hindawi et al., 2019 (sneaky signature attack)",
        bytes: sneaky(&p1),
        level: "other",
        reasons: &[ChangeReason::UnsignedFieldAppearance],
        pyhanko: "FORM_FILLING",
        note: "Level 1 forbids it; pyHanko's analysis calls an added signature field harmless and leaves the level to the caller.",
    });

    // Form fields: filled past what the level allows, or locked.
    let fill = |file: &[u8], num: u32, value: &str| {
        let widget = with(dict_of(file, num), "V", text(value));
        append(file, &[(num, widget)])
    };
    add(Case {
        name: "form-fill-at-p1",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.2",
        bytes: fill(&p1, 21, "2026-12-31"),
        level: "other",
        reasons: &[ChangeReason::FormFillNotPermitted],
        pyhanko: "FORM_FILLING",
        note: "pyHanko reports the level of the change (form filling); whether the certification allows it is a separate answer (`docmdp_ok`).",
    });
    add(Case {
        name: "form-fill-at-p2",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.2",
        bytes: fill(&p2, 21, "2026-12-31"),
        level: "formFill",
        reasons: &[],
        pyhanko: "FORM_FILLING",
        note: "",
    });
    add(Case {
        name: "form-fill-of-a-locked-field",
        family: "formFieldSwap",
        paper: "ISO 32000-2 §12.8.2.4",
        bytes: fill(&locked, 20, "9999"),
        level: "other",
        reasons: &[ChangeReason::FieldLocked],
        pyhanko: "FORM_FILLING",
        note: "pyHanko applies a lock only when told which fields it covers (`field_mdp_spec`), as its validator does for each signature.",
    });
    add(Case {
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
    add(Case {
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

    // Cross-reference and trailer tricks.
    add(Case {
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
    add(Case {
        name: "xref-unlisted-object-body",
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA, new xref)",
        bytes: with_unlisted_body(&approval, &[(100, Object::Integer(1))], &[(4, evil_content())]),
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "NONE",
        note: "The objects the update lists change nothing, but its body holds another definition of the page's content that a viewer which rebuilds the index by scanning takes as the last. pyHanko reads only what the section lists and sees no change; lamina flags the unlisted body.",
    });
    add(Case {
        name: "eof-game-trailing-update",
        family: "xrefTrick",
        paper: "Mladenov et al., 2019 (ISA)",
        bytes: {
            // Bytes after the update's last `%%EOF`, with a second `%%EOF`-terminated update
            // that no cross-reference section reaches.
            let mut file = append(&approval, &[(100, Object::Integer(1))]);
            file.extend_from_slice(b"\n4 0 obj\n<< /Length 44 >>\nstream\nBT /F1 18 Tf 72 700 Td (PAY 9999 EUR) Tj ET\nendstream\nendobj\n%%EOF\n");
            file
        },
        level: "other",
        reasons: &[ChangeReason::UnlistedObject],
        pyhanko: "NONE",
        note: "As above: the trailing body is no revision, because no section reaches it, but a scanning viewer shows it.",
    });
    cases
}

/// The verdict of each file is what this table says; it is also what `check_attacks.py` holds
/// pyHanko's against.
#[test]
fn every_attack_file_is_reported_modified_with_its_reasons() {
    let out = std::env::var_os("LAMINA_ATTACKS_OUT").map(std::path::PathBuf::from);
    for case in corpus() {
        eprintln!("case {}", case.name);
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

#[test]
fn debug_one() {
    let name = std::env::var("CASE").unwrap_or_default();
    for case in corpus().into_iter().filter(|c| c.name == name) {
        let doc = Document::open(case.bytes.clone(), Default::default()).unwrap();
        let field = doc
            .form()
            .unwrap()
            .fields
            .into_iter()
            .find(|f| f.name == "Sig1")
            .unwrap()
            .id;
        for change in laminapdf_sign::diff_revisions(&doc, &field).unwrap() {
            println!("{change:?}");
        }
    }
}

#[test]
fn debug_refs() {
    let name = std::env::var("CASE").unwrap_or_default();
    let want = std::env::var("NUM").unwrap_or_default();
    for case in corpus().into_iter().filter(|c| c.name == name) {
        let c = cos(&case.bytes);
        for n in c.object_numbers().collect::<Vec<_>>() {
            let o = c.object(n).unwrap();
            let t = String::from_utf8_lossy(&o.to_bytes()).to_string();
            if t.contains(&format!("{want} 0 R")) {
                println!("{n}: {}", &t[..t.len().min(250)]);
            }
        }
        println!("trailer {:?}", c.trailer());
    }
}

#[test]
fn debug_sections() {
    let name = std::env::var("CASE").unwrap_or_default();
    for case in corpus().into_iter().filter(|c| c.name == name) {
        let c = cos(&case.bytes);
        println!("sections {:?} repaired {}", c.xref_section_offsets(), c.was_repaired());
        let doc = Document::open(case.bytes.clone(), Default::default()).unwrap();
        let reports = validate_signatures(&doc, &ValidateOptions::new(NOW), &SoftwareVerifier).unwrap();
        println!("covers {:?}", reports.iter().map(|r| r.coverage).collect::<Vec<_>>());
        let ap = cos(&signed(&p256_identity(), None, None));
        println!("approval sections {:?}", ap.xref_section_offsets());
    }
}

#[test]
fn debug_tail() {
    let id = p256_identity();
    let approval = signed(&id, None, None);
    let honest = append(&approval, &[(100, Object::Integer(1))]);
    let n = honest.len();
    println!("{:?}", String::from_utf8_lossy(&honest[n - 330..]));
}

#[test]
fn debug_unlisted() {
    let id = p256_identity();
    let approval = signed(&id, None, None);
    let bytes = with_unlisted_body(&approval, &[(100, Object::Integer(1))], &[(4, evil_content())]);
    let n = bytes.len();
    println!("{:?}", String::from_utf8_lossy(&bytes[n - 520..]));
    let c = cos(&bytes);
    println!("repaired {} sections {:?}", c.was_repaired(), c.xref_section_offsets());
}
