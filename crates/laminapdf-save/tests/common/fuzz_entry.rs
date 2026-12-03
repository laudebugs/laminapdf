//! The save fuzz targets' entry points (ADR 0018 tier 9; todo B3c), one function per target.
//! `fuzz/fuzz_targets/{ops_json,save_roundtrip,copy_pages,sanitise}.rs` call these through `fuzz/src/lib.rs`,
//! which includes this file, and `tests/regressions.rs` replays every saved crash input
//! (`fixtures/regressions/<target>/`) through the same function.
#![allow(
    deprecated,
    reason = "SetInfo is these tests' simplest edit; it stays supported, so they keep exercising it"
)]

use laminapdf_cos::OpenOptions;
use laminapdf_model::Rotation;
use laminapdf_ops::{Document, InfoPatch, Op, OpLog, Origin, RotatePage, Sanitise, SetInfo};
use laminapdf_save::{Renumber, Save, SaveMode, SaveOptions, XrefKind};

/// A fuzz target's entry point.
pub type Entry = fn(&[u8]);

/// The targets, by name.
pub const TARGETS: [(&str, Entry); 4] = [
    ("ops_json", ops_json),
    ("save_roundtrip", save_roundtrip),
    ("copy_pages", copy_pages),
    ("sanitise", sanitise),
];

/// The file `copy_pages` copies into besides an empty one: pages, an outline and destinations.
const COPY_TARGETS: [&[u8]; 1] = [include_bytes!("../../../../fixtures/corpus/outline.pdf")];

/// At most this many pages of a fuzzed source are copied.
const COPY_PAGES: usize = 8;

/// The files `ops_json` applies its op log to: the pages and Info the samples in
/// `fixtures/ops/v1/` name (`p3.0` in `hello.pdf` and `blank-page.pdf`, `p4.0` in `outline.pdf`),
/// and the fields `delete-field.json` names (`f12.0` in `nested-names.pdf`).
const OPS_FIXTURES: [&[u8]; 4] = [
    include_bytes!("../../../../fixtures/corpus/hello.pdf"),
    include_bytes!("../../../../fixtures/corpus/outline.pdf"),
    include_bytes!("../../../../fixtures/forms/blank-page.pdf"),
    include_bytes!("../../../../fixtures/forms/nested-names.pdf"),
];

/// The control bytes `save_roundtrip` reads before the PDF (see [`save_roundtrip`]).
pub const SAVE_CONTROL_LEN: usize = 8;

/// The control bytes every `save_roundtrip` seed starts with: `Auto`, then a rotation, a
/// title, an undo, a redo and three more rotations. Must match `SAVE_SEED_CONTROL` in
/// `tools/xtask/src/harness.rs`.
pub const SAVE_SEED_CONTROL: [u8; SAVE_CONTROL_LEN] = [0, 0x14, 0x41, 0x02, 0x03, 0x24, 0x34, 0x04];

/// Reads `data` as an op log (`{ "v": 1, "ops": [ … ] }`) or a single op (wrapped in a log)
/// and applies it to each fixture: as one transaction, then saved (`Auto`, which must succeed:
/// the fixtures are neither signed, encrypted nor repaired) and reopened; and op by op, all
/// undone (the undo depth covers every op), after which a save must write the fixture's bytes
/// unchanged.
///
/// # Panics
/// When a save of an applied log fails or does not reopen, or undoing every op leaves
/// something to save.
pub fn ops_json(data: &[u8]) {
    let Some(log) = op_log(data) else {
        return;
    };
    for base in OPS_FIXTURES {
        let mut doc = open(base);
        if doc.apply_all(Origin::Local, log.ops().iter().cloned()).is_ok() {
            // A password is never in a log, so a protected save can't be replayed: this save
            // writes the rest of the log as it is.
            doc.cancel_encryption()
                .unwrap_or_else(|e| panic!("cancelling a pending encryption: {e}"));
            let mut out = Vec::new();
            doc.save(&mut out, &SaveOptions::new())
                .unwrap_or_else(|e| panic!("saving an applied op log: {e}"));
            assert!(
                laminapdf_cos::Document::open(out, OpenOptions::default()).is_ok(),
                "a saved file does not reopen"
            );
        }
        let mut doc = open(base);
        doc.set_undo_depth(log.ops().len().max(1));
        let applied = log
            .ops()
            .iter()
            .filter(|op| doc.apply_all(Origin::Local, [(*op).clone()]).is_ok())
            .count();
        for _ in 0..applied {
            let _ = doc.undo();
        }
        // Protection, and the rewrite a sanitise that found nothing asks for, are barriers, which
        // undo doesn't reach: a person cancels them before saving.
        doc.cancel_encryption()
            .unwrap_or_else(|e| panic!("cancelling a pending encryption: {e}"));
        // The sanitising ops are the ones that need a rewrite besides the protection changes;
        // read so, a build without `content-edit`, and so without `StripHiddenContent`, reads
        // them the same.
        let sanitising = log
            .ops()
            .iter()
            .any(|op| op.requires_rewrite() && !matches!(op, Op::SetEncryption(_) | Op::RemoveEncryption(_)));
        assert!(
            doc.rewrite_requested().is_none() || sanitising,
            "a rewrite was requested by a log without a sanitising op"
        );
        doc.cancel_rewrite()
            .unwrap_or_else(|e| panic!("cancelling a pending rewrite: {e}"));
        let mut out = Vec::new();
        doc.save(&mut out, &SaveOptions::new().with_mode(SaveMode::Incremental))
            .unwrap_or_else(|e| panic!("saving after undoing everything: {e}"));
        assert!(out == base, "undoing every op left something to save");
    }
}

