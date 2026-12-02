//! The sanitiser ops and the save planner (E11d, E11h, E11 plan §5): each op is a `Document` change
//! that needs a full rewrite, so on every signed fixture it is a conflict, and the save refuses
//! until the signatures may go; on an unsigned file the save is one full rewrite, which keeps an
//! encrypted file's protection; and undoing the op leaves the next save byte-identical.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use std::hash::{BuildHasher, RandomState};

use common::fixture;
use laminapdf_cos::OpenOptions;
use laminapdf_ops::{
    Document, Op, Origin, Sanitise, StripActiveContent, StripAnnotations, StripAttachments, StripHiddenContent,
    StripMetadata,
};
use laminapdf_save::{ConstraintKind, Restriction, RewriteReason, Save, SaveMode, SaveOptions, SavePlanner};

/// Every signed fixture: no certification (an approval), `DocMDP` P1, P2 and P3, a field lock,
/// a usage-rights signature, two signatures, a document timestamp, and a signed encrypted file.
const SIGNED: [&str; 10] = [
    "signed/approval.pdf",
    "signed/certified-p1.pdf",
    "signed/certified-p2.pdf",
    "signed/certified-p3.pdf",
    "signed/form-locked-exclude.pdf",
    "signed/locked.pdf",
    "signed/usage-rights.pdf",
    "signed/two-signatures.pdf",
    "signed/timestamp.pdf",
    "signed/signed-encrypted.pdf",
];

fn ops() -> [Op; 6] {
    [
        StripMetadata::new().into(),
        StripAnnotations::new().into(),
        StripAttachments::new().into(),
        StripActiveContent::new().into(),
        StripHiddenContent::new().into(),
        Sanitise::all().into(),
    ]
}

fn open(path: &str) -> Document {
    Document::open(fixture(path), OpenOptions::default()).unwrap()
}

#[test]
fn would_violate_is_a_conflict_for_every_op_on_every_signed_fixture() {
    for path in SIGNED {
        let doc = open(path);
        let planner = SavePlanner::new(&doc).unwrap();
        let signatures = planner.constraint().signatures.len();
        for op in ops() {
            let violations = planner.would_violate(&op);
            let signed_bytes = violations
                .iter()
                .filter(|v| v.restriction == Restriction::SignedBytes)
                .count();
            assert!(signatures > 0 && signed_bytes == signatures, "{path} {op:?}");
            let mut constraint = planner.constraint().clone();
            constraint.violations.extend(violations);
            constraint.rewrite_reasons.push(RewriteReason::OpRequiresRewrite);
            assert_eq!(constraint.kind(), ConstraintKind::Conflict, "{path} {op:?}");
        }
    }
}

#[test]
fn an_unsigned_file_has_nothing_to_violate() {
    let doc = open("sanitise/hidden-everything.pdf");
    let planner = SavePlanner::new(&doc).unwrap();
    for op in ops() {
        assert_eq!(planner.would_violate(&op), Vec::new(), "{op:?}");
    }
}

#[test]
fn a_signed_file_refuses_until_the_signatures_may_go() {
    let mut doc = open("signed/certified-p2.pdf");
    doc.apply_all(Origin::Local, [Op::from(Sanitise::all())]).unwrap();
    let mut out = Vec::new();
    let err = doc.save(&mut out, &SaveOptions::new()).unwrap_err();
    assert_eq!((err.code(), out.len()), ("would-invalidate-signatures", 0));
    let report = doc
        .save(&mut out, &SaveOptions::new().with_invalidate_signatures(true))
        .unwrap();
    assert_eq!((report.mode(), report.invalidated().len()), (SaveMode::FullRewrite, 1));
}

