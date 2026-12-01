//! `RemoveEncryption` and changing the protection of an encrypted file (E11c, E11 plan §2.2):
//! only whoever opened the file with the owner password, or with a user password that grants
//! every permission, may do either; the save writes a plaintext full rewrite with no `/Encrypt`,
//! one revision and nothing left of the encrypted bytes. Passwords come from the fixtures'
//! sidecars (`fixtures/encrypted/passwords.json`, `written/expected.json`), never literals.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use std::hash::{BuildHasher, RandomState};

use common::fixture;
use common::save::set_title;
use laminapdf_cos::{Object, OpenOptions};
use laminapdf_ops::{Document, ModificationClass, Op, Origin, RemoveEncryption, Secret, SetEncryption};
use laminapdf_save::{
    ConstraintKind, FullWriter, IncrementalWriter, Restriction, RewriteReason, Save, SaveMode, SaveOptions, SavePlanner,
};
use laminapdf_syntax::crypt::PasswordKind;
use serde_json::Value;

fn passwords() -> Value {
    serde_json::from_slice(&fixture("encrypted/passwords.json")).unwrap()
}

/// The `which` (`"user"` or `"owner"`) password of `fixtures/encrypted/<file>`.
fn password(file: &str, which: &str) -> String {
    passwords()["files"][file][which].as_str().unwrap().to_owned()
}

/// Every readable fixture of `fixtures/encrypted/`.
fn files() -> Vec<String> {
    passwords()["files"].as_object().unwrap().keys().cloned().collect()
}

fn open(path: &str, password: &str) -> Document {
    Document::open(fixture(path), OpenOptions::default().with_password(password)).unwrap()
}

/// `fixtures/encrypted/<file>` opened with its `which` password.
fn opened(file: &str, which: &str) -> Document {
    open(&format!("encrypted/{file}"), &password(file, which))
}

/// 32 bytes that differ on every run, for the saves that encrypt (no key or seed is a literal).
fn runtime_seed() -> [u8; 32] {
    let mut seed = [0; 32];
    for (i, chunk) in seed.chunks_mut(8).enumerate() {
        chunk.copy_from_slice(&RandomState::new().hash_one(i).to_le_bytes());
    }
    seed
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}

/// Applies `RemoveEncryption` and saves: the output bytes.
fn remove(doc: &mut Document) -> Vec<u8> {
    doc.apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap();
    let mut out = Vec::new();
    let report = doc.save(&mut out, &SaveOptions::new()).unwrap();
    assert_eq!(
        (report.mode(), report.encryption_removed(), report.encrypted()),
        (SaveMode::FullRewrite, true, false)
    );
    out
}

/// Each page's decoded content, the XMP packet and the title: what the file says.
fn plaintext(doc: &laminapdf_model::Document) -> (Vec<Vec<u8>>, Option<Vec<u8>>, Option<String>) {
    let pages = doc.pages().unwrap();
    let contents = pages.iter().map(|p| doc.page_content(p.cos()).unwrap()).collect();
    let cos = doc.cos();
    let xmp = cos
        .catalog()
        .unwrap()
        .get("Metadata")
        .map(|m| match &*cos.deref(m).unwrap() {
            Object::Stream(s) => cos.decode_stream(s).unwrap(),
            other => panic!("not a stream: {other:?}"),
        });
    let title = doc.info().unwrap().and_then(|i| i.title().unwrap());
    (contents, xmp, title)
}

/// Windows of the encrypted bytes right after each `stream` keyword of `bytes`: ciphertext that
/// must not survive a removal. Streams the handler leaves in plaintext (an `/Identity` crypt
/// filter or `/StmF`, cross-reference streams, metadata under `/EncryptMetadata false`) are
/// skipped.
fn ciphertext_samples(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if contains(bytes, b"/StmF /Identity") {
        return out; // no stream is encrypted
    }
    let mut at = 0;
    while let Some(i) = bytes[at..]
        .windows(7)
        .position(|w| w == b"stream\n" || w == b"stream\r")
    {
        let keyword = at + i;
        let start = keyword + if bytes[keyword + 6] == b'\r' { 8 } else { 7 };
        at = start;
        let header_start = bytes[..keyword].windows(3).rposition(|w| w == b"obj").unwrap_or(0);
        let header = &bytes[header_start..keyword];
        let clear_metadata = contains(bytes, b"/EncryptMetadata false") && contains(header, b"/Metadata");
        let plain = bytes[..keyword].ends_with(b"end")
            || clear_metadata
            || [&b"/Identity"[..], b"/XRef"]
                .iter()
                .any(|marker| contains(header, marker));
        if !plain && let Some(sample) = bytes.get(start..start + 16) {
            out.push(sample.to_vec());
        }
    }
    out
}

