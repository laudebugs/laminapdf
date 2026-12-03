//! The classifier on files built by hand: loops, floods and limits. What each rule decides is
//! `tests/revisions.rs`' and `tests/attacks.rs`'; here it is that nothing runs away.

use laminapdf_cos::{Dict, ObjRef, Object, OpenOptions, Stream};
use laminapdf_save::test_support::{Writer, incremental_update};
use laminapdf_save::{SignatureInfo, SignatureKind, XrefEol};

use super::ChangeReason;
use super::analyse::analyse_with;
use super::walk::Limits;
use crate::report::ModificationLevel;

fn d(entries: Vec<(&str, Object)>) -> Dict {
    entries.into_iter().collect()
}

fn r(num: u32) -> Object {
    Object::Ref(ObjRef::new(num, 0))
}

/// A one-page file: the catalog is object 1, the page tree 2, the page 3 and its content 4.
fn base() -> Vec<u8> {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let page = w.reserve();
    let content = w.add(Object::Stream(Stream::new(d(vec![]), b"BT ET".to_vec())));
    w.set(
        root,
        d(vec![("Type", Object::name("Catalog")), ("Pages", pages.into())]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![page.into()])),
            ("Count", Object::Integer(1)),
        ]),
    );
    w.set(
        page,
        d(vec![
            ("Type", Object::name("Page")),
            ("Parent", pages.into()),
            ("Contents", content.into()),
        ]),
    );
    w.finish(&[("Root", root)].into_iter().collect()).unwrap()
}

fn update(file: &[u8], changes: &[(u32, Object)]) -> Vec<u8> {
    let doc = laminapdf_cos::Document::open(file.to_vec(), OpenOptions::default()).unwrap();
    let changes: Vec<(ObjRef, Object)> = changes.iter().map(|(n, o)| (ObjRef::new(*n, 0), o.clone())).collect();
    incremental_update(&doc, &changes, XrefEol::CrLf).unwrap()
}

fn signed_at(len: usize) -> SignatureInfo {
    let mut info = SignatureInfo::new(SignatureKind::Approval);
    info.covers = Some(len as u64);
    info
}

fn level(file: &[u8], signed_len: usize, limits: Limits) -> ModificationLevel {
    let info = signed_at(signed_len);
    analyse_with(file, &OpenOptions::default, &[&info], None, limits)
        .pop()
        .unwrap()
        .level
}