/// Opens the PDF after the first [`SAVE_CONTROL_LEN`] bytes, applies the ops the control
/// bytes name, saves, and checks that the output reopens (and that the document rebases onto
/// it).
///
/// Control byte 0: bits 0–1 the mode (`Auto`, `Incremental`, `FullRewrite`, `Auto`), bit 2
/// `invalidate_signatures`, bit 3 `remove_encryption`, bit 4 classic xref, bit 5 compact
/// numbering. Bytes 1–7, one step each, by the low two bits: 0 rotates page `(b >> 4)` (modulo
/// the page count) by `(b >> 2) & 3` quarter turns, 1 sets the title to `b` as a number, 2
/// undoes, 3 redoes.
///
/// # Panics
/// When a saved file does not reopen, or the rebase after a full rewrite fails.
pub fn save_roundtrip(data: &[u8]) {
    let Some((control, pdf)) = data.split_first_chunk::<SAVE_CONTROL_LEN>() else {
        return;
    };
    let Ok(mut doc) = Document::open(pdf.to_vec(), OpenOptions::default()) else {
        return;
    };
    let [flags, steps @ ..] = *control;
    for step in steps {
        let _ = match step & 3 {
            0 => rotate(&mut doc, usize::from(step >> 4), step >> 2),
            1 => doc
                .apply_all(
                    Origin::Local,
                    [SetInfo::patch(InfoPatch::new().title(Some(&step.to_string()))).into()],
                )
                .map(drop),
            2 => doc.undo().map(drop),
            _ => doc.redo().map(drop),
        };
    }
    let mode = match flags & 3 {
        1 => SaveMode::Incremental,
        2 => SaveMode::FullRewrite,
        _ => SaveMode::Auto,
    };
    let options = SaveOptions::new()
        .with_mode(mode)
        .with_invalidate_signatures(flags & 4 != 0)
        .with_remove_encryption(flags & 8 != 0)
        .with_xref(if flags & 16 == 0 {
            XrefKind::Stream
        } else {
            XrefKind::Classic
        })
        .with_renumber(if flags & 32 == 0 {
            Renumber::Keep
        } else {
            Renumber::Compact
        });
    let mut out = Vec::new();
    if doc.save(&mut out, &options).is_err() {
        return;
    }
    assert!(
        laminapdf_cos::Document::open(out.clone(), OpenOptions::default()).is_ok(),
        "a saved file does not reopen"
    );
    if doc.save_state() == laminapdf_ops::SaveState::SavedNotRebased {
        doc.rebase(out)
            .unwrap_or_else(|e| panic!("rebasing onto the saved file: {e}"));
    }
}

/// Reads `data` as a PDF, sanitises every category and saves it. What comes out must reopen
/// as one revision, and the disclosure scan (what `laminapdf reveal` reads) must find nothing
/// removed left in it: no orphaned object, metadata, attachment, active content or comment. A
/// file the sanitiser or the save refuses is left alone.
///
/// # Panics
/// When a sanitised file doesn't reopen, or still holds something the sanitise removes.
pub fn sanitise(data: &[u8]) {
    sanitised(data);
}

