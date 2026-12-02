//! Protecting a file and reading its protection through the façade (E11b, G.01 to G.04, G.11):
//! `SetEncryption` through `apply` and `save`, `encryption_info` before and after, and the
//! passwords and limits that come out.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing, reason = "test code")]

use laminapdf::{
    Cipher, Document, EncryptionPermissions, MetadataPatch, Op, OpenOptions, OpenedWith, PrintPermission, SaveMode,
    SaveOptions, SetEncryption, SetMetadata,
};
use laminapdf_test_fixtures::classic_with_root;

const SEED: [u8; 32] = [42; 32];

fn plain() -> Document {
    let bytes = classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 200] >>",
            "<< /Type /Page /Parent 2 0 R >>",
        ],
        "",
    );
    Document::open_bytes(bytes, OpenOptions::new()).unwrap()
}

/// `op` applied to a plain file and saved with a fixed seed.
fn protected(op: SetEncryption) -> Vec<u8> {
    let mut doc = plain();
    doc.apply(vec![Op::from(op)]).unwrap();
    assert!(doc.has_pending_encryption());
    let saved = doc.save(&SaveOptions::new().with_entropy_seed(SEED)).unwrap();
    assert!(saved.report.encrypted() && !doc.has_pending_encryption());
    saved.bytes
}

/// A plain file has no encryption to inspect.
/// capability: G.11 pdf read
#[test]
fn a_plain_file_has_no_encryption_info() {
    assert_eq!(plain().encryption_info(), None);
}

/// capability: G.01 pdf round-trip
/// capability: G.02 pdf round-trip
/// capability: G.03 pdf round-trip
#[test]
fn a_protected_file_opens_with_either_password_and_says_which() {
    let bytes = protected(SetEncryption::new("open-pw", "owner-pw"));
    let user = Document::open_bytes(bytes.clone(), OpenOptions::new().with_password("open-pw")).unwrap();
    let owner = Document::open_bytes(bytes.clone(), OpenOptions::new().with_password("owner-pw")).unwrap();
    assert_eq!(
        (
            user.encryption_info().unwrap().opened_with,
            owner.encryption_info().unwrap().opened_with
        ),
        (OpenedWith::User, OpenedWith::Owner)
    );
    let err = Document::open_bytes(bytes, OpenOptions::new()).err().unwrap();
    assert_eq!(err.code(), "password-required");
}

/// capability: G.11 pdf read
#[test]
fn the_info_names_the_handler_and_no_key() {
    let bytes = protected(SetEncryption::new("open-pw", "owner-pw"));
    let doc = Document::open_bytes(bytes, OpenOptions::new().with_password("open-pw")).unwrap();
    let info = doc.encryption_info().unwrap();
    assert_eq!(
        (
            info.handler,
            info.version,
            info.revision,
            info.key_bits,
            info.encrypt_metadata
        ),
        ("Standard", 5, 6, 256, true)
    );
    assert_eq!(
        (info.string_cipher, info.stream_cipher),
        (Cipher::Aes256, Cipher::Aes256)
    );
    assert!(!format!("{info:?}").contains("open-pw"));
}

/// capability: G.04 pdf round-trip
#[test]
fn the_permissions_the_op_sets_are_the_ones_the_file_reports() {
    let limits = EncryptionPermissions::default()
        .with_print(PrintPermission::LowResolution)
        .with_copy(false)
        .with_comment(false);
    let bytes = protected(SetEncryption::new("", "owner-pw").with_permissions(limits));
    let info = Document::open_bytes(bytes, OpenOptions::new())
        .unwrap()
        .encryption_info()
        .unwrap();
    let p = info.permissions;
    assert_eq!(
        (
            p.print,
            p.print_high_quality,
            p.copy,
            p.annotate,
            p.assemble,
            p.accessibility
        ),
        (true, false, false, false, true, true)
    );
    assert_eq!(info.opened_with, OpenedWith::User);
}

#[test]
fn a_protected_file_edits_and_saves_incrementally_without_the_password_again() {
    let bytes = protected(SetEncryption::new("open-pw", "owner-pw"));
    let mut doc = Document::open_bytes(bytes, OpenOptions::new().with_password("open-pw")).unwrap();
    doc.apply(vec![Op::from(SetMetadata::new(
        MetadataPatch::new().title(Some("Quarterly")),
        None,
    ))])
    .unwrap();
    let saved = doc
        .save(&SaveOptions::new().with_entropy_seed(SEED).with_mode(SaveMode::Auto))
        .unwrap();
    assert_eq!(
        (saved.report.mode(), saved.report.encrypted()),
        (SaveMode::Incremental, true)
    );
    let again = Document::open_bytes(saved.bytes, OpenOptions::new().with_password("open-pw")).unwrap();
    assert_eq!(again.metadata().unwrap().title.as_deref(), Some("Quarterly"));
}