fn reasons(level: &ModificationLevel) -> Vec<ChangeReason> {
    match level {
        ModificationLevel::Other(findings) => findings.iter().map(|f| f.reason).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn an_update_that_changes_nothing_a_viewer_follows_changes_nothing() {
    let signed = base();
    let file = update(&signed, &[(50, Object::Integer(7))]);
    assert_eq!(level(&file, signed.len(), Limits::STANDARD), ModificationLevel::None);
}

#[test]
fn no_bytes_after_the_signed_ones_is_none() {
    let signed = base();
    assert_eq!(level(&signed, signed.len(), Limits::STANDARD), ModificationLevel::None);
}

#[test]
fn a_page_tree_that_loops_ends_and_is_flagged() {
    let signed = base();
    let looping = d(vec![
        ("Type", Object::name("Pages")),
        ("Kids", Object::Array(vec![r(2), r(3)])),
        ("Count", Object::Integer(1)),
    ]);
    let file = update(&signed, &[(2, Object::Dict(looping))]);
    let level = level(&file, signed.len(), Limits::STANDARD);
    assert!(reasons(&level).contains(&ChangeReason::PageTreeChanged), "{level:?}");
}

#[test]
fn a_parent_chain_that_loops_ends() {
    let signed = base();
    // A field that is its own parent, named and valued: reading its name must stop.
    let field = d(vec![
        ("FT", Object::name("Tx")),
        ("T", Object::String(laminapdf_cos::PdfString::literal(b"loop".to_vec()))),
        ("Parent", r(60)),
        ("V", Object::Integer(1)),
    ]);
    let root = d(vec![
        ("Type", Object::name("Catalog")),
        ("Pages", r(2)),
        (
            "AcroForm",
            Object::Dict(d(vec![("Fields", Object::Array(vec![r(60)]))])),
        ),
    ]);
    let file = update(&signed, &[(60, Object::Dict(field)), (1, Object::Dict(root))]);
    // It finishes, and a new field of another kind is not allowed.
    let level = level(&file, signed.len(), Limits::STANDARD);
    assert!(reasons(&level).contains(&ChangeReason::FieldCreated), "{level:?}");
}

#[test]
fn a_file_past_the_item_limit_is_never_none() {
    let signed = base();
    let many: Vec<Object> = (100..400).map(r).collect();
    let mut changes: Vec<(u32, Object)> = (100..400).map(|n| (n, Object::Integer(1))).collect();
    changes.push((
        3,
        Object::Dict(d(vec![
            ("Type", Object::name("Page")),
            ("Parent", r(2)),
            ("Contents", r(4)),
            ("Resources", Object::Array(many)),
        ])),
    ));
    let file = update(&signed, &changes);
    let limits = Limits {
        items: 50,
        work: u64::MAX,
        per_signature: u64::MAX,
    };
    let verdict = level(&file, signed.len(), limits);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}

#[test]
fn work_past_the_limit_is_never_none() {
    let signed = base();
    let file = update(
        &signed,
        &[(4, Object::Stream(Stream::new(d(vec![]), b"BT 1 0 0 RG ET".to_vec())))],
    );
    let limits = Limits {
        items: 1000,
        work: 3,
        per_signature: 3,
    };
    let verdict = level(&file, signed.len(), limits);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}

#[test]
fn dozens_of_revisions_cost_one_pass_and_hundreds_are_reported_not_read() {
    let signed = base();
    let mut file = signed.clone();
    for n in 0..40u32 {
        file = update(&file, &[(100 + n, Object::Integer(i64::from(n)))]);
    }
    // Orphans change nothing a viewer reaches; the appended bytes are scanned once and each
    // earlier revision is read once, so a small limit is enough.
    let limits = Limits {
        items: 1000,
        work: 20_000,
        per_signature: 20_000,
    };
    assert_eq!(level(&file, signed.len(), limits), ModificationLevel::None);
    // Past the number of revisions read as files of their own, the answer says so and is never
    // `None`.
    for n in 40..300u32 {
        file = update(&file, &[(100 + n, Object::Integer(i64::from(n)))]);
    }
    let verdict = level(&file, signed.len(), Limits::STANDARD);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}

#[test]
fn a_signature_without_a_byte_range_is_unbounded_not_unchanged() {
    let signed = base();
    let file = update(&signed, &[(4, Object::Integer(1))]);
    let info = SignatureInfo::new(SignatureKind::Approval);
    let analyses = analyse_with(&file, &OpenOptions::default, &[&info], None, Limits::STANDARD);
    assert_eq!(reasons(&analyses[0].level), [ChangeReason::Unreadable]);
}

#[test]
fn bytes_that_are_no_pdf_are_unreadable_not_unchanged() {
    let info = signed_at(4);
    let analyses = analyse_with(
        b"junk, not a PDF at all",
        &OpenOptions::default,
        &[&info],
        None,
        Limits::STANDARD,
    );
    assert_eq!(reasons(&analyses[0].level), [ChangeReason::Unreadable]);
}

#[test]
fn a_chain_that_skips_the_signed_revision_is_flagged() {
    let first = base();
    let signed = update(&first, &[(50, Object::Integer(1))]);
    let mut file = update(&signed, &[(51, Object::Integer(2))]);
    // The last section's `/Prev` names the first revision's section, past the signed one.
    let first_section = laminapdf_cos::Document::open(first, OpenOptions::default())
        .unwrap()
        .xref_section_offsets()
        .first()
        .copied()
        .unwrap();
    let at = file.windows(6).rposition(|w| w == b"/Prev ").unwrap() + 6;
    let end = at + file[at..].iter().position(|b| !b.is_ascii_digit()).unwrap();
    file.splice(at..end, format!("{first_section:<width$}", width = end - at).bytes());
    let verdict = level(&file, signed.len(), Limits::STANDARD);
    assert!(
        reasons(&verdict).contains(&ChangeReason::PrevSkipsSignedRevision),
        "{verdict:?}"
    );
}

/// Two pages that share one `/Annots` array (object 10), and a text annotation in it (object 11).
fn shared_annots() -> Vec<u8> {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let page_one = w.reserve();
    let page_two = w.reserve();
    let list = w.reserve();
    let note = w.add(d(vec![
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Text")),
        ("Rect", Object::Array(vec![0.into(), 0.into(), 9.into(), 9.into()])),
    ]));
    w.set(list, Object::Array(vec![note.into()]));
    w.set(
        root,
        d(vec![("Type", Object::name("Catalog")), ("Pages", pages.into())]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![page_one.into(), page_two.into()])),
            ("Count", Object::Integer(2)),
        ]),
    );
    for page in [page_one, page_two] {
        w.set(
            page,
            d(vec![
                ("Type", Object::name("Page")),
                ("Parent", pages.into()),
                ("Annots", list.into()),
            ]),
        );
    }
    w.finish(&[("Root", root)].into_iter().collect()).unwrap()
}

#[test]
fn an_array_a_parent_stopped_naming_is_still_judged_where_another_parent_does() {
    let signed = shared_annots();
    let doc = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    let nums: Vec<u32> = doc.object_numbers().collect();
    // Page two now names a copy of the list; the list itself, which page one still names, loses
    // its annotation.
    let page_one = doc.object(4).unwrap().as_dict().unwrap().clone();
    let mut page = page_one;
    page.insert("Annots", Object::Ref(ObjRef::new(50, 0)));
    let file = update(
        &signed,
        &[
            (50, Object::Array(vec![Object::Ref(ObjRef::new(6, 0))])),
            (4, Object::Dict(page)),
            (5, Object::Array(Vec::new())),
        ],
    );
    assert!(nums.contains(&5) && nums.contains(&6));
    let verdict = level(&file, signed.len(), Limits::STANDARD);
    assert_eq!(verdict, ModificationLevel::Annotations, "{verdict:?}");
}

#[test]
fn one_signature_cannot_spend_the_whole_budget() {
    let signed = base();
    let file = update(
        &signed,
        &[(4, Object::Stream(Stream::new(d(vec![]), b"BT 1 0 0 RG ET".to_vec())))],
    );
    let limits = Limits {
        items: 1000,
        work: u64::MAX,
        per_signature: 5,
    };
    let verdict = level(&file, signed.len(), limits);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}

#[test]
fn no_prefix_is_opened_once_the_budget_is_spent() {
    // Two signatures over one file: the first spends all of it, the second is not read at all.
    let signed = base();
    let file = update(&signed, &[(4, Object::Integer(1))]);
    let (first, second) = (signed_at(signed.len()), signed_at(signed.len() - 1));
    let limits = Limits {
        items: 1000,
        work: 2,
        per_signature: 2,
    };
    let analyses = analyse_with(&file, &OpenOptions::default, &[&first, &second], None, limits);
    assert!(
        analyses
            .iter()
            .all(|a| reasons(&a.level).contains(&ChangeReason::LimitReached))
    );
}