/// [`sanitise`], saying whether the file was sanitised, saved and checked, so a test over
/// files that must be can tell that they were.
///
/// # Panics
/// As [`sanitise`].
pub fn sanitised(data: &[u8]) -> bool {
    let Ok(mut doc) = Document::open(data.to_vec(), OpenOptions::default()) else {
        return false;
    };
    if doc.apply_all(Origin::Local, [Op::from(Sanitise::all())]).is_err() {
        return false;
    }
    let options = SaveOptions::new().with_invalidate_signatures(true);
    let mut out = Vec::new();
    if doc.save(&mut out, &options).is_err() {
        return false;
    }
    let saved = laminapdf_model::Document::open(out, OpenOptions::default())
        .unwrap_or_else(|e| panic!("a sanitised file does not reopen: {e}"));
    assert_eq!(saved.cos().revisions(), 1, "a sanitised file has one revision");
    // The sanitise scanned the document it saved, so the scan reads what it wrote.
    let found = saved
        .disclosure()
        .unwrap_or_else(|e| panic!("a sanitised file can't be scanned: {e}"));
    assert_eq!(found.unreferenced, Vec::<u32>::new(), "objects nothing references");
    assert!(!saved.trailer().contains_key("Info") && found.xmp.is_none(), "metadata");
    assert_eq!(
        (&found.metadata_streams, &found.piece_info, &found.thumbnails),
        (&Vec::new(), &Vec::new(), &Vec::new()),
        "metadata"
    );
    assert!(found.attachments.is_empty(), "attachments: {:?}", found.attachments);
    assert!(
        !found.xfa
            && found.active_holders.is_empty()
            && !found.actions.iter().any(laminapdf_model::Action::is_active_content),
        "active content: {:?} {:?}",
        found.active_holders,
        found.actions
    );
    let comments: Vec<_> = found
        .annotations
        .iter()
        .filter(|a| !a.is_plain() && a.subtype != "Redact")
        .collect();
    assert!(comments.is_empty(), "comments: {comments:?}");
    true
}

/// `data` as an op log, or as one op wrapped in a log.
pub fn op_log(data: &[u8]) -> Option<OpLog> {
    let json = std::str::from_utf8(data).ok()?;
    OpLog::from_json(json)
        .ok()
        .or_else(|| serde_json::from_str::<Op>(json).ok().map(|op| OpLog::new(vec![op])))
}

/// A fixture opened for editing, drawing annotations' appearances as the façade does, so a
/// fuzzed `addAnnot` applies (E4 plan §2.2).
fn open(bytes: &[u8]) -> Document {
    Document::open(bytes.to_vec(), OpenOptions::default())
        .unwrap_or_else(|e| panic!("fixture: {e}"))
        .with_appearances(laminapdf_build::AnnotationAppearances)
}

fn rotate(doc: &mut Document, index: usize, quarters: u8) -> laminapdf_ops::Result<()> {
    let pages = doc.pages()?;
    let Some(page) = pages.get(index % pages.len().max(1)).map(|p| p.id().clone()) else {
        return Ok(());
    };
    let rotation = match quarters & 3 {
        0 => Rotation::None,
        1 => Rotation::Clockwise90,
        2 => Rotation::Half,
        _ => Rotation::Clockwise270,
    };
    doc.apply_all(Origin::Local, [RotatePage::new(page, rotation).into()])
        .map(drop)
}

/// Reads `data` as a PDF and copies its first pages (at most [`COPY_PAGES`]) with
/// `ObjectCopier` into an empty document and into `outline.pdf` (todo E2p). A copy that fails
/// must leave the target unchanged; one that succeeds must save (a full rewrite) into a file
/// that reopens without repair and has the pages added.
///
/// # Panics
/// When a failed copy changed the target, or a copy doesn't save or reopen as described.
pub fn copy_pages(data: &[u8]) {
    let Ok(source) = laminapdf_model::Document::open(data.to_vec(), OpenOptions::default()) else {
        return;
    };
    let Ok(pages) = source.pages() else {
        return;
    };
    let chosen: Vec<&laminapdf_cos::Page> = pages.iter().take(COPY_PAGES).map(|p| p.cos()).collect();
    let empty = super::copy::empty_file();
    for base in std::iter::once(&empty[..]).chain(COPY_TARGETS) {
        let mut target = laminapdf_cos::Document::open(base.to_vec(), OpenOptions::default()).unwrap();
        let before = target.page_count().unwrap();
        if super::copy::copy_pages_into(&mut target, &source, &chosen).is_err() {
            assert!(!target.is_dirty(), "a failed copy changed the target");
            continue;
        }
        let mut doc = Document::from(laminapdf_model::Document::from(target));
        let mut out = Vec::new();
        doc.save(&mut out, &SaveOptions::new())
            .unwrap_or_else(|e| panic!("saving copied pages: {e}"));
        let reopened = laminapdf_cos::Document::open(out, OpenOptions::default())
            .unwrap_or_else(|e| panic!("a saved copy does not reopen: {e}"));
        assert!(!reopened.was_repaired(), "a saved copy needed repair");
        assert_eq!(reopened.page_count().unwrap(), before + chosen.len());
    }
}