#[test]
fn an_incremental_save_is_refused() {
    let mut doc = open("sanitise/only-metadata.pdf");
    doc.apply_all(Origin::Local, [Op::from(StripMetadata::new())]).unwrap();
    let err = doc
        .save(&mut Vec::new(), &SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap_err();
    assert_eq!(err.code(), "requires-rewrite");
}

#[test]
fn undo_leaves_the_next_save_byte_identical() {
    for op in ops() {
        let source = fixture("sanitise/hidden-everything.pdf");
        let mut doc = open("sanitise/hidden-everything.pdf");
        doc.apply_all(Origin::Local, [op.clone()]).unwrap();
        doc.undo().unwrap();
        let mut out = Vec::new();
        doc.save(&mut out, &SaveOptions::new()).unwrap();
        assert_eq!(out, source, "{op:?}");
    }
}

#[test]
fn a_file_with_nothing_to_remove_is_still_rewritten_once() {
    let mut doc = open("corpus/hello-incremental.pdf");
    doc.apply_all(Origin::Local, [Op::from(Sanitise::all())]).unwrap();
    assert!(doc.rewrite_requested().is_some());
    let mut out = Vec::new();
    let report = doc.save(&mut out, &SaveOptions::new()).unwrap();
    assert_eq!(report.mode(), SaveMode::FullRewrite);
    assert_eq!(out.windows(9).filter(|w| *w == b"startxref").count(), 1);
    assert!(doc.rewrite_requested().is_none() && !doc.has_unsaved_changes());
}

/// 32 bytes that differ on every run (no seed is a literal).
fn runtime_seed() -> [u8; 32] {
    let seed: Vec<u8> = (0..4_u8)
        .flat_map(|i| RandomState::new().hash_one(i).to_le_bytes())
        .collect();
    seed.try_into().unwrap()
}

#[test]
fn sanitising_an_encrypted_file_keeps_its_protection() {
    let passwords: serde_json::Value = serde_json::from_slice(&fixture("encrypted/passwords.json")).unwrap();
    let owner = passwords["files"]["r6-aes-256-user.pdf"]["owner"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut doc = Document::open(
        fixture("encrypted/r6-aes-256-user.pdf"),
        OpenOptions::default().with_password(owner),
    )
    .unwrap();
    doc.apply_all(Origin::Local, [Op::from(Sanitise::all())]).unwrap();
    let mut out = Vec::new();
    let report = doc
        .save(&mut out, &SaveOptions::new().with_entropy_seed(runtime_seed()))
        .unwrap();
    assert_eq!((report.mode(), report.encrypted()), (SaveMode::FullRewrite, true));
    assert!(out.windows(8).any(|w| w == b"/Encrypt"));
}

/// S8: cancelling the rewrite a sanitise that found nothing asked for leaves the other pending
/// edit to save as it would have: incrementally, without touching the signature.
#[test]
fn cancelling_a_requested_rewrite_leaves_the_other_edits_as_they_were() {
    let mut doc = open("signed/approval.pdf");
    let title = laminapdf_ops::SetMetadata::new(laminapdf_ops::MetadataPatch::new().title(Some("x")), None);
    doc.apply_all(Origin::Local, [Op::from(title)]).unwrap();
    let before = doc.pending_changes().clone();
    doc.apply_all(Origin::Local, [Op::from(Sanitise::new(Vec::new()))])
        .unwrap();
    assert!(doc.rewrite_requested().is_some());
    doc.cancel_rewrite().unwrap();
    assert_eq!(doc.pending_changes(), &before);
    let report = doc.save(&mut Vec::new(), &SaveOptions::new()).unwrap();
    assert_eq!((report.mode(), report.invalidated().len()), (SaveMode::Incremental, 0));
}

/// A sanitise that found nothing on a signed file still needs the rewrite, which the
/// signature forbids until the override.
#[test]
fn a_requested_rewrite_on_a_signed_file_is_refused_without_the_override() {
    let mut doc = open("signed/approval.pdf");
    doc.apply_all(Origin::Local, [Op::from(Sanitise::new(Vec::new()))])
        .unwrap();
    let err = doc.save(&mut Vec::new(), &SaveOptions::new()).unwrap_err();
    assert_eq!(err.code(), "would-invalidate-signatures");
}

/// R7: an edit, then a metadata strip undone: the save stamps the metadata again and is
/// incremental, as if no strip had run.
#[test]
fn an_undone_metadata_strip_leaves_the_save_as_it_was() {
    let mut doc = open("corpus/hello.pdf");
    let title = laminapdf_ops::SetMetadata::new(laminapdf_ops::MetadataPatch::new().title(Some("x")), None);
    doc.apply_all(Origin::Local, [Op::from(title)]).unwrap();
    doc.apply_all(Origin::Local, [Op::from(StripMetadata::new())]).unwrap();
    doc.undo().unwrap();
    let options = SaveOptions::new().with_metadata_date("D:20261201000000Z".parse().unwrap());
    let report = doc.save(&mut Vec::new(), &options).unwrap();
    assert_eq!(
        (report.mode(), report.metadata_updated()),
        (SaveMode::Incremental, true)
    );
}