#[test]
fn an_object_written_in_two_updates_is_listed_in_place_in_each() {
    let signed = base();
    let once = update(&signed, &[(50, Object::Integer(1))]);
    let twice = update(&once, &[(50, Object::Integer(2))]);
    let verdict = level(&twice, signed.len(), Limits::STANDARD);
    assert_eq!(verdict, ModificationLevel::None, "{verdict:?}");
}

fn with_annots(file: &[u8], annots: &[u32]) -> Object {
    let doc = laminapdf_cos::Document::open(file.to_vec(), OpenOptions::default()).unwrap();
    let mut page = doc.object(3).unwrap().as_dict().unwrap().clone();
    let mut list = page
        .get("Annots")
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
        .unwrap_or_default();
    list.extend(annots.iter().map(|n| r(*n)));
    page.insert("Annots", Object::Array(list));
    Object::Dict(page)
}

fn note(contents: &str) -> Object {
    Object::Dict(d(vec![
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Text")),
        (
            "Rect",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(20),
                Object::Integer(20),
            ]),
        ),
        ("P", r(3)),
        (
            "Contents",
            Object::String(laminapdf_cos::PdfString::literal(contents.as_bytes().to_vec())),
        ),
        ("Popup", r(81)),
    ]))
}

fn popup() -> Object {
    Object::Dict(d(vec![
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Popup")),
        (
            "Rect",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(200),
                Object::Integer(100),
            ]),
        ),
        ("P", r(3)),
        ("Parent", r(80)),
    ]))
}

#[test]
fn a_new_note_with_its_popup_is_an_annotation() {
    let signed = base();
    let page = with_annots(&signed, &[80, 81]);
    let file = update(&signed, &[(80, note("hi")), (81, popup()), (3, page)]);
    let level = level(&file, signed.len(), Limits::STANDARD);
    assert_eq!(level, ModificationLevel::Annotations, "{level:?}");
}

#[test]
fn an_edited_note_with_a_popup_is_an_annotation_change() {
    let unsigned = base();
    let page = with_annots(&unsigned, &[80, 81]);
    let signed = update(&unsigned, &[(80, note("hi")), (81, popup()), (3, page)]);
    let file = update(&signed, &[(80, note("edited"))]);
    let level = level(&file, signed.len(), Limits::STANDARD);
    assert_eq!(level, ModificationLevel::Annotations, "{level:?}");
}

#[test]
fn a_new_note_is_an_annotation() {
    let signed = base();
    let page = with_annots(&signed, &[80]);
    let mut n = note("hi").as_dict().unwrap().clone();
    n.remove("Popup");
    let file = update(&signed, &[(80, Object::Dict(n)), (3, page)]);
    let level = level(&file, signed.len(), Limits::STANDARD);
    assert_eq!(level, ModificationLevel::Annotations, "{level:?}");
}

#[test]
fn a_new_signature_field_with_a_kid_widget_is_a_signature() {
    let unsigned = base();
    // A form with no fields in the signed revision.
    let root = d(vec![
        ("Type", Object::name("Catalog")),
        ("Pages", r(2)),
        ("AcroForm", r(70)),
    ]);
    let signed = update(
        &unsigned,
        &[
            (1, Object::Dict(root)),
            (70, Object::Dict(d(vec![("Fields", Object::Array(vec![]))]))),
        ],
    );
    let sig = d(vec![
        ("Type", Object::name("Sig")),
        (
            "ByteRange",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(9_999_999_999),
                Object::Integer(9_999_999_999),
                Object::Integer(8),
            ]),
        ),
        ("Contents", Object::String(laminapdf_cos::PdfString::hex(vec![0; 8]))),
    ]);
    let field = d(vec![
        ("FT", Object::name("Sig")),
        ("T", Object::String(laminapdf_cos::PdfString::literal(b"S2".to_vec()))),
        ("Kids", Object::Array(vec![r(91)])),
        ("V", r(92)),
    ]);
    let widget = d(vec![
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Widget")),
        ("Rect", Object::Array(vec![Object::Integer(0); 4])),
        ("P", r(3)),
        ("Parent", r(90)),
    ]);
    let page = with_annots(&signed, &[91]);
    let file = update(
        &signed,
        &[
            (90, Object::Dict(field)),
            (91, Object::Dict(widget)),
            (92, Object::Dict(sig)),
            (3, page),
            (70, Object::Dict(d(vec![("Fields", Object::Array(vec![r(90)]))]))),
        ],
    );
    // The range ends where the file does: `[0 b b 8]` with `b` eight bytes before it.
    let file = {
        let mut file = file;
        let before = format!("{:010}", file.len() - 8);
        while let Some(at) = file.windows(10).position(|w| w == b"9999999999") {
            file.splice(at..at + 10, before.bytes());
        }
        file
    };
    let level = level(&file, signed.len(), Limits::STANDARD);
    assert_eq!(level, ModificationLevel::FormFill, "{level:?}");
}

