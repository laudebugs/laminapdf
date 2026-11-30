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
    assert!(matches!(level, ModificationLevel::Other(_)), "{level:?}");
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
    let limits = Limits { items: 1000, work: 3 };
    let verdict = level(&file, signed.len(), limits);
    assert!(reasons(&verdict).contains(&ChangeReason::LimitReached), "{verdict:?}");
}

#[test]
fn thousands_of_revisions_cost_what_one_update_does() {
    let signed = base();
    let mut file = signed.clone();
    for n in 0..400u32 {
        file = update(&file, &[(100 + n, Object::Integer(i64::from(n)))]);
    }
    // Orphans change nothing a viewer reaches, and the scan of the appended bytes is one pass:
    // under a work limit of a few thousand units the answer is still `None`, where a pass per
    // revision would run out of it.
    let limits = Limits {
        items: 1000,
        work: 5_000,
    };
    assert_eq!(level(&file, signed.len(), limits), ModificationLevel::None);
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
    let first_section = laminapdf_cos::Document::open(first.clone(), OpenOptions::default())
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
