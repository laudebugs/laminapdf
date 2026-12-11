//! A copy only for drawing (`Save::draw_copy`): what a save copy with signatures overridden gives
//! PDFium to draw, without the signature scan and removal, the conformance warnings, the stamp or
//! the base's hash in `/ID[1]`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

mod common;

use std::collections::BTreeSet;

use common::save::{editable, set_title, tampered_and_repaired, two_pages};
use common::{fixture, open};
use laminapdf_cos::OpenOptions;
use laminapdf_model::PdfDate;
use laminapdf_ops::{Document, Op, Origin, RemoveEncryption, SaveState, SetEncryption};
use laminapdf_save::{ConstraintKind, IncrementalOutput, Save, SaveError, SaveMode, SaveOptions, SavePlanner};
use laminapdf_syntax::Object;

const AT: &str = "D:20261111120000Z";

/// The save copy (signatures overridden) and the drawing copy of `base` with its title changed.
fn both_copies(base: &[u8], options: &SaveOptions) -> ((SaveMode, Vec<u8>), (SaveMode, Vec<u8>)) {
    let copy = |draw: bool| {
        let mut doc = editable(base);
        set_title(&mut doc, "Drawn");
        let mut out = Vec::new();
        let report = if draw {
            doc.draw_copy(&mut out, options).unwrap()
        } else {
            doc.save_copy(&mut out, &options.with_invalidate_signatures(true))
                .unwrap()
        };
        (report.mode(), out)
    };
    (copy(false), copy(true))
}

/// The keys whose values differ between two versions of a dictionary or stream dictionary, or
/// `*` when the objects differ otherwise.
fn changed_keys(saved: &Object, drawn: &Object) -> BTreeSet<String> {
    let dict = |o: &Object| match o {
        Object::Dict(d) => Some(d.clone()),
        Object::Stream(s) => Some(s.dict.clone()),
        _ => None,
    };
    let data = |o: &Object| match o {
        Object::Stream(s) => Some(s.data.clone()),
        _ => None,
    };
    let (Some(a), Some(b)) = (dict(saved), dict(drawn)) else {
        return BTreeSet::from(["*".to_owned()]);
    };
    let mut keys: BTreeSet<String> = a
        .iter()
        .chain(b.iter())
        .map(|(k, _)| String::from_utf8_lossy(k.as_bytes()).into_owned())
        .filter(|k| a.get(k) != b.get(k))
        .collect();
    if data(saved) != data(drawn) {
        keys.insert("*".to_owned());
    }
    keys
}

/// Every key that differs between the save copy's objects and the drawing copy's, over the
/// objects both hold, with whether both hold the same object numbers. The trailer is left out:
/// only its `/ID[1]` differs ([`a_drawing_copy_keeps_the_files_id`]).
fn differences(saved: &[u8], drawn: &[u8]) -> (bool, BTreeSet<String>) {
    let (saved, drawn) = (open(saved).unwrap(), open(drawn).unwrap());
    let numbers = |d: &laminapdf_cos::Document| {
        d.object_numbers()
            .filter(|&n| {
                let object = d.object(n).unwrap();
                let xref = Object::name("XRef");
                !matches!(&*object, Object::Stream(s) if s.dict.get("Type") == Some(&xref))
            })
            .collect::<BTreeSet<u32>>()
    };
    let same_numbers = numbers(&saved) == numbers(&drawn);
    let keys = numbers(&saved)
        .into_iter()
        .flat_map(|n| changed_keys(&saved.object(n).unwrap(), &drawn.object(n).unwrap()))
        .collect();
    (same_numbers, keys)
}