/// A password made at run time, so no test password is a literal fed to the cipher.
fn runtime_password(label: &str) -> String {
    use std::hash::{BuildHasher, RandomState};
    format!("{label}-{:016x}", RandomState::new().hash_one(label))
}

/// A protect waiting for the save can be dropped (an editor's undo of it): the save then writes
/// the file unprotected, and a removal can be dropped the same way.
#[test]
fn a_change_of_protection_waiting_for_the_save_can_be_dropped() {
    let (user, owner) = (runtime_password("open"), runtime_password("owner"));
    let mut doc = plain();
    doc.apply(vec![Op::from(SetEncryption::new(&user, &owner))]).unwrap();
    doc.cancel_encryption().unwrap();
    assert!(!doc.has_pending_encryption());
    let saved = doc.save(&SaveOptions::new().with_entropy_seed(SEED)).unwrap();
    assert!(!saved.report.encrypted());
    let bytes = protected(SetEncryption::new(&user, &owner));
    let mut again = Document::open_bytes(bytes, OpenOptions::new().with_password(owner.as_str())).unwrap();
    again.apply(vec![Op::from(laminapdf::RemoveEncryption::new())]).unwrap();
    assert!(again.removes_encryption());
    again.cancel_encryption().unwrap();
    assert!(!again.removes_encryption());
}

/// Removing the protection (G.05): refused for the open password, which restricts, until the
/// permissions password is given; then one plaintext revision that opens without a password.
/// capability: G.05 pdf round-trip
#[test]
fn removing_the_protection_needs_the_permissions_password() {
    use laminapdf::{RemoveEncryption, Secret};
    let (user, owner) = (runtime_password("open"), runtime_password("owner"));
    let bytes = protected(SetEncryption::new(&user, &owner));
    let mut doc = Document::open_bytes(bytes, OpenOptions::new().with_password(user.as_str())).unwrap();
    let err = doc.apply(vec![Op::from(RemoveEncryption::new())]).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
    let err = doc.authenticate_owner(&Secret::new(&user)).unwrap_err();
    assert_eq!(err.code(), "wrong-password");
    doc.authenticate_owner(&Secret::new(&owner)).unwrap();
    assert_eq!(doc.encryption_info().unwrap().opened_with, OpenedWith::Owner);
    doc.apply(vec![Op::from(RemoveEncryption::new())]).unwrap();
    assert!(doc.removes_encryption());
    let saved = doc.save(&SaveOptions::new()).unwrap();
    assert_eq!(
        (
            saved.report.mode(),
            saved.report.encryption_removed(),
            doc.removes_encryption()
        ),
        (SaveMode::FullRewrite, true, false)
    );
    let plain = Document::open_bytes(saved.bytes, OpenOptions::new()).unwrap();
    assert_eq!(plain.encryption_info(), None);
}

/// Splitting or merging a protected file writes its pages without the protection: refused for
/// an open password whose limits forbid copying and assembly, allowed once the permissions
/// password is given (E11c review I1; Decided by the owner, #900).
#[test]
fn splitting_or_merging_a_restricted_file_needs_the_permissions_password() {
    use laminapdf::{Budget, MergeInput, MergeOptions, Secret, SplitBy};
    let (user, owner) = (runtime_password("open"), runtime_password("owner"));
    let limits = EncryptionPermissions::default().with_copy(false).with_assemble(false);
    let bytes = protected(SetEncryption::new(&user, &owner).with_permissions(limits));
    let mut doc = Document::open_bytes(bytes.clone(), OpenOptions::new().with_password(user.as_str())).unwrap();
    let by = SplitBy::Count(std::num::NonZeroUsize::MIN);
    assert_eq!(doc.split(&by).unwrap_err().code(), "owner-password-required");
    let mut job = doc.split_job(&by).unwrap();
    assert_eq!(
        job.step(&doc, Budget::units(8)).unwrap_err().code(),
        "owner-password-required"
    );
    let input = || MergeInput::new(bytes.clone()).with_password(user.as_str());
    let err = Document::merge(vec![input()], MergeOptions::default()).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
    let mut job = Document::merge_job(vec![input()], MergeOptions::default());
    let err = loop {
        match job.step(Budget::units(8)) {
            Ok(laminapdf::Step::Progress { .. }) => {}
            Ok(_) => panic!("merged"),
            Err(e) => break e,
        }
    };
    assert_eq!(err.code(), "owner-password-required");
    doc.authenticate_owner(&Secret::new(&owner)).unwrap();
    assert_eq!(doc.split(&by).unwrap().len(), 1);
    let input = MergeInput::new(bytes).with_password(owner.as_str());
    assert_eq!(
        Document::merge(vec![input], MergeOptions::default())
            .unwrap()
            .page_count()
            .unwrap(),
        1
    );
}

