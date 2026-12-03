//! Copying pages out of an encrypted file into an unprotected document (E11c review I1;
//! Decided by the owner, #900): extracting, exporting or splitting pages, and
//! merging the file into another, inserting or replacing pages from it, write a document with no
//! `/Encrypt`. Whoever may not change the file's protection
//! ([`laminapdf_cos::Document::may_change_security`]) may do so only when the file's own `/P`
//! grants copying (bit 5), with a matching `/Perms` at R5/R6; otherwise
//! `owner-password-required`. Assembly (bit 11) is about restructuring the file itself, so it
//! allows none of these. Passwords come from the
//! fixtures' sidecars, never literals.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::fixture;
use laminapdf_cos::OpenOptions;
use laminapdf_model::Matrix;
use laminapdf_model::{PageId, PagePosition};
use laminapdf_ops::{
    AddContentObject, BlobId, ContentId, ContentObjectSpec, Document, InsertPagesFrom, MergeDocuments, MergeInput,
    MergeOptions, MergeSource, MetadataPatch, Op, Origin, ReplacePages, Secret, SetMetadata, UpdateContentObject,
};
use laminapdf_save::{Save, SaveOptions};
use laminapdf_syntax::crypt::PasswordKind;
use serde_json::Value;

/// The `which` (`"user"` or `"owner"`) password of `fixtures/encrypted/<file>`.
fn password(file: &str, which: &str) -> String {
    let passwords: Value = serde_json::from_slice(&fixture("encrypted/passwords.json")).unwrap();
    passwords["files"][file][which].as_str().unwrap().to_owned()
}

/// The owner password of `fixtures/encrypted/written/`'s files.
fn owner_of_written() -> String {
    let written: Value = serde_json::from_slice(&fixture("encrypted/written/expected.json")).unwrap();
    written["owner_password"].as_str().unwrap().to_owned()
}

/// `path` (under `fixtures/`) opened with `password`.
fn open(path: &str, password: &str) -> Document {
    Document::open(fixture(path), OpenOptions::default().with_password(password)).unwrap()
}

/// `fixtures/encrypted/<file>` opened with its `which` password.
fn opened(file: &str, which: &str) -> Document {
    open(&format!("encrypted/{file}"), &password(file, which))
}

fn page_ids(doc: &Document) -> Vec<PageId> {
    doc.pages().unwrap().iter().map(|p| p.id().clone()).collect()
}

/// Every page of `doc` extracted and saved: the output, or the error's code.
fn extract_all(doc: &Document) -> Result<Vec<u8>, &'static str> {
    let mut part = doc.extract_pages(&page_ids(doc)).map_err(|e| e.code())?;
    let mut out = Vec::new();
    part.save(&mut out, &SaveOptions::new()).unwrap();
    assert!(!out.windows(8).any(|w| w == b"/Encrypt"));
    Ok(out)
}

/// A plaintext target with `path` (opened with `password`) as a source, then `op(source, pages)`
/// applied: the error's code, if any.
fn import_into_plaintext(
    path: &str,
    password: &str,
    op: fn(laminapdf_ops::SourceId, &[PageId], &[PageId]) -> Op,
) -> Result<(), &'static str> {
    let mut target = open("encrypted/source.pdf", "");
    let id = target.add_source(fixture(path), Some(password)).unwrap();
    let pages = page_ids(&Document::open(fixture(path), OpenOptions::default().with_password(password)).unwrap());
    let targets = page_ids(&target);
    target
        .apply_all(Origin::Local, [op(id, &pages, &targets)])
        .map_err(|e| e.code())?;
    let mut out = Vec::new();
    target.save(&mut out, &SaveOptions::new()).unwrap();
    assert!(!out.windows(8).any(|w| w == b"/Encrypt"));
    Ok(())
}

fn merge(id: laminapdf_ops::SourceId, _: &[PageId], _: &[PageId]) -> Op {
    MergeDocuments::new(vec![MergeSource::new(id)], PagePosition::End).into()
}

fn insert(id: laminapdf_ops::SourceId, pages: &[PageId], _: &[PageId]) -> Op {
    InsertPagesFrom::new(id, pages.to_vec(), PagePosition::End).into()
}

fn replace(id: laminapdf_ops::SourceId, pages: &[PageId], targets: &[PageId]) -> Op {
    let n = pages.len().min(targets.len());
    ReplacePages::new(targets[..n].to_vec(), id, pages[..n].to_vec()).into()
}

const REFUSED: Result<(), &str> = Err("owner-password-required");

