//! A document's edits, as the web reader's document worker makes them (E1 plan §6).
//!
//! PDFium draws the pages from the bytes it opened, so an edit to Lamina PDF's model reaches the
//! screen as bytes: after a call that touched pages or moved them, the model writes every edit
//! since the file was opened as one revision appended to it (`save_copy`, which leaves the model
//! unsaved), and PDFium opens the file with it. The new render document replaces the old one only
//! once it is open, so a failure leaves the pages drawn as they were, and the call is taken back
//! out of the model. The worker runs one job at a time, so no tile renders while they swap.
//!
//! The history (labels, times, the saved point) is the webview's: it names steps, the engine only
//! does them.

use std::collections::BTreeSet;
use std::sync::Arc;

use laminapdf::{IncrementalOutput, PageId, SaveMode, SaveOptions, UndoOutcome};
use laminapdf_desktop_protocol::{
    EditCall, EditReport, EditedPage, EngineLimits, FailureKind, HistoryWay, Password, Reversal,
};
use laminapdf_render::{ByteSource, RenderBackend, RenderOpenOptions, SourceError};

use crate::limits;
use crate::worker::Opened;

/// A failed call: the protocol's kind and the error's code.
pub(crate) type Refused = (FailureKind, String);

/// The failure of a call made on a document that diverged, and of the take-back that made it so.
fn diverged() -> Refused {
    (FailureKind::EditDiverged, "diverged".to_owned())
}

/// Checks `password` as the permissions password, which lifts the file's limits; how the
/// document is protected after.
fn authenticate(opened: &mut Opened, password: &Password) -> Result<EditReport, Refused> {
    let secret = laminapdf::Secret::new(password.expose());
    opened
        .lamina
        .authenticate_owner(&secret)
        .map_err(|e| refused(e.code()))?;
    report(opened, Done::security(opened))
}

/// Applies, undoes or redoes `call` on `opened`, and draws its pages from the edited file from
/// now on.
///
/// # Errors
/// The op's, undo's or redo's code (the document is unchanged); a save or reopen error, after the
/// call is taken back ([`FailureKind::RenderFailed`]); [`FailureKind::EditDiverged`] when taking
/// it back failed too, and for every call after.
pub(crate) fn run(
    opened: &mut Opened,
    backend: Option<&dyn RenderBackend>,
    limits: &EngineLimits,
    call: EditCall,
) -> Result<EditReport, Refused> {
    if opened.diverged {
        return Err(diverged());
    }
    let before = page_ids(opened)?;
    let (way, done) = match call {
        EditCall::PreviewSanitise { categories } => {
            let categories: Vec<laminapdf::SanitiseCategory> =
                serde_json::from_str(&categories).map_err(|_| refused("invalid-argument"))?;
            let found = opened
                .lamina
                .preview_sanitise(&categories)
                .map_err(|e| refused(e.code()))?;
            return report(
                opened,
                Done {
                    sanitised: Some(json(&found)?),
                    ..Done::nothing()
                },
            );
        }
        EditCall::CancelRewrite => {
            opened.lamina.cancel_rewrite().map_err(|e| refused(e.code()))?;
            return report(opened, Done::nothing());
        }
        moved @ (EditCall::CancelEncryption | EditCall::RedoProtection) => {
            let undo = matches!(moved, EditCall::CancelEncryption);
            opened.protections.moved(&mut opened.lamina, undo).map_err(refused)?;
            return report(opened, Done::nothing());
        }
        EditCall::AuthenticateOwner { password } => return authenticate(opened, &password),
        EditCall::Walk { way, steps } => return walk(opened, backend, limits, way, steps, &before),
        EditCall::Security => return report(opened, Done::security(opened)),
        EditCall::Apply { log } => {
            // Read once, and refused when the engine can't read it: every guard below reads the same ops.
            let heads = crate::security::read_log(&log).map_err(refused)?;
            crate::security::permitted(&opened.lamina, &heads).map_err(refused)?;
            crate::security::alone(&heads).map_err(refused)?;
            opened.protections.admits(&heads).map_err(refused)?;
            let edited = opened.lamina.apply_log(&log).map_err(|e| refused(e.code()))?;
            crate::security::keep_keys(opened, &heads);
            opened.protections.applied(&log, &heads);
            let sanitised = edited.sanitised.as_ref().map(json).transpose()?;
            if !edited.changed {
                return report(
                    opened,
                    Done {
                        sanitised,
                        ..Done::nothing()
                    },
                );
            }
            (
                Way::Undo,
                Done {
                    changed: true,
                    reversal: None,
                    touched: edited.touched_pages,
                    page_order: edited.page_order,
                    created_outline_items: edited.created_outline_items.iter().map(ToString::to_string).collect(),
                    created_annotations: edited.created_annotations.iter().map(ToString::to_string).collect(),
                    outline_repaired: edited.outline_repaired,
                    sanitised,
                    security: None,
                    walked: Vec::new(),
                },
            )
        }
        EditCall::Undo | EditCall::Redo => {
            let undo = call == EditCall::Undo;
            let way = if undo { HistoryWay::Undo } else { HistoryWay::Redo };
            let Some(reverted) = revert(opened, way).map_err(|e| refused(e.code()))? else {
                return report(opened, Done::nothing());
            };
            let reversal = reversal_of(&reverted.outcome);
            let done = Done {
                reversal: Some(reversal),
                touched: reverted.touched_pages.into_iter().collect(),
                ..Done::nothing()
            };
            // A skipped undo or redo changed nothing, so there is nothing to draw again.
            if reversal == Reversal::Skipped {
                return report(opened, done);
            }
            (if undo { Way::Redo } else { Way::Undo }, Done { changed: true, ..done })
        }
    };
    let moved = page_ids(opened)? != before;
    if (moved || !done.touched.is_empty())
        && let Err(failure) = redraw(opened, backend, limits)
    {
        take_back(opened, way)?;
        return Err(failure);
    }
    report(opened, done)
}

