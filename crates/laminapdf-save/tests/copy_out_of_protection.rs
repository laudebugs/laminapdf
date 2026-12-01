//! Copying pages out of an encrypted file into an unprotected document (E11c review I1;
//! Proposed, pending owner decision, #900): extracting, exporting or splitting pages, and
//! merging the file into another, inserting or replacing pages from it, write a document with no
//! `/Encrypt`. Whoever may not change the file's protection
//! ([`laminapdf_cos::Document::may_change_security`]) may do so only when the file's own `/P`
//! grants that operation (bit 5 to extract; bit 11 from R3, bit 4 at R2, to assemble), with a
//! matching `/Perms` at R5/R6; otherwise `owner-password-required`. Passwords come from the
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
use laminapdf_model::{PageId, PagePosition};
use laminapdf_ops::{
    Document, InsertPagesFrom, MergeDocuments, MergeInput, MergeOptions, MergeSource, Op, Origin, ReplacePages, Secret,
};
use laminapdf_save::{Save, SaveOptions};
use laminapdf_syntax::crypt::PasswordKind;
use serde_json::Value;

/// The `which` (`"user"` or `"owner"`) password of `fixtures/encrypted/<file>`.
fn password(file: &str, which: &str) -> String {
    let passwords: Value = serde_json::from_slice(&fixture("encrypted/passwords.json")).unwrap();
    passwords["files"][file][which].as_str().unwrap().to_owned()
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
fn merging_needs_the_assemble_permission_or_the_owner_password() {
    // Bit 11 clear (R4), though bit 5 is set: the permission is the operation's own.
    for file in ["r4-rc4-128-user.pdf", "r4-aes-128-cleartext-metadata-user.pdf"] {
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
    // R6 with an empty user password: printing and accessibility only.
    assert_eq!(import_into_plaintext("corpus/enc.pdf", "", merge), REFUSED);
}

#[test]
fn a_user_password_whose_p_grants_assembly_may_merge() {
    // R6 and R4 with bit 11 set though bit 5 is clear; R2, where bit 4 is assembly.
    for file in ["r6-aes-256-user.pdf", "r4-aes-128-user.pdf", "r2-rc4-40-user.pdf"] {
        let user = password(file, "user");
        for op in [merge, insert, replace] {
            assert_eq!(
                import_into_plaintext(&format!("encrypted/{file}"), &user, op),
                Ok(()),
                "{file}"
            );
        }
    }
    // Written by lamina at R6 with an empty user password, copying forbidden, assembly allowed.
    let written = "encrypted/written/r6-owner-permissions.pdf";
    assert_eq!(extract_all(&open(written, "")).map(drop), REFUSED);
    assert_eq!(import_into_plaintext(written, "", merge), Ok(()));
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