#[test]
fn extracting_needs_the_extract_permission_or_the_owner_password() {
    // Bit 5 clear: R6, R4 AES, R3, R2, the written R6 with an empty user password.
    for file in [
        "r6-aes-256-user.pdf",
        "r4-aes-128-user.pdf",
        "r3-rc4-128-user.pdf",
        "r2-rc4-40-user.pdf",
    ] {
        let doc = opened(file, "user");
        assert_eq!(extract_all(&doc).map(drop), REFUSED, "{file}");
        assert_eq!(
            doc.export_ranges(&[page_ids(&doc)]).map(drop).map_err(|e| e.code()),
            REFUSED,
            "{file}"
        );
        assert_eq!(
            doc.split(&laminapdf_ops::SplitBy::Count(std::num::NonZeroUsize::MIN))
                .map(drop)
                .map_err(|e| e.code()),
            REFUSED,
            "{file}"
        );
        let owner = opened(file, "owner");
        assert!(extract_all(&owner).is_ok(), "{file}: the owner password");
    }
    for (path, password) in [
        ("encrypted/written/r6-owner-permissions.pdf", ""),
        ("corpus/enc.pdf", ""),
    ] {
        assert_eq!(extract_all(&open(path, password)).map(drop), REFUSED, "{path}");
    }
}

#[test]
fn a_user_password_whose_p_grants_extraction_may_extract() {
    // Restricted otherwise (no printing, no assembly, no forms), but bit 5 set.
    for file in [
        "r5-aes-256-user.pdf",
        "r4-rc4-128-user.pdf",
        "r4-aes-128-cleartext-metadata-user.pdf",
    ] {
        let doc = opened(file, "user");
        assert!(!doc.cos().may_change_security(), "{file}: restricted");
        assert!(extract_all(&doc).is_ok(), "{file}");
    }
}

#[test]
fn an_edited_p_grants_no_extraction() {
    // R6 with bit 5 set by hand: /Perms no longer agrees, so the bit counts for nothing.
    let file = "r6-aes-256-user.pdf";
    let bytes = fixture(&format!("encrypted/{file}"));
    let at = bytes.windows(8).position(|w| w == b"/P -2324").unwrap();
    let edited = [&bytes[..at], b"/P -0004", &bytes[at + 8..]].concat();
    let doc = Document::open(edited, OpenOptions::default().with_password(password(file, "user"))).unwrap();
    assert_eq!(extract_all(&doc).map(drop), REFUSED);
}

#[test]
fn merging_needs_the_extract_permission_or_the_owner_password() {
    // Bit 5 clear, whatever bit 11 says: R6, R4 and R2 allow assembly but not copying.
    for file in ["r6-aes-256-user.pdf", "r4-aes-128-user.pdf", "r2-rc4-40-user.pdf"] {
        let path = format!("encrypted/{file}");
        let user = password(file, "user");
        for op in [merge, insert, replace] {
            assert_eq!(import_into_plaintext(&path, &user, op), REFUSED, "{file}");
            assert_eq!(
                import_into_plaintext(&path, &password(file, "owner"), op),
                Ok(()),
                "{file}: owner"
            );
        }
        let input = MergeInput::new(fixture(&path)).with_password(user);
        let err = Document::merge(vec![input], MergeOptions::default()).unwrap_err();
        assert_eq!(err.code(), "owner-password-required", "{file}");
    }
    // Empty user passwords: printing and accessibility only, and assembly without copying.
    for path in ["corpus/enc.pdf", "encrypted/written/r6-owner-permissions.pdf"] {
        assert_eq!(import_into_plaintext(path, "", merge), REFUSED, "{path}");
    }
}

#[test]
fn a_user_password_whose_p_grants_copying_may_merge() {
    // Bit 5 set: R5, and R4 files whose bit 11 is clear (assembly concerns the source itself).
    for file in [
        "r5-aes-256-user.pdf",
        "r4-rc4-128-user.pdf",
        "r4-aes-128-cleartext-metadata-user.pdf",
    ] {
        let user = password(file, "user");
        for op in [merge, insert, replace] {
            assert_eq!(
                import_into_plaintext(&format!("encrypted/{file}"), &user, op),
                Ok(()),
                "{file}"
            );
        }
    }
}

/// An R6 source with bit 5 set by hand: `/Perms` no longer agrees, so a merge is refused.
#[test]
fn an_edited_p_grants_no_merge() {
    let file = "r6-aes-256-user.pdf";
    let bytes = fixture(&format!("encrypted/{file}"));
    let at = bytes.windows(8).position(|w| w == b"/P -2324").unwrap();
    let edited = [&bytes[..at], b"/P -0004", &bytes[at + 8..]].concat();
    let mut target = open("encrypted/source.pdf", "");
    let id = target.add_source(edited, Some(&password(file, "user"))).unwrap();
    let err = target.apply_all(Origin::Local, [merge(id, &[], &[])]).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
}