/// Undoes or redoes (`way`) `steps` transactions, then draws the pages once: a move through the
/// History tab costs one redraw, however many steps it crosses. `before` is the page order before.
///
/// A move that fails after a skipped one ends the walk there instead: the skipped move left the
/// model no entry to take back, so the report says how the moves before the failure went
/// (`walked` is shorter than `steps`), and the caller makes the next move alone, whose failure it
/// can take back step by step.
///
/// # Errors
/// As [`run`]'s. A move that fails, or the redraw after the last, takes back every move before it
/// (the pages were never drawn from the moved model, so only the model goes back). The redraw's
/// failure after a skipped move leaves the document diverged, as a failed take-back does.
fn walk(
    opened: &mut Opened,
    backend: Option<&dyn RenderBackend>,
    limits: &EngineLimits,
    way: HistoryWay,
    steps: u32,
    before: &[PageId],
) -> Result<EditReport, Refused> {
    let mut walked = Vec::new();
    let mut touched = BTreeSet::new();
    for _ in 0..steps {
        let failure = match revert(opened, way) {
            Ok(Some(reverted)) => {
                walked.push(reversal_of(&reverted.outcome));
                touched.extend(reverted.touched_pages);
                continue;
            }
            Ok(None) => refused("history-mismatch"),
            Err(e) => refused(e.code()),
        };
        if walked.contains(&Reversal::Skipped) {
            break;
        }
        return Err(walk_back(opened, way, &walked, failure));
    }
    let changed = walked.iter().any(|reversal| *reversal != Reversal::Skipped);
    let moved = page_ids(opened)? != before;
    if changed
        && (moved || !touched.is_empty())
        && let Err(failure) = redraw(opened, backend, limits)
    {
        return Err(walk_back(opened, way, &walked, failure));
    }
    let done = Done {
        changed,
        reversal: walked.last().copied(),
        touched: touched.into_iter().collect(),
        walked,
        ..Done::nothing()
    };
    report(opened, done)
}