#[test]
fn an_existing_empty_field_given_a_value_that_does_not_cover_its_update_is_not_signed() {
    let unsigned = base();
    let root = d(vec![
        ("Type", Object::name("Catalog")),
        ("Pages", r(2)),
        ("AcroForm", r(70)),
    ]);
    let empty = d(vec![
        ("FT", Object::name("Sig")),
        ("T", Object::String(laminapdf_cos::PdfString::literal(b"Sig2".to_vec()))),
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Widget")),
        (
            "Rect",
            Object::Array(vec![
                Object::Integer(72),
                Object::Integer(600),
                Object::Integer(472),
                Object::Integer(700),
            ]),
        ),
        ("P", r(3)),
    ]);
    let page0 = with_annots(&unsigned, &[90]);
    let signed = update(
        &unsigned,
        &[
            (1, Object::Dict(root)),
            (70, Object::Dict(d(vec![("Fields", Object::Array(vec![r(90)]))]))),
            (90, Object::Dict(empty.clone())),
            (3, page0),
        ],
    );
    let junk = d(vec![
        ("Type", Object::name("Sig")),
        ("ByteRange", Object::Array(vec![Object::Integer(0); 4])),
    ]);
    let mut filled = empty;
    filled.insert("V", r(92));
    filled.insert("AP", Object::Dict(d(vec![("N", r(93))])));
    let ap = Object::Stream(Stream::new(
        d(vec![
            ("Subtype", Object::name("Form")),
            (
                "BBox",
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Integer(400),
                    Object::Integer(100),
                ]),
            ),
        ]),
        b"1 g 0 0 400 100 re f".to_vec(),
    ));
    let file = update(
        &signed,
        &[(90, Object::Dict(filled)), (92, Object::Dict(junk)), (93, ap)],
    );
    let info = signed_at(signed.len());
    let a = analyse_with(&file, &OpenOptions::default, &[&info], None, Limits::STANDARD)
        .pop()
        .unwrap();
    assert!(
        reasons(&a.level).contains(&ChangeReason::SignatureNotBound),
        "{:?}",
        a.level
    );
}

/// A file whose catalog holds a `/DSS`: `entries` validation-related-information entries, each a
/// dictionary whose `/Cert` array names the one big stream, object `big`.
fn with_dss(entries: usize, size: usize) -> (Vec<u8>, u32) {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let page = w.reserve();
    let big = w.add(Object::Stream(Stream::new(d(vec![]), vec![7u8; size])));
    let vri: Vec<(String, Object)> = (0..entries)
        .map(|n| {
            (
                format!("K{n}"),
                Object::Dict(d(vec![("Cert", Object::Array(vec![Object::Ref(big)]))])),
            )
        })
        .collect();
    let vri: Dict = vri.into_iter().map(|(k, v)| (k.leak() as &str, v)).collect();
    let dss = w.add(d(vec![
        ("Certs", Object::Array(vec![Object::Ref(big)])),
        ("VRI", Object::Dict(vri)),
    ]));
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Pages", pages.into()),
            ("DSS", dss.into()),
        ]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![page.into()])),
            ("Count", Object::Integer(1)),
        ]),
    );
    w.set(page, d(vec![("Type", Object::name("Page")), ("Parent", pages.into())]));
    (w.finish(&[("Root", root)].into_iter().collect()).unwrap(), dss.num)
}

#[test]
fn a_dss_of_thousands_of_entries_naming_one_big_stream_is_read_once() {
    let (signed, dss) = with_dss(3000, 1 << 20);
    let doc = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    let mut grown = doc.object(dss).unwrap().as_dict().unwrap().clone();
    grown.insert("OCSPs", Object::Array(vec![Object::Integer(1)]));
    let file = update(&signed, &[(dss, Object::Dict(grown))]);
    // A small work limit is enough: the stream is hashed once, however many entries name it.
    let limits = Limits {
        items: 100_000,
        work: 200_000,
        per_signature: 200_000,
    };
    let verdict = level(&file, signed.len(), limits);
    assert_eq!(verdict, ModificationLevel::PermittedLtv, "{verdict:?}");
}

#[test]
fn evidence_written_again_as_new_objects_is_kept_and_evidence_dropped_is_not() {
    let (signed, dss) = with_dss(3, 100);
    let doc = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    let old = doc.object(dss).unwrap().as_dict().unwrap().clone();
    let big = old
        .get("Certs")
        .and_then(Object::as_array)
        .and_then(|a| a.first())
        .unwrap()
        .clone();
    // The same entries and the same bytes, in new objects (a tool that writes the lists again).
    let copy = doc.object(big.as_ref().unwrap().num).unwrap().as_ref().clone();
    let mut again = old.clone();
    again.insert("Certs", Object::Array(vec![r(60)]));
    let kept = update(
        &signed,
        &[
            (60, copy),
            (61, Object::Dict(again)),
            (
                1,
                Object::Dict(d(vec![
                    ("Type", Object::name("Catalog")),
                    ("Pages", r(2)),
                    ("DSS", r(61)),
                ])),
            ),
        ],
    );
    assert_eq!(
        level(&kept, signed.len(), Limits::STANDARD),
        ModificationLevel::PermittedLtv
    );
    // Other bytes in their place: the old evidence is gone.
    let swapped = update(
        &signed,
        &[
            (60, Object::Stream(Stream::new(d(vec![]), b"other".to_vec()))),
            (61, Object::Dict(old.tap_certs(r(60)))),
            (
                1,
                Object::Dict(d(vec![
                    ("Type", Object::name("Catalog")),
                    ("Pages", r(2)),
                    ("DSS", r(61)),
                ])),
            ),
        ],
    );
    let verdict = level(&swapped, signed.len(), Limits::STANDARD);
    assert!(reasons(&verdict).contains(&ChangeReason::DssOverwritten), "{verdict:?}");
}

trait TapCerts {
    fn tap_certs(self, value: Object) -> Dict;
}

