//! An R2–R4 file without a usable `/ID[0]` (#901, `docs/bugs/encrypted-save-without-id`): its
//! file key was derived from an empty `/ID[0]` (ISO 32000-1 Algorithm 2), so a save that keeps
//! the protection has to write that empty string, and the output opens with the same passwords.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use common::fixture;
use common::save::{facts, ids, set_title};
use laminapdf_cos::OpenOptions;
use laminapdf_ops::{Document, Op, Origin, SetEncryption};
use laminapdf_save::{Save, SaveMode, SaveOptions, XrefKind};

const FILES: [&str; 3] = ["r2-rc4-40-no-id.pdf", "r3-rc4-128-no-id.pdf", "r4-aes-128-no-id.pdf"];

const PASSWORDS: [&str; 2] = ["user-pw", "owner-pw"];

/// `/ID` entries that leave a reader with an empty `/ID[0]`, written into a trailer that has none.
const UNUSABLE: [&str; 4] = ["/ID [<> <>]", "/ID []", "/ID 5", "/ID [5 <00>]"];

fn options() -> [SaveOptions; 3] {
    let seeded = SaveOptions::new().with_entropy_seed([7; 32]);
    let full = seeded.with_mode(SaveMode::FullRewrite);
    [
        seeded.with_mode(SaveMode::Incremental),
        full.with_xref(XrefKind::Classic),
        full.with_xref(XrefKind::Stream),
    ]
}

fn source(file: &str) -> Vec<u8> {
    fixture(&format!("encrypted/{file}"))
}

/// The R4 fixture with `entry` added to its trailer, which follows the xref table, so no offset
/// moves.
fn with_trailer_entry(entry: &str) -> Vec<u8> {
    let mut bytes = source("r4-aes-128-no-id.pdf");
    let trailer = bytes.windows(11).rposition(|w| w == b"trailer\n<< ").unwrap();
    bytes.splice(trailer + 11..trailer + 11, format!("{entry} ").bytes());
    bytes
}

/// Every source: the three fixtures, then the R4 one with each unusable `/ID`.
fn sources() -> Vec<(String, Vec<u8>)> {
    let files = FILES.iter().map(|file| ((*file).to_owned(), source(file)));
    let shapes = UNUSABLE
        .iter()
        .map(|entry| ((*entry).to_owned(), with_trailer_entry(entry)));
    files.chain(shapes).collect()
}

fn open(bytes: Vec<u8>, password: &str) -> Document {
    Document::open(bytes, OpenOptions::default().with_password(password)).unwrap()
}

/// Asserts that `out` opens with both passwords, holds `title`, and has an empty `/ID[0]` and a
/// hashed `/ID[1]`.
fn assert_opens(out: &[u8], title: &str, case: &str) {
    for password in PASSWORDS {
        let reopened = laminapdf_model::Document::open(out.to_vec(), OpenOptions::default().with_password(password))
            .unwrap_or_else(|e| panic!("{case}, {password}: {e}"));
        let (first, second) = ids(&reopened);
        assert_eq!(
            (
                reopened.is_encrypted(),
                facts(&reopened).title.as_deref(),
                first,
                second.len()
            ),
            (true, Some(title), Vec::new(), 16),
            "{case}, {password}"
        );
    }
}

#[test]
fn a_save_that_keeps_the_protection_writes_a_file_its_passwords_open() {
    for (name, bytes) in sources() {
        for options in options() {
            let mut doc = open(bytes.clone(), "user-pw");
            set_title(&mut doc, "Changed");
            let mut out = Vec::new();
            doc.save(&mut out, &options).unwrap();
            assert_opens(&out, "Changed", &format!("{name}, {options:?}"));
        }
    }
}

#[test]
fn the_save_after_a_rebase_still_writes_a_file_its_passwords_open() {
    for (name, bytes) in sources() {
        for first in options() {
            for second in options() {
                let case = format!("{name}, {first:?} then {second:?}");
                let mut doc = open(bytes.clone(), "user-pw");
                set_title(&mut doc, "Changed");
                doc.save_and_rebase(Vec::new(), &first).unwrap();
                set_title(&mut doc, "Again");
                let mut out = Vec::new();
                doc.save(&mut out, &second).unwrap();
                assert_opens(&out, "Again", &case);
            }
        }
    }
}

/// `file` opened as its owner, who may remove or replace the protection.
fn owned(file: &str) -> Document {
    let mut doc = open(source(file), "owner-pw");
    doc.authenticate_owner(&laminapdf_ops::Secret::new("owner-pw")).unwrap();
    doc
}

/// Saves `doc` and asserts that the output, opened with `password`, has a derived `/ID`: two
/// equal 16-byte strings.
fn assert_derives_an_id(mut doc: Document, options: &SaveOptions, password: &str, file: &str) {
    let mut out = Vec::new();
    doc.save(&mut out, options).unwrap();
    let reopened = laminapdf_model::Document::open(out, OpenOptions::default().with_password(password)).unwrap();
    let (first, second) = ids(&reopened);
    assert_eq!((first.len(), first == second), (16, true), "{file}");
}

#[test]
fn removing_the_protection_derives_an_id() {
    for file in FILES {
        let mut doc = owned(file);
        set_title(&mut doc, "Changed");
        assert_derives_an_id(doc, &SaveOptions::new().with_remove_encryption(true), "", file);
    }
}

#[test]
fn a_new_handler_derives_an_id() {
    for file in FILES {
        let mut doc = owned(file);
        let protect = Op::from(SetEncryption::new("new-pw", "new-owner-pw"));
        doc.apply_all(Origin::Local, [protect]).unwrap();
        let seeded = SaveOptions::new().with_entropy_seed([7; 32]);
        assert_derives_an_id(doc, &seeded, "new-pw", file);
    }
}

/// A one-page file under a new R6 handler, with its `/ID` blanked.
fn r6_without_id() -> Vec<u8> {
    let mut doc = common::save::editable(&common::save::two_pages());
    let protect = Op::from(SetEncryption::new("new-pw", "new-owner-pw"));
    doc.apply_all(Origin::Local, [protect]).unwrap();
    let mut out = Vec::new();
    let classic = SaveOptions::new()
        .with_entropy_seed([7; 32])
        .with_xref(XrefKind::Classic);
    doc.save(&mut out, &classic).unwrap();
    let start = out.windows(4).rposition(|w| w == b"/ID ").unwrap();
    let end = start + out[start..].iter().position(|b| *b == b']').unwrap();
    out[start..=end].fill(b' ');
    out
}

/// R5 and R6 keys don't depend on `/ID`, so a save that keeps one still derives it.
#[test]
fn a_kept_r6_handler_derives_an_id() {
    for options in options() {
        let mut doc = open(r6_without_id(), "new-pw");
        set_title(&mut doc, "Changed");
        assert_derives_an_id(doc, &options, "new-pw", &format!("{options:?}"));
    }
}