/// A source refused with the open password is accepted once the same bytes are added again
/// with the permissions password.
#[test]
fn a_source_added_again_with_the_permissions_password_may_be_merged() {
    let file = "r6-aes-256-user.pdf";
    let bytes = fixture(&format!("encrypted/{file}"));
    let mut target = open("encrypted/source.pdf", "");
    let id = target.add_source(bytes.clone(), Some(&password(file, "user"))).unwrap();
    let err = target.apply_all(Origin::Local, [merge(id, &[], &[])]).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
    // A wrong password is refused as a fresh add refuses it; the open password changes nothing.
    let wrong = format!("{}-not", password(file, "owner"));
    let code = target.add_source(bytes.clone(), Some(&wrong)).map_err(|e| e.code());
    assert_eq!(code, Err("wrong-password"));
    assert_eq!(
        target.add_source(bytes.clone(), Some(&password(file, "user"))).unwrap(),
        id
    );
    let err = target.apply_all(Origin::Local, [merge(id, &[], &[])]).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
    assert_eq!(target.add_source(bytes, Some(&password(file, "owner"))).unwrap(), id);
    target.apply_all(Origin::Local, [merge(id, &[], &[])]).unwrap();
}

/// A refused copy inside a transaction of several ops leaves the target and its history as
/// they were.
#[test]
fn a_refused_copy_applies_none_of_its_transaction() {
    let file = "r6-aes-256-user.pdf";
    let mut target = open("encrypted/source.pdf", "");
    let id = target
        .add_source(fixture(&format!("encrypted/{file}")), Some(&password(file, "user")))
        .unwrap();
    let pages = target.page_count().unwrap();
    let title = SetMetadata::new(MetadataPatch::new().title(Some("Changed")), None);
    for copy in [merge(id, &[], &[]), insert(id, &page_ids(&opened(file, "user")), &[])] {
        let err = target
            .apply_all(Origin::Local, [Op::from(title.clone()), copy])
            .unwrap_err();
        assert_eq!(err.code(), "owner-password-required");
        assert_eq!(target.page_count().unwrap(), pages);
        assert!(!target.has_unsaved_changes() && !target.history().can_undo());
    }
}

/// The op that places page 0 of the PDF kept as `blob` on `doc`'s first page, as a form.
fn place(doc: &Document, blob: BlobId) -> Op {
    let page = doc.pages().unwrap().get(0).unwrap().id().clone();
    let spec = ContentObjectSpec::Form { blob, page: 0 };
    let at = Matrix::new([100.0, 0.0, 0.0, 100.0, 72.0, 72.0]);
    let date = "D:20261130120000Z".parse().unwrap();
    Op::from(AddContentObject::new(
        ContentId::new("seal").unwrap(),
        page,
        spec,
        at,
        date,
    ))
}

/// A plaintext document that can draw a placed page.
fn target_document() -> Document {
    open("encrypted/source.pdf", "").with_appearances(laminapdf_build::AnnotationAppearances)
}

/// Applies `op` to `target`; on success, saves it and asserts the output isn't encrypted.
/// The result is the error's code, if any.
fn apply_and_save(target: &mut Document, op: Op) -> Result<(), &'static str> {
    target.apply_all(Origin::Local, [op]).map_err(|e| e.code())?;
    let mut out = Vec::new();
    target.save(&mut out, &SaveOptions::new()).unwrap();
    assert!(!out.windows(8).any(|w| w == b"/Encrypt"));
    Ok(())
}

/// A page of a PDF placed as a form (`AddContentObject`) is a copy too. A blob on its own opens
/// with the empty password, and copying must be allowed.
#[test]
fn a_page_placed_as_a_form_from_a_blob_needs_the_extract_permission() {
    for path in ["corpus/enc.pdf", "encrypted/written/r6-owner-permissions.pdf"] {
        let mut doc = target_document();
        let blob = doc.add_blob(fixture(path));
        let op = place(&doc, blob);
        assert_eq!(apply_and_save(&mut doc, op), REFUSED, "{path}");
    }
    let mut doc = target_document();
    let blob = doc.add_blob(fixture("encrypted/r6-aes-256-empty.pdf"));
    let op = place(&doc, blob);
    assert_eq!(apply_and_save(&mut doc, op), Ok(()));
}