impl TapCerts for Dict {
    fn tap_certs(mut self, value: Object) -> Dict {
        self.insert("Certs", Object::Array(vec![value]));
        self
    }
}

#[test]
fn many_signatures_each_followed_by_dozens_of_updates_read_each_cached_prefix_once() {
    // A base whose cross-reference section lists thousands of objects, then 60 small updates.
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let page = w.reserve();
    for n in 0..8_000 {
        w.add(Object::Integer(n));
    }
    w.set(
        root,
        d(vec![("Type", Object::name("Catalog")), ("Pages", pages.into())]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![page.into()])),
            ("Count", Object::Integer(1)),
        ]),
    );
    w.set(page, d(vec![("Type", Object::name("Page")), ("Parent", pages.into())]));
    let mut file = w.finish(&[("Root", root)].into_iter().collect()).unwrap();
    let mut ends = Vec::new();
    for n in 0..60u32 {
        file = update(&file, &[(40_000 + n, Object::Integer(i64::from(n)))]);
        ends.push(file.len());
    }
    // Ten signatures, each over an earlier update: each is followed by 50 revisions or more.
    let infos: Vec<SignatureInfo> = ends.iter().take(10).map(|end| signed_at(*end)).collect();
    let refs: Vec<&SignatureInfo> = infos.iter().collect();
    let limits = Limits {
        items: 1000,
        work: 400_000,
        per_signature: 400_000,
    };
    let analyses = analyse_with(&file, &OpenOptions::default, &refs, None, limits);
    // Each prefix is opened once and paid for once, so none of the ten runs out of work.
    for analysis in &analyses {
        assert_eq!(analysis.level, ModificationLevel::None, "{:?}", analysis.level);
    }
}

#[test]
fn each_prefix_opened_to_find_where_a_section_puts_an_object_is_paid_for_by_its_size() {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    for n in 0..8_000 {
        w.add(Object::Integer(n));
    }
    w.add(Object::Stream(Stream::new(d(vec![]), vec![0u8; 8 << 20])));
    w.set(root, d(vec![("Type", Object::name("Catalog"))]));
    let signed = w.finish(&[("Root", root)].into_iter().collect()).unwrap();
    let mut file = signed.clone();
    for n in 0..20u32 {
        file = update(&file, &[(40_000 + n, Object::Integer(i64::from(n)))]);
    }
    let (found, used) = structure_work(&file, signed.len());
    assert!(found.is_empty(), "{found:?}");
    // Twenty prefixes of a file that lists eight thousand objects: each read costs what listing
    // them does (2,500 units: the highest number is 40,000) and what its size does (8 MiB: 2,000).
    assert!(used >= 20 * (500 + signed.len() as u64 / 4096), "{used}");
}

/// What `structure::findings` says of `file` for a signature over its first `signed` bytes, and
/// the work it charged, with every earlier revision opened afresh.
fn structure_work(file: &[u8], signed: usize) -> (Vec<super::RevisionChange>, u64) {
    let new = laminapdf_cos::Document::open(file.to_vec(), OpenOptions::default()).unwrap();
    let old = laminapdf_cos::Document::open(file[..signed].to_vec(), OpenOptions::default()).unwrap();
    let mut work = super::walk::Work::new(Limits::STANDARD);
    let bytes: std::sync::Arc<[u8]> = std::sync::Arc::from(file);
    let known = |_: usize| false;
    let open = |end: usize, start: usize| {
        laminapdf_cos::Document::open(bytes[..end].to_vec(), OpenOptions::default())
            .ok()
            .map(|prefix| std::rc::Rc::new(super::structure::Section::of(&prefix, &bytes, start, end)))
    };
    let found = super::structure::findings(
        &old,
        &new,
        file,
        signed,
        &mut work,
        &super::structure::Opener {
            known: &known,
            open: &open,
        },
    );
    (found, work.used())
}

#[test]
fn reading_each_prefix_is_paid_for_by_the_sections_it_chains_through() {
    // Two hundred revisions of one object each: prefix `i` is a chain of `i` sections, so reading
    // them all costs the sum, not a unit for each.
    let signed = base();
    let mut file = signed.clone();
    for n in 0..200u32 {
        file = update(&file, &[(100 + n, Object::Integer(i64::from(n)))]);
    }
    let (found, used) = structure_work(&file, signed.len());
    assert!(found.is_empty(), "{found:?}");
    assert!(used >= 15_000, "{used}");
}

#[test]
fn signatures_over_many_revisions_hold_a_few_documents_at_a_time() {
    // Thirty signatures, each over its own revision, and a big object stream in the file: reading
    // every prefix for each of them must not keep every prefix.
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let members: Vec<_> = (0..2_000).map(|n| w.add(Object::Integer(n))).collect();
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Members", Object::Array(members.into_iter().map(Into::into).collect())),
        ]),
    );
    let mut file = w.finish(&[("Root", root)].into_iter().collect()).unwrap();
    let mut ends = Vec::new();
    for n in 0..30u32 {
        file = update(&file, &[(40_000 + n, Object::Integer(i64::from(n)))]);
        ends.push(file.len());
    }
    let infos: Vec<SignatureInfo> = ends.iter().take(29).map(|end| signed_at(*end)).collect();
    let refs: Vec<&SignatureInfo> = infos.iter().collect();
    super::live::reset();
    let analyses = analyse_with(&file, &OpenOptions::default, &refs, None, Limits::STANDARD);
    assert_eq!(analyses.len(), 29);
    let peak = super::live::peak();
    assert!(peak <= 4, "{peak} documents held at once");
}