/// A file whose open password forbids copying and assembly: its bytes and both passwords.
fn restricted() -> (Vec<u8>, String, String) {
    let (user, owner) = (runtime_password("open"), runtime_password("owner"));
    let limits = EncryptionPermissions::default().with_copy(false).with_assemble(false);
    (
        protected(SetEncryption::new(&user, &owner).with_permissions(limits)),
        user,
        owner,
    )
}

/// The export job steps through the same check as `extract_pages` (E11c round 3).
#[test]
fn the_export_job_needs_the_permissions_password_too() {
    use laminapdf::{Budget, Secret};
    let (bytes, user, owner) = restricted();
    let mut doc = Document::open_bytes(bytes, OpenOptions::new().with_password(user.as_str())).unwrap();
    let ranges = vec![doc.page_infos().unwrap().into_iter().map(|p| p.id).collect()];
    let err = doc.export_job(ranges.clone()).step(&doc, Budget::units(8)).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
    doc.authenticate_owner(&Secret::new(&owner)).unwrap();
    assert!(doc.export_job(ranges).step(&doc, Budget::units(8)).is_ok());
}

/// `page_at` places a page of a PDF as a form: a file that forbids copying is refused.
#[test]
fn placing_a_page_of_a_restricted_file_is_refused() {
    use laminapdf::{ContentId, PdfDate, Pt, RectPt};
    let (bytes, ..) = restricted();
    let empty_open = protected(
        SetEncryption::new("", "owner-pw").with_permissions(EncryptionPermissions::default().with_copy(false)),
    );
    let mut doc = plain();
    let area = RectPt::from_xywh(Pt::new(10.0), Pt::new(10.0), Pt::new(50.0), Pt::new(50.0));
    let date: PdfDate = "D:20261130120000Z".parse().unwrap();
    let place = doc
        .page_at(0, ContentId::new("seal").unwrap(), area, empty_open, 0, date)
        .unwrap();
    assert_eq!(
        doc.apply(vec![Op::from(place)]).unwrap_err().code(),
        "owner-password-required"
    );
    // A file that needs a password doesn't open with the empty one at all.
    let place = doc
        .page_at(0, ContentId::new("seal").unwrap(), area, bytes, 0, date)
        .unwrap();
    assert_eq!(
        doc.apply(vec![Op::from(place)]).unwrap_err().code(),
        "content-object-invalid"
    );
}

/// A comment summary beside the pages copies each page: for a file whose open password
/// forbids copying it lists the comments without the pages and says why, until the
/// permissions password is given.
#[test]
fn a_comment_summary_of_a_restricted_file_lists_without_the_pages() {
    use laminapdf::{Font, NoteIcon, PageNotDrawn, PointPt, Pt, Secret, SummaryOptions, SummaryWarning, Warning};
    let (bytes, user, owner) = restricted();
    let mut doc = Document::open_bytes(bytes, OpenOptions::new().with_password(user.as_str())).unwrap();
    let note = doc
        .note_at(
            0,
            PointPt::new(Pt::new(20.0), Pt::new(20.0)),
            "Check",
            NoteIcon::Comment,
        )
        .unwrap();
    doc.apply(vec![Op::from(note)]).unwrap();
    let font = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/fonts/NotoSans-Regular.ttf"
    ))
    .unwrap();
    let options = SummaryOptions::new(Font::from_bytes(font).unwrap()).with_empty_pages(true);
    let not_drawn = |doc: &Document| -> Vec<PageNotDrawn> {
        let summary = doc.comment_summary(&options).unwrap();
        summary
            .warnings()
            .next_batch(u32::MAX)
            .into_iter()
            .filter_map(|w| match w {
                Warning::Summary(SummaryWarning::PageNotDrawn { reason, .. }) => Some(reason),
                _ => None,
            })
            .collect()
    };
    assert_eq!(not_drawn(&doc), [PageNotDrawn::CopyingNotAllowed]);
    doc.authenticate_owner(&Secret::new(&owner)).unwrap();
    assert_eq!(not_drawn(&doc), []);
}
