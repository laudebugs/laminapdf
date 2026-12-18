//! An in-process fake engine for tests (feature `test-support`): two pipes and a thread that
//! speaks the protocol, and that can crash, hang or stay silent on cue.
//!
//! A document whose length is even is encrypted, with the password `secret`; every document has
//! 3 pages of 612 × 792 pt. Tiles answer with the size asked for, every pixel opaque grey; a tile of
//! page 2 waits until it is cancelled, as a slow render would. A file given to a document's edit
//! session (`AddBlob`) is named by a hash of its bytes and kept by that engine alone, so an
//! `attachFile` naming a file a restarted engine wasn't given is refused (`unknown-blob`), as the
//! real engine refuses it.

use std::io::{self, PipeReader, PipeWriter};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use super::{Process, Spawned, Spawner, lock};
use crate::{
    DocId, EditCall, EditReport, EditedPage, FailureKind, FromEngine, MAX_FRAME, PROTOCOL_VERSION, PageDimensions,
    Query, ReqId, Reversal, TileFormat, ToEngine, read_frame, write_frame,
};

/// How a fake engine behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Answers requests and beats.
    Healthy,
    /// Exits shortly after `Ready` (an engine that dies on its first document).
    CrashAfterReady,
    /// Sends a panic summary shortly after `Ready`, then exits, as a panicking engine does.
    PanicAfterReady,
    /// Answers `Hello`, then never beats or answers again.
    Silent,
    /// Exits as it says `Ready`.
    DieAtOnce,
    /// Exits when asked to open a document, so a test chooses when the crash comes.
    DieOnOpen,
    /// The first engine is healthy; later ones refuse every `OpenDocument` as invalid.
    RefuseReopen,
    /// The first engine is healthy; later ones exit when asked to open `DocId(1)`.
    DieReopeningFirst,
    /// The first engine is healthy; later ones refuse every password.
    RefuseUnlockLater,
}

/// The password of the fake's encrypted documents.
pub const PASSWORD: &str = "secret";

/// Whether engines that crash after `Ready` may begin to: shared by a spawner's clones.
type Gate = Arc<(Mutex<bool>, Condvar)>;

/// Starts fake engines in one [`Mode`] and counts them.
#[derive(Debug, Clone)]
pub struct FakeSpawner {
    mode: Mode,
    spawns: Arc<AtomicU32>,
    gate: Gate,
}

impl FakeSpawner {
    /// Fakes in `mode`.
    pub fn new(mode: Mode) -> Self {
        Self::with_gate(mode, true)
    }

    /// Fakes in `mode` whose crash after `Ready` ([`Mode::CrashAfterReady`],
    /// [`Mode::PanicAfterReady`]) waits for [`release`](Self::release), beating meanwhile so the
    /// watchdog leaves it alone. A test releases them once `Supervisor::start` has returned, so the
    /// first engine dies installed however slow the machine, and the crash is never the start's
    /// failure.
    pub fn held(mode: Mode) -> Self {
        Self::with_gate(mode, false)
    }

    fn with_gate(mode: Mode, open: bool) -> Self {
        Self {
            mode,
            spawns: Arc::new(AtomicU32::new(0)),
            gate: Arc::new((Mutex::new(open), Condvar::new())),
        }
    }

    /// Lets held engines crash, now and from then on.
    pub fn release(&self) {
        let (open, opened) = &*self.gate;
        *lock(open) = true;
        opened.notify_all();
    }

    /// How many engines it has started; shared by its clones.
    pub fn spawns(&self) -> u32 {
        self.spawns.load(Ordering::SeqCst)
    }
}

/// The fake's stdout, which `kill` closes: the supervisor then reads the end of the stream.
type SharedOut = Arc<Mutex<Option<PipeWriter>>>;

struct FakeProcess {
    pid: u32,
    out: SharedOut,
}

impl Process for FakeProcess {
    fn id(&self) -> u32 {
        self.pid
    }

    fn kill(&mut self) {
        lock(&self.out).take();
    }

    fn wait(&mut self) -> String {
        "killed".into()
    }
}

impl Spawner for FakeSpawner {
    fn spawn(&self) -> io::Result<Spawned> {
        let pid = 1000 + self.spawns.fetch_add(1, Ordering::SeqCst);
        let (stdin_r, stdin_w) = io::pipe()?;
        let (stdout_r, stdout_w) = io::pipe()?;
        let out: SharedOut = Arc::new(Mutex::new(Some(stdout_w)));
        let mode = self.mode;
        let engine_out = Arc::clone(&out);
        let gate = Arc::clone(&self.gate);
        thread::spawn(move || fake_engine(mode, pid, stdin_r, &engine_out, &gate));
        Ok(Spawned {
            stdin: Box::new(stdin_w),
            stdout: Box::new(stdout_r),
            process: Box::new(FakeProcess { pid, out }),
        })
    }
}

