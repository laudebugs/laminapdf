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
    for n in 40..120u32 {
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