/// Takes back the moves of a walk (`way`) that went as `walked` says, newest first, after
/// `failure`; the failure to answer with: `failure`, or a divergence.
fn walk_back(opened: &mut Opened, way: HistoryWay, walked: &[Reversal], failure: Refused) -> Refused {
    if walked.contains(&Reversal::Skipped) {
        opened.diverged = true;
        return diverged();
    }
    let back = match way {
        HistoryWay::Undo => Way::Redo,
        HistoryWay::Redo => Way::Undo,
    };
    for _ in walked {
        if let Err(divergence) = take_back(opened, back) {
            return divergence;
        }
    }
    failure
}

/// Undoes or redoes the next transaction; `None` when there is none.
fn revert(opened: &mut Opened, way: HistoryWay) -> laminapdf::Result<Option<laminapdf::Reverted>> {
    match way {
        HistoryWay::Undo => opened.lamina.undo(),
        HistoryWay::Redo => opened.lamina.redo(),
    }
}

/// How an undo or redo went, as the protocol says it.
const fn reversal_of(outcome: &UndoOutcome) -> Reversal {
    match outcome {
        UndoOutcome::Applied => Reversal::Applied,
        UndoOutcome::Partial { .. } => Reversal::Partial,
        _ => Reversal::Skipped,
    }
}

/// What a call did, before the pages after it are read.
struct Done {
    changed: bool,
    reversal: Option<Reversal>,
    touched: Vec<PageId>,
    page_order: Option<Vec<PageId>>,
    created_outline_items: Vec<String>,
    created_annotations: Vec<String>,
    outline_repaired: bool,
    /// What a sanitise removed or would remove, as JSON.
    sanitised: Option<String>,
    /// How the document is protected, as JSON, for a security call.
    security: Option<String>,
    /// How each move of a walk went.
    walked: Vec<Reversal>,
}

/// A sanitise's report as the SDK's `SanitiseReport` JSON.
fn json(report: &laminapdf::SanitiseReport) -> Result<String, Refused> {
    serde_json::to_string(report).map_err(|_| refused("invalid-argument"))
}

impl Done {
    /// A call that changed nothing.
    const fn nothing() -> Self {
        Self {
            changed: false,
            reversal: None,
            touched: Vec::new(),
            page_order: None,
            created_outline_items: Vec::new(),
            created_annotations: Vec::new(),
            outline_repaired: false,
            sanitised: None,
            security: None,
            walked: Vec::new(),
        }
    }

    /// A call that changed nothing and answers how `opened` is protected.
    fn security(opened: &Opened) -> Self {
        Self {
            security: Some(crate::security::security_json(opened)),
            ..Self::nothing()
        }
    }
}

/// Which call takes a call back out of the model.
#[derive(Clone, Copy)]
enum Way {
    Undo,
    Redo,
}

/// The report of `done`, with every page as it is now.
fn report(opened: &Opened, done: Done) -> Result<EditReport, Refused> {
    let pages = opened.lamina.page_infos().map_err(|e| refused(e.code()))?;
    Ok(EditReport {
        changed: done.changed,
        reversal: done.reversal,
        touched: done.touched.iter().map(ToString::to_string).collect(),
        page_order: done
            .page_order
            .map(|order| order.iter().map(ToString::to_string).collect()),
        pages: pages
            .iter()
            .map(|page| EditedPage {
                id: page.id.to_string(),
                size: crate::worker::dimensions(page),
            })
            .collect(),
        created_outline_items: done.created_outline_items,
        created_annotations: done.created_annotations,
        outline_repaired: done.outline_repaired,
        sanitised: done.sanitised,
        security: done.security,
        walked: done.walked,
    })
}

/// Every page's ID, in page order.
fn page_ids(opened: &Opened) -> Result<Vec<PageId>, Refused> {
    let pages = opened.lamina.page_infos().map_err(|e| refused(e.code()))?;
    Ok(pages.into_iter().map(|page| page.id).collect())
}