#[test]
fn the_owner_password_removes_every_handler_to_one_plaintext_revision() {
    for file in files() {
        let source = fixture(&format!("encrypted/{file}"));
        let mut doc = opened(&file, "owner");
        let before = plaintext(&doc);
        let out = remove(&mut doc);
        assert!(!contains(&out, b"/Encrypt"), "{file}: no /Encrypt");
        assert_eq!(
            (count(&out, b"startxref"), contains(&out, b"/Prev")),
            (1, false),
            "{file}: one revision"
        );
        let samples = ciphertext_samples(&source);
        assert!(
            !samples.is_empty() || file == "identity-stmf.pdf",
            "{file}: nothing sampled"
        );
        for sample in samples {
            assert!(!contains(&out, &sample), "{file}: encrypted bytes survived");
        }
        let reopened = laminapdf_model::Document::open(out, OpenOptions::default()).unwrap();
        assert!(!reopened.cos().is_encrypted() && !reopened.was_repaired(), "{file}");
        assert_eq!(plaintext(&reopened), before, "{file}: every object decrypted");
    }
}

#[test]
fn a_user_password_that_grants_everything_may_remove_the_protection() {
    let mut granted = 0;
    for file in files() {
        let mut doc = opened(&file, "user");
        if doc.cos().matched_password() != Some(PasswordKind::User) || !doc.cos().may_change_security() {
            continue; // the owner's too (`r6-aes-256-same.pdf`), or a restricting one
        }
        granted += 1;
        let out = remove(&mut doc);
        assert!(!contains(&out, b"/Encrypt"), "{file}");
    }
    assert!(granted >= 5, "the empty-password fixtures grant everything");
}

#[test]
fn a_restricting_user_password_is_refused_and_nothing_is_pending() {
    for file in [
        "r6-aes-256-user.pdf",
        "r5-aes-256-user.pdf",
        "r4-aes-128-user.pdf",
        "r2-rc4-40-user.pdf",
    ] {
        let mut doc = opened(file, "user");
        let err = doc
            .apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
            .unwrap_err();
        assert_eq!(err.code(), "owner-password-required", "{file}");
        assert!(!doc.removes_encryption() && !doc.has_unsaved_changes(), "{file}");
    }
}

#[test]
fn an_empty_user_password_that_restricts_is_refused() {
    // Opens without a prompt, and forbids printing at full quality, copying and more.
    let mut doc = open("encrypted/written/r6-owner-permissions.pdf", "");
    let err = doc
        .apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
}

#[test]
fn the_remove_encryption_save_option_is_held_to_the_same_check() {
    let mut doc = opened("r6-aes-256-user.pdf", "user");
    set_title(&mut doc, "Changed");
    for mode in [SaveMode::Auto, SaveMode::FullRewrite] {
        let mut out = Vec::new();
        let options = SaveOptions::new().with_mode(mode).with_remove_encryption(true);
        let err = doc.save(&mut out, &options).unwrap_err();
        assert_eq!((err.code(), out.len()), ("owner-password-required", 0), "{mode:?}");
    }
    let mut out = Vec::new();
    let err = FullWriter::new(doc.cos(), SaveOptions::new().with_remove_encryption(true))
        .write(&mut out)
        .unwrap_err();
    assert_eq!((err.code(), out.len()), ("owner-password-required", 0));
}

#[test]
fn an_incremental_writer_never_appends_plaintext_to_an_encrypted_file() {
    let file = "r6-aes-256-user.pdf";
    let mut doc = opened(file, "owner");
    set_title(&mut doc, "Changed");
    let options = SaveOptions::new()
        .with_remove_encryption(true)
        .with_entropy_seed(runtime_seed());
    let mut out = Vec::new();
    let err = IncrementalWriter::new(doc.cos(), options).write(&mut out).unwrap_err();
    assert_eq!((err.code(), out.len()), ("requires-rewrite", 0));
    let err = doc
        .save(&mut out, &options.with_mode(SaveMode::Incremental))
        .unwrap_err();
    assert_eq!((err.code(), out.len()), ("requires-rewrite", 0));
}

#[test]
fn the_owner_password_given_after_opening_authorises_the_removal() {
    let file = "r6-aes-256-user.pdf";
    let mut doc = opened(file, "user");
    let wrong = Secret::new(format!("{}-not", password(file, "owner")));
    assert_eq!(
        doc.authenticate_owner(&wrong).map_err(|e| e.code()),
        Err("wrong-password")
    );
    let user = Secret::new(password(file, "user"));
    assert_eq!(
        doc.authenticate_owner(&user).map_err(|e| e.code()),
        Err("wrong-password")
    );
    assert!(!doc.cos().may_change_security());
    doc.authenticate_owner(&Secret::new(password(file, "owner"))).unwrap();
    assert_eq!(doc.cos().matched_password(), Some(PasswordKind::Owner));
    assert!(!contains(&remove(&mut doc), b"/Encrypt"));
}