/// A form of `fields` text fields, each with one widget kid: the field is object `fields_at + i`,
/// its widget `widgets_at + i`; the page lists the widgets.
fn many_fields(count: u32) -> Vec<u8> {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let page = w.reserve();
    let mut fields = Vec::new();
    let mut widgets = Vec::new();
    for n in 0..count {
        let field = w.reserve();
        let widget = w.reserve();
        w.set(
            field,
            d(vec![
                ("FT", Object::name("Tx")),
                (
                    "T",
                    Object::String(laminapdf_cos::PdfString::literal(format!("f{n}").into_bytes())),
                ),
                ("Kids", Object::Array(vec![widget.into()])),
            ]),
        );
        w.set(
            widget,
            d(vec![
                ("Type", Object::name("Annot")),
                ("Subtype", Object::name("Widget")),
                ("Parent", field.into()),
                ("Rect", Object::Array(vec![0.into(), 0.into(), 9.into(), 9.into()])),
                ("P", page.into()),
            ]),
        );
        fields.push(Object::from(field));
        widgets.push(Object::from(widget));
    }
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Pages", pages.into()),
            ("AcroForm", Object::Dict(d(vec![("Fields", Object::Array(fields))]))),
        ]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![page.into()])),
            ("Count", Object::Integer(1)),
        ]),
    );
    w.set(
        page,
        d(vec![
            ("Type", Object::name("Page")),
            ("Parent", pages.into()),
            ("Annots", Object::Array(widgets)),
        ]),
    );
    w.finish(&[("Root", root)].into_iter().collect()).unwrap()
}

/// `many_fields(count)` after an update that points every field's `/Kids` at one new array
/// holding every widget.
fn kids_pooled(count: u32) -> (Vec<u8>, Vec<u8>) {
    let signed = many_fields(count);
    let pool = 10_000;
    // Fields are objects 4, 6, 8, ...; their widgets 5, 7, 9, ...
    let mut changes = vec![(pool, Object::Array((0..count).map(|n| r(5 + 2 * n)).collect()))];
    for n in 0..count {
        changes.push((
            4 + 2 * n,
            Object::Dict(d(vec![
                ("FT", Object::name("Tx")),
                (
                    "T",
                    Object::String(laminapdf_cos::PdfString::literal(format!("f{n}").into_bytes())),
                ),
                ("Kids", r(pool)),
            ])),
        ));
    }
    let file = update(&signed, &changes);
    (signed, file)
}

#[test]
fn many_parents_pointing_at_one_new_array_are_judged_in_work_proportional_to_it() {
    // Four hundred fields, every `/Kids` redirected to one array of four hundred: judging each
    // parent's old list against the new array once is 160,000 steps, not a cube.
    let (signed, file) = kids_pooled(400);
    super::live::reset();
    let verdict = level(&file, signed.len(), Limits::STANDARD);
    // The pooled array is reached once for each parent that names it, each judged against one
    // counterpart: four hundred, not their square.
    assert!(
        super::live::lists_judged() <= 400,
        "{} lists",
        super::live::lists_judged()
    );
    assert!(reasons(&verdict).contains(&ChangeReason::FieldCreated), "{verdict:?}");
}

#[test]
fn a_cycle_of_arrays_in_the_field_tree_ends_in_the_names_a_da_uses() {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let looping = w.reserve();
    w.set(looping, Object::Array(vec![looping.into(), looping.into()]));
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Pages", pages.into()),
            (
                "AcroForm",
                Object::Dict(d(vec![("Fields", Object::Array(vec![looping.into()]))])),
            ),
        ]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![])),
            ("Count", Object::Integer(0)),
        ]),
    );
    let file = w.finish(&[("Root", root)].into_iter().collect()).unwrap();
    let cos = laminapdf_cos::Document::open(file, OpenOptions::default()).unwrap();
    // Each array is followed once: a handful of units, not the whole allowance.
    let (names, spent) = super::defaults::da_names(&cos, 100_000);
    assert!(names.is_some_and(|n| n.is_empty()));
    assert!(spent < 20, "{spent} units");
}

#[test]
fn many_fields_sharing_one_large_da_are_not_read_one_by_one_without_end() {
    // Fifty thousand fields naming one 1 MB `/DA`: the names are read once per distinct string,
    // and past what the analysis may spend on them nothing is known (a lock then holds).
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let da = w.add(Object::String(laminapdf_cos::PdfString::literal(vec![b'x'; 1 << 20])));
    let fields: Vec<Object> = (0..50_000)
        .map(|_| {
            w.add(Object::Dict(d(vec![("FT", Object::name("Tx")), ("DA", da.into())])))
                .into()
        })
        .collect();
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Pages", pages.into()),
            ("AcroForm", Object::Dict(d(vec![("Fields", Object::Array(fields))]))),
        ]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![])),
            ("Count", Object::Integer(0)),
        ]),
    );
    let file = w.finish(&[("Root", root)].into_iter().collect()).unwrap();
    let cos = laminapdf_cos::Document::open(file, OpenOptions::default()).unwrap();
    // The string is read once, not once for each field; and where the allowance is spent nothing
    // is known.
    let (names, spent) = super::defaults::da_names(&cos, 200_000);
    assert_eq!(names, Some(std::collections::BTreeSet::new()));
    assert!(spent < 100_000, "{spent}");
    assert_eq!(super::defaults::da_names(&cos, 1_000).0, None);
}