/// The page whose tiles wait for their `Cancel`.
pub const SLOW_PAGE: u32 = 2;

fn send(out: &SharedOut, msg: &FromEngine) -> bool {
    send_with(out, msg, &[])
}

fn send_with(out: &SharedOut, msg: &FromEngine, payload: &[u8]) -> bool {
    lock(out).as_mut().is_some_and(|w| write_frame(w, msg, payload).is_ok())
}

/// Waits until `gate` is open, beating every 20 ms as a healthy engine does, so the supervisor's
/// watchdog has no reason to kill a held engine however long the test holds it.
fn pass(gate: &Gate, out: &SharedOut) {
    let (open, opened) = &**gate;
    let mut is_open = lock(open);
    while !*is_open {
        send(out, &FromEngine::Heartbeat);
        is_open = opened
            .wait_timeout(is_open, Duration::from_millis(20))
            .map_or_else(|poisoned| poisoned.into_inner().0, |(guard, _)| guard);
    }
}

/// Speaks the protocol: `Ready`, then one answer per request.
fn fake_engine(mode: Mode, pid: u32, mut stdin: PipeReader, out: &SharedOut, gate: &Gate) {
    if !matches!(
        read_frame::<_, ToEngine>(&mut stdin, MAX_FRAME),
        Ok((ToEngine::Hello { .. }, _))
    ) {
        return;
    }
    send(
        out,
        &FromEngine::Ready {
            version: PROTOCOL_VERSION,
            pid,
            sandboxed: crate::complete_level(),
        },
    );
    match mode {
        Mode::DieAtOnce => {
            lock(out).take();
            return;
        }
        Mode::CrashAfterReady => {
            pass(gate, out);
            thread::sleep(Duration::from_millis(30));
            lock(out).take();
            return;
        }
        Mode::PanicAfterReady => {
            pass(gate, out);
            thread::sleep(Duration::from_millis(30));
            send(out, &FromEngine::Panic(Box::new(fake_panic())));
            lock(out).take();
            return;
        }
        Mode::Silent => {
            // Keep the pipes open without a word until the supervisor kills it.
            while read_frame::<_, ToEngine>(&mut stdin, MAX_FRAME).is_ok() {}
            return;
        }
        Mode::Healthy | Mode::DieOnOpen | Mode::RefuseReopen | Mode::DieReopeningFirst | Mode::RefuseUnlockLater => {}
    }
    // Later engines (pid past the first) misbehave in the reopen modes.
    let restarted = pid > 1000;
    let beats = Arc::clone(out);
    thread::spawn(move || {
        while send(&beats, &FromEngine::Heartbeat) {
            thread::sleep(Duration::from_millis(20));
        }
    });
    let mut state = FakeDocs::default();
    let mut slow: Vec<ReqId> = Vec::new();
    while let Ok((msg, payload)) = read_frame::<_, ToEngine>(&mut stdin, MAX_FRAME) {
        match &msg {
            ToEngine::RenderTile(tile) if !state.locked.contains(&tile.doc) => {
                if tile.page == SLOW_PAGE {
                    slow.push(tile.req);
                    continue;
                }
                let reply = FromEngine::Tile {
                    req: tile.req,
                    w: tile.w,
                    h: tile.h,
                    format: TileFormat::Rgba8,
                };
                let pixels = vec![128; tile.w as usize * tile.h as usize * 4];
                if !send_with(out, &reply, &pixels) {
                    return;
                }
                continue;
            }
            ToEngine::Cancel { req } if slow.contains(req) => {
                slow.retain(|r| r != req);
                let cancelled = FromEngine::Error {
                    req: Some(*req),
                    kind: FailureKind::Cancelled,
                    message: "cancelled".into(),
                };
                if !send(out, &cancelled) {
                    return;
                }
                continue;
            }
            _ => {}
        }
        if dies_on(mode, restarted, &msg) {
            lock(out).take();
            return;
        }
        if let Some(refused) = restarted.then(|| refusal(mode, &msg)).flatten() {
            if !send(out, &refused) {
                return;
            }
            continue;
        }
        let Some(reply) = answer(msg, &payload, &mut state) else {
            continue;
        };
        if !send(out, &reply) {
            return;
        }
    }
}