/// A password an op log left out (`null`) is not the empty password: it is refused as missing.
#[test]
fn a_missing_password_is_not_tried() {
    let mut doc = opened("r6-aes-256-user.pdf", "user");
    let err = doc.authenticate_owner(&Secret::missing()).unwrap_err();
    assert_eq!(err.code(), "secret-missing");
}

#[test]
fn no_error_or_debug_output_names_the_password_tried() {
    let file = "r6-aes-256-user.pdf";
    let mut doc = opened(file, "user");
    let attempt = format!("{}-attempt", password(file, "owner"));
    let err = doc.authenticate_owner(&Secret::new(&attempt)).unwrap_err();
    let shown = format!("{err} {err:?} {doc:?}");
    assert!(!shown.contains(&attempt), "{shown}");
}

#[test]
fn an_unencrypted_file_has_nothing_to_remove() {
    let mut doc = open("corpus/hello.pdf", "");
    let err = doc
        .apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap_err();
    assert_eq!(err.code(), "not-encrypted");
    let err = doc.authenticate_owner(&Secret::new("")).unwrap_err();
    assert_eq!(err.code(), "not-encrypted");
}

#[test]
fn changing_the_passwords_needs_the_same_authorisation() {
    let file = "r6-aes-256-user.pdf";
    let change = || {
        Op::from(SetEncryption::new(
            password(file, "user") + "-new",
            password(file, "owner") + "-new",
        ))
    };
    let mut doc = opened(file, "user");
    let err = doc.apply_all(Origin::Local, [change()]).unwrap_err();
    assert_eq!(err.code(), "owner-password-required");
    assert!(doc.pending_encryption().is_none());

    let mut doc = opened(file, "owner");
    doc.apply_all(Origin::Local, [change()]).unwrap();
    let mut out = Vec::new();
    doc.save(&mut out, &SaveOptions::new().with_entropy_seed(runtime_seed()))
        .unwrap();
    let reopen = |pw: String| laminapdf_model::Document::open(out.clone(), OpenOptions::default().with_password(pw));
    assert!(reopen(password(file, "user") + "-new").is_ok());
    assert_eq!(
        reopen(password(file, "user")).err().map(|e| e.code()),
        Some("wrong-password")
    );
}

#[test]
fn old_revisions_go_with_the_encryption() {
    let file = "r6-aes-256-user.pdf";
    // Two encrypted revisions: the fixture and an edit appended to it.
    let mut doc = opened(file, "owner");
    set_title(&mut doc, "LAMINA-OLD-REVISION");
    let mut two = Vec::new();
    let options = SaveOptions::new().with_entropy_seed(runtime_seed());
    assert_eq!(doc.save(&mut two, &options).unwrap().mode(), SaveMode::Incremental);
    assert_eq!(count(&two, b"startxref"), 2);

    let mut doc = Document::open(
        two.clone(),
        OpenOptions::default().with_password(password(file, "owner")),
    )
    .unwrap();
    set_title(&mut doc, "LAMINA-NEWEST");
    let out = remove(&mut doc);
    assert_eq!((count(&out, b"startxref"), contains(&out, b"/Prev")), (1, false));
    assert!(!contains(&out, b"LAMINA-OLD-REVISION") && !contains(&out, b"Secret document"));
    let samples = ciphertext_samples(&two);
    assert!(samples.len() >= 4, "both revisions sampled");
    for sample in samples {
        assert!(!contains(&out, &sample), "encrypted bytes survived");
    }
    let reopened = laminapdf_model::Document::open(out, OpenOptions::default()).unwrap();
    assert_eq!(plaintext(&reopened).2.as_deref(), Some("LAMINA-NEWEST"));
}

#[test]
fn the_save_rebases_onto_the_plaintext_file() {
    let mut doc = opened("r6-aes-256-user.pdf", "owner");
    doc.apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap();
    assert!(doc.has_unsaved_changes() && doc.removes_encryption());
    doc.save_and_rebase(Vec::new(), &SaveOptions::new()).unwrap();
    assert!(!doc.is_encrypted() && !doc.removes_encryption() && !doc.has_unsaved_changes());
    set_title(&mut doc, "Again");
    let report = doc.save(&mut Vec::new(), &SaveOptions::new()).unwrap();
    assert_eq!((report.mode(), report.encrypted()), (SaveMode::Incremental, false));
}