/// Writes the model's changes since the file was opened and swaps in a render document opened
/// from the file with them. The copy overrides signatures a change breaks: the pages must show
/// the edit, and only a save asks first.
fn redraw(opened: &mut Opened, backend: Option<&dyn RenderBackend>, limits: &EngineLimits) -> Result<(), Refused> {
    // Seeded: a protect waiting for the save draws its copy encrypted under the passwords it set.
    let options = crate::security::seeded(
        SaveOptions::new()
            .with_mode(SaveMode::Auto)
            .with_output(IncrementalOutput::AppendedOnly)
            .with_invalidate_signatures(true),
    );
    // A failure here is the redraw's, after the call changed the model: it is taken back.
    let saved = opened
        .lamina
        .save_copy(&options)
        .map_err(|e| (FailureKind::RenderFailed, e.code().to_owned()))?;
    // Without PDFium there is nothing to draw; the model still takes the edit.
    let Some(backend) = backend else { return Ok(()) };
    let source: Arc<dyn ByteSource> = if saved.report.mode() == SaveMode::FullRewrite {
        Arc::new(saved.bytes)
    } else {
        Arc::new(Appended {
            base: Arc::clone(&opened.source),
            tail: saved.bytes.into(),
        })
    };
    let options = RenderOpenOptions::new().with_limits(limits::render(limits));
    let render = crate::security::open_render(backend, &source, &options, &opened.keys)
        .map_err(|e| (FailureKind::RenderFailed, e.code().to_owned()))?;
    opened.render = Some(render);
    Ok(())
}

/// Takes back the call just made, with `way`; when that fails too, marks the document diverged.
fn take_back(opened: &mut Opened, way: Way) -> Result<(), Refused> {
    let reverted = match way {
        Way::Undo => opened.lamina.undo(),
        Way::Redo => opened.lamina.redo(),
    };
    // A partial outcome still restored what it could; only nothing at all leaves them apart.
    match reverted {
        Ok(Some(reverted)) if !matches!(reverted.outcome, UndoOutcome::Skipped { .. }) => Ok(()),
        _ => {
            opened.diverged = true;
            Err(diverged())
        }
    }
}

fn refused(code: &str) -> Refused {
    (FailureKind::EditRefused, code.to_owned())
}

/// The file followed by the revision an edit appended, read in place, never copied into one
/// buffer.
pub(crate) struct Appended {
    pub(crate) base: Arc<dyn ByteSource>,
    pub(crate) tail: Arc<[u8]>,
}