#[test]
fn a_prefix_keeps_only_the_objects_whose_headers_the_scan_meets() {
    // Object 2's header follows a letter: the index lists it, no scan meets it, so the section
    // holds object 1 only (a bomb of listed objects costs the cache what the file's bytes do).
    let mut file = b"%PDF-1.7\n".to_vec();
    let one = file.len();
    file.extend_from_slice(b"1 0 obj\n<< /Type /Catalog >>\nendobj\nx");
    let two = file.len();
    file.extend_from_slice(b"2 0 obj\n1\nendobj\n");
    let at = file.len();
    file.extend_from_slice(
        format!(
            "xref\n0 3\n0000000000 65535 f \n{one:010} 00000 n \n{two:010} 00000 n \ntrailer\n<< /Size 3 /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n"
        )
        .as_bytes(),
    );
    let prefix = laminapdf_cos::Document::open(file.clone(), OpenOptions::default()).unwrap();
    assert!(!prefix.was_repaired());
    let section = super::structure::Section::of(&prefix, &file, 0, file.len());
    assert_eq!(section.entries(), 1);
}

#[test]
fn a_prefix_that_cannot_be_opened_is_unreadable_not_read_as_the_file() {
    let signed = base();
    let file = update(
        &update(&signed, &[(50, Object::Integer(1))]),
        &[(51, Object::Integer(2))],
    );
    let new = laminapdf_cos::Document::open(file.clone(), OpenOptions::default()).unwrap();
    let old = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    let mut work = super::walk::Work::new(Limits::STANDARD);
    let known = |_: usize| false;
    let open = |_: usize, _: usize| None;
    let found = super::structure::findings(
        &old,
        &new,
        &file,
        signed.len(),
        &mut work,
        &super::structure::Opener {
            known: &known,
            open: &open,
        },
    );
    assert!(found.iter().any(|c| c.reason == ChangeReason::Unreadable), "{found:?}");
}

#[test]
fn a_resource_that_is_no_category_is_not_extended_even_when_direct() {
    let before = Object::Dict(d(vec![
        ("Font", Object::Dict(d(vec![("F1", r(7))]))),
        ("Encoding", Object::Dict(d(vec![("A", Object::Integer(1))]))),
    ]));
    let cos = laminapdf_cos::Document::open(base(), OpenOptions::default()).unwrap();
    let mut added = Vec::new();
    let extended = |key: &str, name: &str, added: &mut Vec<Vec<u8>>| {
        let Object::Dict(mut now) = before.clone() else {
            unreachable!()
        };
        let Some(Object::Dict(mut inner)) = now.get(key).cloned() else {
            unreachable!()
        };
        inner.insert(name, Object::Integer(2));
        now.insert(key, Object::Dict(inner));
        super::defaults::additions(&cos, &before, &Object::Dict(now), 0, added)
    };
    assert!(extended("Font", "F2", &mut added));
    assert_eq!(added, [b"F2".to_vec()]);
    assert!(!extended("Encoding", "B", &mut Vec::new()));
}

#[test]
fn the_da_names_are_read_once_for_all_the_judges_of_an_analysis() {
    // A lock is in force and a name is added to the form's defaults: each signature's judge asks
    // which names the `/DA`s use, and the answer is the same for all of them.
    let signed = base();
    let new = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    super::live::reset();
    let before = Object::Dict(d(vec![("Font", Object::Dict(d(vec![])))]));
    let after = Object::Dict(d(vec![("Font", Object::Dict(d(vec![("F9", Object::Integer(1))])))]));
    let cache = std::cell::RefCell::default();
    for _ in 0..3 {
        let mut judge = super::judge::Judge::new(&new, &new, (0, signed.len() as u64), true, (&cache, 100_000));
        judge.object(
            super::context::Ctx::FormDr,
            super::judge::Owner::default(),
            5,
            &before,
            &after,
        );
    }
    assert_eq!(super::live::da_reads(), 1);
}

#[test]
fn a_da_naming_thousands_of_distinct_resources_is_not_held_name_by_name() {
    let mut da = Vec::new();
    for n in 0..20_000 {
        da.extend_from_slice(format!("/n{n} 1 Tf ").as_bytes());
    }
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let field = w.add(Object::Dict(d(vec![
        ("FT", Object::name("Tx")),
        ("DA", Object::String(laminapdf_cos::PdfString::literal(da))),
    ])));
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Pages", pages.into()),
            (
                "AcroForm",
                Object::Dict(d(vec![("Fields", Object::Array(vec![field.into()]))])),
            ),
        ]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![])),
            ("Count", Object::Integer(0)),
        ]),
    );
    let file = w.finish(&[("Root", root)].into_iter().collect()).unwrap();
    let cos = laminapdf_cos::Document::open(file, OpenOptions::default()).unwrap();
    // Past what a form plausibly uses nothing is known, and a lock then holds.
    assert_eq!(super::defaults::da_names(&cos, 200_000).0, None);
}

#[test]
fn the_headers_of_a_revision_past_the_cap_are_a_limit_not_silence() {
    let signed = base();
    let mut file = signed.clone();
    // One revision that writes thirty objects.
    let changes: Vec<(u32, Object)> = (0..30u32).map(|n| (100 + n, Object::Integer(i64::from(n)))).collect();
    file = update(&file, &changes);
    let new = laminapdf_cos::Document::open(file.clone(), OpenOptions::default()).unwrap();
    let old = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    let mut work = super::walk::Work::new(Limits::STANDARD);
    let known = |_: usize| false;
    let open = |_: usize, _: usize| None;
    let found = super::structure::findings_with(
        &old,
        &new,
        &file,
        signed.len(),
        &mut work,
        &super::structure::Opener {
            known: &known,
            open: &open,
        },
        10,
    );
    assert!(
        found.iter().any(|c| c.reason == ChangeReason::LimitReached),
        "{found:?}"
    );
}

