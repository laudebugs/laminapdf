//! Saving redaction marks (E12 plan §6): `MarkRedaction` is class `Annotation`, so the signed
//! fixtures judge it as any comment (approval signatures, a `FieldMDP` lock and P3 allow it, P1
//! and P2 forbid it, usage rights need `/Annots /Create`), and so are the edits of a mark:
//! `UpdateAnnot` (`/Modify`), `DeleteAnnot` (`/Delete`) and `SetReviewState` (`/Create`). A mark
//! saves incrementally, reopens with its keys, and `qpdf --check` accepts the file.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use std::process::Command;

use common::fixture;
use common::save::editable;
use laminapdf_build::AnnotationAppearances;
use laminapdf_cos::OpenOptions;
use laminapdf_model::{AnnotId, AnnotSubtype, PageId, UserSpaceRect};
use laminapdf_ops::{
    AnnotSpecPatch, DeleteAnnot, MarkRedaction, Op, Origin, RedactArea, RedactLook, RedactPatch, ReviewState, Rgb,
    SetReviewState, UpdateAnnot,
};
use laminapdf_save::{ConstraintKind, DocMdpPermission, Restriction, Save as _, SaveMode, SaveOptions, SavePlanner};

fn id(text: &str) -> AnnotId {
    text.parse().unwrap()
}

fn area() -> RedactArea {
    RedactArea::area(UserSpaceRect::from_corners(72.0, 600.0, 300.0, 640.0))
}

/// The mark, then an edit of its look, its deletion and a review state: the planner judges each
/// by its class and right, so the IDs need not exist.
fn ops(page: PageId) -> Vec<Op> {
    let mut update = UpdateAnnot::new(id("a90.0"));
    let mut patch = RedactPatch::default();
    patch.fill = Some(Rgb::new(255, 255, 255));
    update.spec = Some(AnnotSpecPatch::Redact(patch));
    vec![
        MarkRedaction::new(page, area()).into(),
        update.into(),
        DeleteAnnot::new(id("a90.0")).into(),
        SetReviewState::new(id("a90.0"), ReviewState::Accepted).into(),
    ]
}

fn verdicts(name: &str) -> (ConstraintKind, Vec<Vec<Restriction>>) {
    let doc = editable(&fixture(&format!("signed/{name}")));
    let page = doc.pages().unwrap().get(0).unwrap().id().clone();
    let planner = SavePlanner::new(&doc).unwrap();
    let restrictions = ops(page)
        .iter()
        .map(|op| planner.would_violate(op).iter().map(|v| v.restriction).collect())
        .collect();
    (planner.constraint().kind(), restrictions)
}

fn none() -> (ConstraintKind, Vec<Vec<Restriction>>) {
    (ConstraintKind::AppendOnly, vec![Vec::new(); 4])
}

#[test]
fn approval_signatures_and_a_certification_that_allows_annotations_allow_marks() {
    assert_eq!(
        [
            verdicts("approval.pdf"),
            verdicts("two-signatures.pdf"),
            verdicts("certified-p3.pdf")
        ],
        [none(), none(), none()]
    );
}

#[test]
fn a_fieldmdp_lock_allows_marks_since_they_change_no_field() {
    assert_eq!(verdicts("locked.pdf"), none());
}

#[test]
fn a_certification_without_annotations_forbids_marks() {
    let all = |p| (ConstraintKind::AppendOnly, vec![vec![Restriction::DocMdp(p)]; 4]);
    assert_eq!(
        [verdicts("certified-p1.pdf"), verdicts("certified-p2.pdf")],
        [all(DocMdpPermission::NoChanges), all(DocMdpPermission::FormFill)]
    );
}

/// `usage-rights.pdf` grants `/Annots [/Create /Delete]`: marking, deleting and reviewing are
/// allowed, editing a mark's look (`/Modify`) isn't. `usage-rights-form-add.pdf` grants no
/// `/Annots` at all.
#[test]
fn usage_rights_allow_each_mark_op_only_with_its_own_annots_right() {
    let (_, granted) = verdicts("usage-rights.pdf");
    assert_eq!(granted, [vec![], vec![Restriction::UsageRights], vec![], vec![]]);
    let (_, none_granted) = verdicts("usage-rights-form-add.pdf");
    assert_eq!(none_granted, vec![vec![Restriction::UsageRights]; 4]);
}

/// What `qpdf --check` says of `bytes`: `None` when qpdf isn't installed (the fast lane has
/// none; the full lane's round trip runs it), so a missing tool is never read as a pass.
fn qpdf_check(bytes: &[u8]) -> Option<bool> {
    let dir = std::env::temp_dir().join(format!("lamina-redaction-marks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("out.pdf");
    std::fs::write(&path, bytes).unwrap();
    let verdict = Command::new("qpdf")
        .arg("--check")
        .arg(&path)
        .output()
        .ok()
        .map(|o| o.status.success());
    std::fs::remove_dir_all(&dir).unwrap();
    if verdict.is_none() {
        eprintln!("qpdf isn't installed: the qpdf --check of the saved mark was skipped");
    }
    verdict
}

#[test]
fn a_mark_saves_incrementally_and_reopens_as_a_redact_annotation() {
    let mut doc = editable(&fixture("redaction/text-line.pdf")).with_appearances(AnnotationAppearances);
    let base = doc.data().unwrap().to_vec();
    let page = doc.pages().unwrap().get(0).unwrap().id().clone();
    let look = RedactLook::new(Rgb::new(0, 0, 0)).with_overlay_text("Redacted", false);
    doc.apply_all(Origin::Local, [MarkRedaction::new(page, area()).with_look(look).into()])
        .unwrap();
    let planner = SavePlanner::new(&doc).unwrap();
    assert_eq!(planner.constraint().kind(), ConstraintKind::Free);
    let mut bytes = Vec::new();
    doc.save(&mut bytes, &SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap();
    let reopened = laminapdf_model::Document::open(bytes.clone(), OpenOptions::default()).unwrap();
    let pages = reopened.pages().unwrap();
    let annots = reopened.annotations(&pages.get(0).unwrap()).unwrap();
    assert_eq!(
        (
            bytes.starts_with(&base),
            annots.len(),
            annots[0].subtype.clone(),
            annots[0].contents.clone(),
            annots[0].has_appearance,
        ),
        (true, 1, AnnotSubtype::Redact, None, true)
    );
    assert_ne!(qpdf_check(&bytes), Some(false), "qpdf --check refused the saved mark");
}