/// What PDFium draws from `bytes`, in page order: each page's content streams and each of its
/// annotations' normal appearances, as written.
fn drawn_streams(bytes: &[u8]) -> Vec<Vec<u8>> {
    fn streams(doc: &laminapdf_cos::Document, object: &Object, out: &mut Vec<Vec<u8>>) {
        match &*doc.deref(object).unwrap() {
            Object::Stream(s) => out.push(s.data.clone()),
            Object::Array(items) => items.iter().for_each(|item| streams(doc, item, out)),
            _ => {}
        }
    }
    fn page(doc: &laminapdf_cos::Document, node: &Object, out: &mut Vec<Vec<u8>>) {
        let node = doc.deref(node).unwrap();
        let dict = node.as_dict().unwrap();
        if let Some(kids) = dict.get("Kids") {
            for kid in doc.deref(kids).unwrap().as_array().unwrap() {
                page(doc, kid, out);
            }
            return;
        }
        if let Some(contents) = dict.get("Contents") {
            streams(doc, contents, out);
        }
        let annots = dict
            .get("Annots")
            .map(|a| doc.deref(a).unwrap().as_array().unwrap().to_vec());
        for annot in annots.unwrap_or_default() {
            let annot = doc.deref(&annot).unwrap();
            let Some(appearance) = annot.as_dict().and_then(|a| a.get("AP")) else {
                continue;
            };
            if let Some(normal) = doc.deref(appearance).unwrap().as_dict().unwrap().get("N") {
                streams(doc, normal, out);
            }
        }
    }
    let doc = open(bytes).unwrap();
    let mut out = Vec::new();
    page(&doc, doc.catalog().unwrap().get("Pages").unwrap(), &mut out);
    out
}

/// The file's `/ID`, as its two strings' bytes.
fn id(bytes: &[u8]) -> Vec<Vec<u8>> {
    let doc = open(bytes).unwrap();
    let Some(Object::Array(id)) = doc.trailer().get("ID") else {
        panic!("no /ID")
    };
    id.iter()
        .map(|part| match part {
            Object::String(s) => s.bytes.clone(),
            other => panic!("/ID part {other:?}"),
        })
        .collect()
}

fn mod_date(bytes: &[u8]) -> Option<String> {
    editable(bytes)
        .info()
        .unwrap()
        .and_then(|i| i.mod_date().unwrap())
        .map(|d| d.raw)
}

#[test]
fn a_drawing_copy_of_an_unsigned_file_has_its_save_copys_objects() {
    let (saved, drawn) = both_copies(&fixture("corpus/hello.pdf"), &SaveOptions::new());
    let (same_numbers, keys) = differences(&saved.1, &drawn.1);
    assert_eq!(
        (saved.0, drawn.0, same_numbers, keys),
        (SaveMode::Incremental, SaveMode::Incremental, true, BTreeSet::new())
    );
}

#[test]
fn a_drawing_copy_keeps_the_files_id() {
    // `/ID[0]` stays, so an encrypted file's key is found; `/ID[1]` hashes the revision alone.
    let (saved, drawn) = both_copies(&two_pages(), &SaveOptions::new());
    let (saved, drawn) = (id(&saved.1), id(&drawn.1));
    assert_eq!((saved[0] == drawn[0], saved[1] == drawn[1]), (true, false));
}

#[test]
fn a_drawing_copy_of_a_repaired_file_is_its_full_rewrite() {
    // The file repairs to its older catalog, which is unsigned: nothing for a save to remove.
    let (saved, drawn) = both_copies(&tampered_and_repaired(), &SaveOptions::new());
    assert_eq!((saved.0, saved == drawn), (SaveMode::FullRewrite, true));
}

#[test]
fn a_drawing_copy_of_a_signed_file_differs_only_in_the_values_a_save_removes() {
    // Certified P1 allows no change: a save copy removes the signature's value and the
    // catalog's `/Perms` entry; the drawing copy leaves them, and PDFium draws neither.
    let (saved, drawn) = both_copies(&fixture("signed/certified-p1.pdf"), &SaveOptions::new());
    let (same_numbers, keys) = differences(&saved.1, &drawn.1);
    assert_eq!(
        (saved.0, drawn.0, same_numbers, keys),
        (
            SaveMode::Incremental,
            SaveMode::Incremental,
            true,
            BTreeSet::from(["Perms".to_owned(), "V".to_owned()])
        )
    );
}

#[test]
fn a_drawing_copy_has_no_stamp() {
    let options = SaveOptions::new().with_metadata_date(AT.parse::<PdfDate>().unwrap());
    let (saved, drawn) = both_copies(&fixture("corpus/hello.pdf"), &options);
    let before = mod_date(&fixture("corpus/hello.pdf"));
    assert_eq!((mod_date(&saved.1).as_deref(), mod_date(&drawn.1)), (Some(AT), before));
}