/// Three pages: one and two share the annotation list (object 6, with notes 8 and 9), three has
/// list 7 with note 8.
fn lists_shared_between_pages() -> Vec<u8> {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let [one, two, three] = [w.reserve(), w.reserve(), w.reserve()];
    let list_a = w.reserve();
    let list_b = w.reserve();
    let note = |n: i64| {
        d(vec![
            ("Type", Object::name("Annot")),
            ("Subtype", Object::name("Text")),
            (
                "Rect",
                Object::Array(vec![n.into(), 0.into(), (n + 9).into(), 9.into()]),
            ),
        ])
    };
    let (x, y) = (w.add(note(0)), w.add(note(20)));
    w.set(list_a, Object::Array(vec![x.into(), y.into()]));
    w.set(list_b, Object::Array(vec![x.into()]));
    w.set(
        root,
        d(vec![("Type", Object::name("Catalog")), ("Pages", pages.into())]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![one.into(), two.into(), three.into()])),
            ("Count", Object::Integer(3)),
        ]),
    );
    for (page, list) in [(one, list_a), (two, list_a), (three, list_b)] {
        w.set(
            page,
            d(vec![
                ("Type", Object::name("Page")),
                ("Parent", pages.into()),
                ("Annots", list.into()),
            ]),
        );
    }
    w.finish(&[("Root", root)].into_iter().collect()).unwrap()
}

#[test]
fn a_list_a_page_is_redirected_to_is_still_judged_against_what_it_held() {
    let signed = lists_shared_between_pages();
    let doc = laminapdf_cos::Document::open(signed.clone(), OpenOptions::default()).unwrap();
    let mut page = doc.object(4).unwrap().as_dict().unwrap().clone();
    // Page two now names list 7, and list 7 is made to read as list 6 did: from page two's side
    // nothing changed, from page three's, a note was added.
    page.insert("Annots", r(7));
    let file = update(
        &signed,
        &[(4, Object::Dict(page)), (7, Object::Array(vec![r(8), r(9)]))],
    );
    let verdict = level(&file, signed.len(), Limits::STANDARD);
    assert_eq!(verdict, ModificationLevel::Annotations, "{verdict:?}");
}

/// A one-page file with document information (object 5) and an XMP stream (6) of `xmp` bytes.
fn with_metadata(xmp: usize) -> Vec<u8> {
    let mut w = Writer::new(1, 7);
    let root = w.reserve();
    let pages = w.reserve();
    let page = w.reserve();
    let content = w.add(Object::Stream(Stream::new(d(vec![]), b"BT ET".to_vec())));
    let info = w.add(d(vec![("Producer", Object::name("signer"))]));
    let metadata = w.add(Object::Stream(Stream::new(
        d(vec![
            ("Type", Object::name("Metadata")),
            ("Subtype", Object::name("XML")),
        ]),
        vec![b' '; xmp],
    )));
    w.set(
        root,
        d(vec![
            ("Type", Object::name("Catalog")),
            ("Pages", pages.into()),
            ("Metadata", metadata.into()),
        ]),
    );
    w.set(
        pages,
        d(vec![
            ("Type", Object::name("Pages")),
            ("Kids", Object::Array(vec![page.into()])),
            ("Count", Object::Integer(1)),
        ]),
    );
    w.set(
        page,
        d(vec![
            ("Type", Object::name("Page")),
            ("Parent", pages.into()),
            ("Contents", content.into()),
        ]),
    );
    assert_eq!((info.num, metadata.num), (5, 6));
    w.finish(&[("Root", root), ("Info", info)].into_iter().collect())
        .unwrap()
}

#[test]
fn huge_document_information_is_paid_for_and_bounded() {
    let signed = with_metadata(16);
    // Ten thousand entries, each a string.
    let keys: Vec<String> = (0..10_000).map(|i| format!("K{i}")).collect();
    let entries: Dict = keys
        .iter()
        .map(|k| {
            (
                k.as_str(),
                Object::String(laminapdf_cos::PdfString::literal(vec![b'x'; 8])),
            )
        })
        .collect();
    let changes = [(5, Object::Dict(entries))];
    let file = update(&signed, &changes);
    assert_eq!(
        level(&file, signed.len(), Limits::STANDARD),
        ModificationLevel::PermittedLtv
    );
    // Within a budget too small for its entries, never permitted.
    let limits = Limits {
        items: 250_000,
        work: 5_000,
        per_signature: 5_000,
    };
    let verdict = level(&file, signed.len(), limits);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}

#[test]
fn a_huge_xmp_stream_is_compared_by_its_bytes_within_the_budget() {
    let signed = with_metadata(1 << 20);
    let rewritten = Object::Stream(Stream::new(
        d(vec![
            ("Type", Object::name("Metadata")),
            ("Subtype", Object::name("XML")),
        ]),
        vec![b'x'; 8 << 20],
    ));
    let file = update(&signed, &[(6, rewritten)]);
    assert_eq!(
        level(&file, signed.len(), Limits::STANDARD),
        ModificationLevel::PermittedLtv
    );
    // Comparing 9 MiB costs about 147,000 units: past this budget, never permitted.
    let limits = Limits {
        items: 250_000,
        work: 100_000,
        per_signature: 100_000,
    };
    let verdict = level(&file, signed.len(), limits);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}