/// Whether an engine in `mode` exits when it reads `msg`; `restarted` when it isn't the first.
fn dies_on(mode: Mode, restarted: bool, msg: &ToEngine) -> bool {
    match (mode, msg) {
        (Mode::DieOnOpen, ToEngine::OpenDocument { .. }) => true,
        (Mode::DieReopeningFirst, ToEngine::OpenDocument { doc: DocId(1), .. }) => restarted,
        _ => false,
    }
}

/// What a later engine in a refusing mode answers `msg` with, if it refuses it.
fn refusal(mode: Mode, msg: &ToEngine) -> Option<FromEngine> {
    let (req, kind, message) = match (mode, msg) {
        (Mode::RefuseReopen, ToEngine::OpenDocument { req, .. }) => (req, FailureKind::Invalid, "invalid"),
        (Mode::RefuseUnlockLater, ToEngine::UnlockDocument { req, .. }) => {
            (req, FailureKind::WrongPassword, "wrong password")
        }
        _ => return None,
    };
    Some(FromEngine::Error {
        req: Some(*req),
        kind,
        message: message.into(),
    })
}

/// The fake's answer to an edit `call`: the document's pages, the first one touched.
fn edited(req: ReqId, doc: DocId, call: &EditCall) -> FromEngine {
    FromEngine::Edited {
        req,
        doc,
        report: Box::new(EditReport {
            changed: true,
            reversal: match call {
                EditCall::Undo | EditCall::Redo => Some(Reversal::Applied),
                _ => None,
            },
            touched: vec!["p1.0".into()],
            page_order: None,
            pages: fake_ids()
                .into_iter()
                .map(|id| EditedPage {
                    id,
                    size: PageDimensions {
                        width: 612.0,
                        height: 792.0,
                        rotate: 0,
                    },
                })
                .collect(),
            created_outline_items: Vec::new(),
            created_annotations: Vec::new(),
            outline_repaired: false,
            sanitised: None,
            security: None,
            walked: match call {
                EditCall::Walk { steps, .. } => vec![Reversal::Applied; usize::try_from(*steps).unwrap_or(0)],
                _ => Vec::new(),
            },
        }),
    }
}

/// The fake's answer to `msg`; `None` for messages without one.
/// What one fake engine knows of its documents.
#[derive(Default)]
struct FakeDocs {
    /// The encrypted documents not unlocked yet.
    locked: Vec<DocId>,
    /// The files given to each document's edit session, by their IDs.
    blobs: Vec<(DocId, String)>,
}

/// The fake's ID for a file of `bytes`: an FNV-1a hash, as 64 hex digits as the engine's are.
fn blob_id(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:064x}")
}

/// The first file an op of op log `log` names (its `args.file`) that `doc` wasn't given, if any.
fn unknown_file(log: &str, doc: DocId, blobs: &[(DocId, String)]) -> Option<String> {
    let log: serde_json::Value = serde_json::from_str(log).ok()?;
    log.get("ops")?
        .as_array()?
        .iter()
        .filter_map(|op| op.get("args")?.get("file")?.as_str())
        .find(|id| !blobs.iter().any(|(d, b)| *d == doc && b == id))
        .map(str::to_owned)
}