#[test]
fn a_drawing_copy_leaves_the_document_as_it_was() {
    // The save is still refused, the conflict still pending, the document still unsaved.
    let mut doc: Document = editable(&fixture("signed/certified-p1.pdf"));
    set_title(&mut doc, "Changed");
    doc.draw_copy(&mut Vec::new(), &SaveOptions::new()).unwrap();
    let kind = SavePlanner::new(&doc).unwrap().constraint().kind();
    let refused = doc.save_copy(&mut Vec::new(), &SaveOptions::new()).unwrap_err();
    assert_eq!(
        (
            kind,
            matches!(refused, SaveError::WouldInvalidateSignatures { .. }),
            doc.save_state(),
        ),
        (ConstraintKind::Conflict, true, SaveState::Dirty)
    );
}

#[test]
fn a_drawing_copy_of_an_encrypted_file_opens_with_its_password() {
    // The key of R2–R4 comes from `/ID[0]`, which a drawing copy keeps; files without an `/ID`
    // get the empty one their key was derived from.
    for (name, password) in [
        ("r2-rc4-40-empty.pdf", ""),
        ("r3-rc4-128-no-id.pdf", "user-pw"),
        ("r4-aes-128-empty.pdf", ""),
        ("r6-aes-256-empty.pdf", ""),
    ] {
        let base = fixture(&format!("encrypted/{name}"));
        let with_password = || OpenOptions::default().with_password(password);
        let mut doc = Document::open(base.clone(), with_password()).unwrap();
        set_title(&mut doc, "Drawn");
        let options = SaveOptions::new()
            .with_output(IncrementalOutput::AppendedOnly)
            .with_entropy_seed([7; 32]);
        let mut tail = Vec::new();
        doc.draw_copy(&mut tail, &options).unwrap();
        let drawn = laminapdf_model::Document::open([base, tail].concat(), with_password()).unwrap();
        let title = drawn.info().unwrap().and_then(|i| i.title().unwrap());
        assert_eq!(title.as_deref(), Some("Drawn"), "{name}");
    }
}

#[test]
fn a_rewritten_drawing_copy_of_a_signed_file_draws_what_its_save_copy_draws() {
    // A full rewrite moves every signed byte: a save copy removes every signature's value, the
    // drawing copy keeps them, and PDFium draws neither. The rewrite renumbers (the save copy
    // drops the signature dictionaries its removed values held), so the pages are compared by
    // the streams they draw, not by number.
    let options = SaveOptions::new().with_mode(SaveMode::FullRewrite);
    let (saved, drawn) = both_copies(&fixture("corpus/tampered.pdf"), &options);
    assert_eq!((saved.0, drawn.0), (SaveMode::FullRewrite, SaveMode::FullRewrite));
    let streams = drawn_streams(&drawn.1);
    assert_ne!(streams, Vec::<Vec<u8>>::new());
    assert_eq!(drawn_streams(&saved.1), streams);
}

#[test]
fn a_drawing_copy_of_a_pending_protection_opens_with_its_new_password() {
    let mut doc = editable(&fixture("corpus/hello.pdf"));
    doc.apply_all(Origin::Local, [Op::from(SetEncryption::new("open-pw", "owner-pw"))])
        .unwrap();
    let mut out = Vec::new();
    let options = SaveOptions::new().with_entropy_seed([7; 32]);
    let report = doc.draw_copy(&mut out, &options).unwrap();
    let drawn = laminapdf_model::Document::open(out, OpenOptions::default().with_password("open-pw")).unwrap();
    assert_eq!((report.mode(), drawn.is_encrypted()), (SaveMode::FullRewrite, true));
}

#[test]
fn a_drawing_copy_of_a_pending_removal_is_a_plaintext_rewrite() {
    let mut doc = Document::open(
        fixture("encrypted/r6-aes-256-empty.pdf"),
        OpenOptions::default().with_password("owner-pw"),
    )
    .unwrap();
    doc.apply_all(Origin::Local, [Op::from(RemoveEncryption::new())])
        .unwrap();
    let mut out = Vec::new();
    let report = doc.draw_copy(&mut out, &SaveOptions::new()).unwrap();
    let drawn = laminapdf_model::Document::open(out, OpenOptions::default()).unwrap();
    assert_eq!((report.mode(), drawn.is_encrypted()), (SaveMode::FullRewrite, false));
}