#[test]
fn the_op_is_a_barrier_that_requires_a_rewrite_in_class_document() {
    let op = Op::from(RemoveEncryption::new());
    assert_eq!((op.requires_rewrite(), op.class()), (true, ModificationClass::Document));
    let mut doc = opened("r6-aes-256-user.pdf", "owner");
    doc.apply_all(Origin::Local, [op]).unwrap();
    assert_eq!(doc.history().undo_len(), 0, "undo does not reach it");
    let err = doc
        .save(&mut Vec::new(), &SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap_err();
    assert_eq!(err.code(), "requires-rewrite");
    let plan = SavePlanner::new(&doc).unwrap().plan(&SaveOptions::new()).unwrap();
    assert!(
        plan.removes_encryption()
            && plan
                .constraint()
                .rewrite_reasons
                .contains(&RewriteReason::EncryptedBase)
    );
}

#[test]
fn cancelling_leaves_the_next_save_byte_identical() {
    let source = fixture("encrypted/r6-aes-256-user.pdf");
    let mut doc = opened("r6-aes-256-user.pdf", "owner");
    doc.apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap();
    doc.cancel_encryption().unwrap();
    assert!(!doc.removes_encryption() && !doc.has_unsaved_changes() && !doc.is_dirty());
    let mut out = Vec::new();
    doc.save(&mut out, &SaveOptions::new()).unwrap();
    assert_eq!(out, source);
}

#[test]
fn a_failed_transaction_leaves_nothing_pending() {
    let mut doc = opened("r6-aes-256-user.pdf", "owner");
    let result = doc.transact(Origin::Local, |tx| {
        tx.apply(RemoveEncryption::new())?;
        tx.apply(SetEncryption::new("", ""))?;
        Ok(())
    });
    assert!(result.is_err() && !doc.removes_encryption() && !doc.has_unsaved_changes());
}

#[test]
fn the_last_request_wins() {
    let file = "r6-aes-256-user.pdf";
    let set = || Op::from(SetEncryption::new(password(file, "user"), password(file, "owner")));
    let mut doc = opened(file, "owner");
    doc.apply_all(Origin::Local, [set(), Op::from(RemoveEncryption::new())])
        .unwrap();
    assert!(doc.removes_encryption() && doc.pending_encryption().is_none());
    doc.apply_all(Origin::Local, [set()]).unwrap();
    assert!(!doc.removes_encryption() && doc.pending_encryption().is_some());
    let mut out = Vec::new();
    let report = doc
        .save(&mut out, &SaveOptions::new().with_entropy_seed(runtime_seed()))
        .unwrap();
    assert!(report.encrypted() && contains(&out, b"/Encrypt"));
}

/// Every signed fixture: no certification (an approval), `DocMDP` P1, P2 and P3, a field lock,
/// a usage-rights signature, two signatures and a document timestamp.
const SIGNED: [&str; 9] = [
    "signed/approval.pdf",
    "signed/certified-p1.pdf",
    "signed/certified-p2.pdf",
    "signed/certified-p3.pdf",
    "signed/form-locked-exclude.pdf",
    "signed/locked.pdf",
    "signed/usage-rights.pdf",
    "signed/two-signatures.pdf",
    "signed/timestamp.pdf",
];

#[test]
fn would_violate_is_a_conflict_on_every_signed_fixture() {
    let op = Op::from(RemoveEncryption::new());
    for path in SIGNED.into_iter().chain(["signed/signed-encrypted.pdf"]) {
        let doc = open(path, "");
        let planner = SavePlanner::new(&doc).unwrap();
        let signatures = planner.constraint().signatures.len();
        let violations = planner.would_violate(&op);
        let signed_bytes = violations
            .iter()
            .filter(|v| v.restriction == Restriction::SignedBytes)
            .count();
        assert!(
            signatures > 0 && signed_bytes == signatures,
            "{path}: one SignedBytes per signature"
        );
        let mut constraint = planner.constraint().clone();
        constraint.violations.extend(violations);
        constraint.rewrite_reasons.push(RewriteReason::OpRequiresRewrite);
        assert_eq!(constraint.kind(), ConstraintKind::Conflict, "{path}");
    }
}

#[test]
fn an_unsigned_file_has_nothing_to_violate() {
    let doc = opened("r6-aes-256-user.pdf", "owner");
    let planner = SavePlanner::new(&doc).unwrap();
    assert_eq!(planner.would_violate(&Op::from(RemoveEncryption::new())), Vec::new());
}

#[test]
fn a_signed_and_encrypted_file_refuses_until_the_signatures_may_go() {
    let mut doc = open("signed/signed-encrypted.pdf", "");
    assert!(doc.cos().may_change_security(), "empty user password, every permission");
    doc.apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap();
    let mut out = Vec::new();
    let err = doc.save(&mut out, &SaveOptions::new()).unwrap_err();
    assert_eq!((err.code(), out.len()), ("would-invalidate-signatures", 0));
    let report = doc
        .save(&mut out, &SaveOptions::new().with_invalidate_signatures(true))
        .unwrap();
    assert_eq!((report.encryption_removed(), report.invalidated().len()), (true, 1));
    assert!(!contains(&out, b"/Encrypt") && count(&out, b"startxref") == 1);
}