/// A file that needs a password to open can't be placed from its blob; added as a source with
/// its open password it opens, restricted, and with its permissions password it is placed.
#[test]
fn a_page_of_a_file_with_an_open_password_is_placed_from_its_authorised_source() {
    let file = "r6-aes-256-user.pdf";
    let bytes = fixture(&format!("encrypted/{file}"));
    let mut doc = target_document();
    let blob = doc.add_blob(bytes.clone());
    let op = place(&doc, blob);
    assert_eq!(apply_and_save(&mut doc, op.clone()), Err("content-object-invalid"));
    doc.add_source(bytes.clone(), Some(&password(file, "user"))).unwrap();
    assert_eq!(apply_and_save(&mut doc, op.clone()), REFUSED);
    doc.add_source(bytes, Some(&password(file, "owner"))).unwrap();
    assert_eq!(apply_and_save(&mut doc, op), Ok(()));
}

/// A file that opens with the empty password but forbids copying is placed once its source is
/// given the permissions password.
#[test]
fn a_page_of_a_restricted_file_is_placed_from_its_authorised_source() {
    let path = "encrypted/written/r6-owner-permissions.pdf";
    let mut doc = target_document();
    let blob = doc.add_source(fixture(path), None).unwrap();
    let op = place(&doc, blob);
    assert_eq!(apply_and_save(&mut doc, op.clone()), REFUSED);
    doc.add_source(fixture(path), Some(&owner_of_written())).unwrap();
    assert_eq!(apply_and_save(&mut doc, op), Ok(()));
}

/// The empty owner password of an R4 file is not tried on its own: a placement is refused until
/// it is given for the source, as extracting is until it is given for the document.
#[test]
fn an_empty_owner_password_places_a_page_once_given_for_the_source() {
    let file = "r4-aes-128-empty-owner.pdf";
    let bytes = fixture(&format!("encrypted/{file}"));
    let mut doc = target_document();
    let blob = doc.add_source(bytes.clone(), None).unwrap();
    let op = place(&doc, blob);
    assert_eq!(apply_and_save(&mut doc, op.clone()), REFUSED);
    doc.add_source(bytes, Some(&password(file, "owner"))).unwrap();
    assert_eq!(apply_and_save(&mut doc, op), Ok(()));
}

/// Replacing a placed page's bytes draws it again, from the new bytes' authorised source.
#[test]
fn a_placed_page_is_replaced_from_an_authorised_source() {
    let file = "r6-aes-256-user.pdf";
    let bytes = fixture(&format!("encrypted/{file}"));
    let mut doc = target_document();
    let plain = doc.add_blob(fixture("encrypted/source.pdf"));
    let op = place(&doc, plain);
    doc.apply_all(Origin::Local, [op]).unwrap();
    let replacement = doc.add_source(bytes.clone(), Some(&password(file, "user"))).unwrap();
    let page = doc.pages().unwrap().get(0).unwrap().id().clone();
    let date = "D:20261130130000Z".parse().unwrap();
    let swap = Op::from(UpdateContentObject::new(ContentId::new("seal").unwrap(), page, date).with_blob(replacement));
    assert_eq!(apply_and_save(&mut doc, swap.clone()), REFUSED);
    doc.add_source(bytes, Some(&password(file, "owner"))).unwrap();
    assert_eq!(apply_and_save(&mut doc, swap), Ok(()));
}

/// A password that is both the user's and the owner's opens an R4 file as the user's; given
/// as the owner's, it lifts the limit.
#[test]
fn a_password_that_is_both_extracts_once_given_as_the_owners() {
    let file = "r4-aes-128-same.pdf";
    let mut doc = opened(file, "user");
    assert_eq!(doc.cos().matched_password(), Some(PasswordKind::User));
    assert_eq!(extract_all(&doc).map(drop), REFUSED);
    doc.authenticate_owner(&Secret::new(password(file, "owner"))).unwrap();
    assert!(extract_all(&doc).is_ok());
}

/// An R4 file whose user and owner passwords are both empty opens as the user's (R2–R4 try
/// the user password first), restricted; the empty password given as the owner's then lifts
/// the limit, so anyone may.
#[test]
fn an_empty_owner_password_lifts_the_limit_once_given() {
    let file = "r4-aes-128-empty-owner.pdf";
    let mut doc = opened(file, "user");
    assert_eq!(doc.cos().matched_password(), Some(PasswordKind::User));
    assert!(!doc.cos().may_change_security());
    assert_eq!(extract_all(&doc).map(drop), REFUSED);
    doc.authenticate_owner(&Secret::new(password(file, "owner"))).unwrap();
    assert!(doc.cos().may_change_security());
    assert!(extract_all(&doc).is_ok());
}