fn answer(msg: ToEngine, payload: &[u8], state: &mut FakeDocs) -> Option<FromEngine> {
    let FakeDocs { locked, blobs } = state;
    Some(match msg {
        ToEngine::OpenDocument { req, doc, len } if len % 2 == 0 => {
            locked.push(doc);
            FromEngine::Opened {
                req,
                doc,
                page_count: 0,
                encrypted: true,
                needs_password: true,
                repaired: false,
            }
        }
        ToEngine::OpenDocument { req, doc, .. } => FromEngine::Opened {
            req,
            doc,
            page_count: 3,
            encrypted: false,
            needs_password: false,
            repaired: false,
        },
        ToEngine::UnlockDocument { req, doc, password } if password.expose() == PASSWORD => {
            locked.retain(|d| *d != doc);
            FromEngine::Unlocked {
                req,
                doc,
                page_count: 3,
                repaired: false,
            }
        }
        ToEngine::UnlockDocument { req, .. } => FromEngine::Error {
            req: Some(req),
            kind: FailureKind::WrongPassword,
            message: "wrong-password".into(),
        },
        ToEngine::GetPageInfo { req, doc } if locked.contains(&doc) => FromEngine::NeedsPassword { req, doc },
        ToEngine::GetPageInfo { req, doc } => FromEngine::PageInfo {
            req,
            doc,
            sizes: vec![
                PageDimensions {
                    width: 612.0,
                    height: 792.0,
                    rotate: 0,
                };
                3
            ],
            ids: fake_ids(),
        },
        ToEngine::GetProperties { req, doc } if locked.contains(&doc) => FromEngine::NeedsPassword { req, doc },
        ToEngine::GetProperties { req, doc } => FromEngine::Properties {
            req,
            doc,
            json: r#"{"properties":{"pageCount":3},"metadata":{"authors":[]},"xmp":{"status":"absent"}}"#.into(),
        },
        ToEngine::Query { req, doc, .. } if locked.contains(&doc) => FromEngine::NeedsPassword { req, doc },
        ToEngine::Query { req, doc, query, .. } => FromEngine::Answer {
            req,
            doc,
            json: fake_answer(&query).into(),
        },
        ToEngine::AddSource { req, doc, .. } => added_source(req, doc, locked.contains(&doc)),
        ToEngine::AddBlob { req, doc } if locked.contains(&doc) => FromEngine::NeedsPassword { req, doc },
        ToEngine::AddBlob { req, doc } => {
            let blob = blob_id(payload);
            blobs.push((doc, blob.clone()));
            FromEngine::BlobAdded { req, doc, blob }
        }
        ToEngine::Edit { req, doc, .. } if locked.contains(&doc) => FromEngine::NeedsPassword { req, doc },
        ToEngine::Edit {
            req,
            doc,
            call: EditCall::Apply { ref log },
        } if unknown_file(log, doc, blobs).is_some() => FromEngine::Error {
            req: Some(req),
            kind: FailureKind::EditRefused,
            message: "unknown-blob".into(),
        },
        ToEngine::Edit { req, doc, call } => edited(req, doc, &call),
        ToEngine::RenderTile(tile) => FromEngine::NeedsPassword {
            req: tile.req,
            doc: tile.doc,
        },
        ToEngine::CloseDocument { doc } => {
            locked.retain(|d| *d != doc);
            blobs.retain(|(d, _)| *d != doc);
            return None;
        }
        _ => return None,
    })
}

/// The summary [`Mode::PanicAfterReady`] sends.
#[must_use]
pub fn fake_panic() -> crate::crash::PanicSummary {
    crate::crash::PanicSummary {
        message: "the fake engine panicked".into(),
        location: None,
        frames: Vec::new(),
    }
}

/// The answer to a source added to `doc`, which waits for its password when `locked`.
fn added_source(req: ReqId, doc: DocId, locked: bool) -> FromEngine {
    if locked {
        return FromEngine::NeedsPassword { req, doc };
    }
    FromEngine::SourceAdded {
        req,
        doc,
        source_id: "0".repeat(64),
        pages: fake_ids(),
    }
}

/// The fake's page IDs: three pages.
fn fake_ids() -> Vec<String> {
    (1..=3).map(|n| format!("p{n}.0")).collect()
}

/// The engine's answer to `query`: nothing signed, no labels, Letter pages.
const fn fake_answer(query: &Query) -> &'static str {
    match query {
        Query::WouldViolate { .. }
        | Query::LabelRanges
        | Query::Outline
        | Query::NamedDestinations
        | Query::Attachments
        | Query::AddedObjects { .. }
        | Query::ContentObjects { .. }
        | Query::TextRuns { .. } => "[]",
        Query::PageMarks => "[[]]",
        Query::Metadata => "{}",
        Query::Reflow => r#"{"available":true,"source":"tags","blocks":[]}"#,
        Query::PathDetails { .. } => r#"{"path":{"steps":[]},"lineWidth":1,"dash":[]}"#,
        Query::PlanEditText { .. } => {
            r#"{"page":"p1.0","ordinal":2,"start":0,"end":3,"fidelity":"exact","substitutions":[],"grewBy":0}"#
        }
        Query::NamedDestination { .. } => "null",
        Query::InitialView => concat!(
            r#"{"open":{"kind":"default"},"preferences":{"hideToolbar":false,"hideMenubar":false,"#,
            r#""hideWindowUi":false,"fitWindow":false,"centerWindow":false,"displayDocTitle":false}}"#
        ),
        Query::XmpPacket => r#"{"status":"absent"}"#,
        Query::PageText { .. } => r#"{"runs":[],"quads":[],"glyphText":"","glyphOffsets":[0]}"#,
        Query::AttachmentLimit => "268435456",
        Query::AttachmentChecksum { .. } => r#""absent""#,
        Query::PageBoxes { .. } => concat!(
            r#"{"media":[0,0,612,792],"crop":[0,0,612,792],"bleed":[0,0,612,792],"trim":[0,0,612,792],"#,
            r#""art":[0,0,612,792],"own":{"bleed":false,"trim":false,"art":false},"userUnit":1}"#
        ),
    }
}