impl ByteSource for Appended {
    fn len(&self) -> u64 {
        self.base
            .len()
            .saturating_add(u64::try_from(<[u8]>::len(&self.tail)).unwrap_or(u64::MAX))
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, SourceError> {
        let base = self.base.len();
        if offset < base {
            let room = usize::try_from(base - offset).unwrap_or(usize::MAX);
            let n = buf.len().min(room);
            return self.base.read_at(offset, buf.get_mut(..n).unwrap_or_default());
        }
        let Some(tail) = usize::try_from(offset - base).ok().and_then(|at| self.tail.get(at..)) else {
            return Ok(0);
        };
        let n = tail.len().min(buf.len());
        if let (Some(dst), Some(src)) = (buf.get_mut(..n), tail.get(..n)) {
            dst.copy_from_slice(src);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use laminapdf_render::{
        CancelToken, RenderDocument, RenderError, RenderLimits, RenderPage, RenderRequest, TilePlan,
    };

    use super::*;

    /// A renderer that counts the documents it opens: one per redraw.
    #[derive(Default)]
    struct CountingBackend {
        opened: AtomicUsize,
    }

    impl RenderBackend for CountingBackend {
        fn name(&self) -> &'static str {
            "counting"
        }

        fn version(&self) -> &'static str {
            "0"
        }

        fn open(&self, _: Arc<dyn ByteSource>, _: &RenderOpenOptions) -> Result<Box<dyn RenderDocument>, RenderError> {
            self.opened.fetch_add(1, Ordering::Relaxed);
            Ok(Box::new(Unrendered(RenderLimits::default())))
        }
    }

    /// A document that draws nothing: the tests count opens only.
    struct Unrendered(RenderLimits);

    impl RenderDocument for Unrendered {
        fn page_count(&self) -> u32 {
            0
        }

        fn page(&self, _: u32) -> Result<RenderPage, RenderError> {
            Err(RenderError::Cancelled)
        }

        fn limits(&self) -> &RenderLimits {
            &self.0
        }

        fn render(&self, _: &RenderRequest, _: &mut [u8], _: &CancelToken) -> Result<TilePlan, RenderError> {
            Err(RenderError::Cancelled)
        }
    }

    /// How many quarter turns of the first page each document gets before it walks back.
    const TURNS: u32 = 20;

    /// A one-page document turned a quarter `TURNS` times, each turn one transaction.
    fn turned(backend: &CountingBackend) -> Opened {
        let mut opened = Opened::from_bytes(laminapdf_test_fixtures::fixture("corpus/fpdf2.pdf")).unwrap();
        let first = page_ids(&opened).unwrap()[0].to_string();
        for turn in 1..=TURNS {
            let log = format!(
                r#"{{"v":1,"ops":[{{"op":"rotatePage","args":{{"page":"{first}","rotate":{}}}}}]}}"#,
                turn % 4 * 90
            );
            run(
                &mut opened,
                Some(backend),
                &EngineLimits::default(),
                EditCall::Apply { log },
            )
            .unwrap();
        }
        opened
    }

    fn call(opened: &mut Opened, backend: &CountingBackend, call: EditCall) -> Result<EditReport, Refused> {
        run(opened, Some(backend), &EngineLimits::default(), call)
    }

    fn walk(way: HistoryWay, steps: u32) -> EditCall {
        EditCall::Walk { way, steps }
    }

    /// Every page's rotation: what the turns change.
    fn rotations(opened: &Opened) -> Vec<u16> {
        opened
            .lamina
            .page_infos()
            .unwrap()
            .iter()
            .map(|page| page.rotation)
            .collect()
    }

    #[test]
    fn a_walk_over_twenty_steps_should_redraw_once() {
        let backend = CountingBackend::default();
        let mut opened = turned(&backend);
        let before = backend.opened.load(Ordering::Relaxed);
        call(&mut opened, &backend, walk(HistoryWay::Undo, TURNS)).unwrap();
        assert_eq!(backend.opened.load(Ordering::Relaxed) - before, 1);
    }

    #[test]
    fn a_walk_should_leave_the_document_and_the_history_as_single_undos_would() {
        let backend = CountingBackend::default();
        let (mut walked, mut stepped) = (turned(&backend), turned(&backend));
        let report = call(&mut walked, &backend, walk(HistoryWay::Undo, TURNS)).unwrap();
        for _ in 0..TURNS {
            call(&mut stepped, &backend, EditCall::Undo).unwrap();
        }
        let undone = (rotations(&walked), rotations(&stepped));
        call(&mut walked, &backend, walk(HistoryWay::Redo, TURNS)).unwrap();
        for _ in 0..TURNS {
            call(&mut stepped, &backend, EditCall::Redo).unwrap();
        }
        assert_eq!(
            (report.walked.len(), undone.0, rotations(&walked)),
            (TURNS as usize, undone.1, rotations(&stepped))
        );
    }

    #[test]
    fn a_walk_past_the_history_should_be_taken_back_whole() {
        let backend = CountingBackend::default();
        let mut opened = turned(&backend);
        let before = rotations(&opened);
        let refused = call(&mut opened, &backend, walk(HistoryWay::Undo, TURNS + 1)).err();
        let after = rotations(&opened);
        let undone = call(&mut opened, &backend, EditCall::Undo).unwrap();
        assert_eq!(
            (refused, after, undone.reversal),
            (
                Some((FailureKind::EditRefused, "history-mismatch".to_owned())),
                before,
                Some(Reversal::Applied)
            )
        );
    }

    #[test]
    fn appended_should_read_across_the_join() {
        let joined = Appended {
            base: Arc::new(b"abc".to_vec()),
            tail: Arc::from(&b"de"[..]),
        };
        let mut buf = [0_u8; 4];
        let n = joined.read_at(1, &mut buf).unwrap_or_default();
        let m = joined.read_at(1 + n as u64, &mut buf[n..]).unwrap_or_default();
        assert_eq!((joined.len(), &buf[..n + m]), (5, &b"bcde"[..]));
    }
}
