//! Lamina PDF's desktop engine process (ADR 0008 §2): parses and renders untrusted PDFs for the
//! main process, which owns every file and never parses one.
//!
//! The engine reads frames from its stdin and writes them to its stdout
//! (`laminapdf-desktop-protocol`); it logs to stderr, never document content. Three threads:
//!
//! - **The router** ([`run`]'s caller) only decodes and routes frames. File bytes go straight to
//!   the read waiting for them, a cancel reaches the queue, and every other request goes to the
//!   worker. It never parses or renders: a parse waiting for bytes would otherwise wait for a frame
//!   only the router can deliver.
//! - **The worker** runs one job at a time: documents first, then visible tiles, then prefetched
//!   ones. It reads each document through a source whose reads become `ReadRange` requests.
//! - **The heartbeat** sends `Heartbeat` every second while the worker is idle or its job is
//!   younger than [`STALLED`]. A job that runs longer (a hostile file looping in the parser or
//!   PDFium) stops the beats, and the main process kills and restarts the engine.

mod content_data;
pub mod crash;
mod edit;
pub mod fonts;
mod limits;
mod merge;
mod navigation_data;
mod outbox;
mod print;
mod properties;
mod query;
mod queue;
mod remote;
mod save;
mod security;
#[cfg(feature = "selftest")]
pub mod selftest;
mod source;
mod worker;

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use laminapdf_desktop_protocol::{
    FailureKind, FromEngine, MAX_FRAME, PROTOCOL_VERSION, ProtocolError, SandboxLevel, ToEngine, read_frame,
};
use laminapdf_render::RenderBackend;

use crate::outbox::Outbox;
use crate::queue::{Cancelled, Job, Queue};
use crate::remote::Ranges;
use crate::worker::Worker;

/// How often the engine says it is alive.
pub const HEARTBEAT: Duration = Duration::from_secs(1);

/// How long one job may run before the engine stops beating: longer than a read may wait for the
/// main process (30 s), far longer than a page or a tile takes.
pub const STALLED: Duration = Duration::from_secs(45);

/// What the engine serves with, set up before it reads its first frame.
pub struct Setup {
    /// Renders tiles; without one, documents open and report their pages but every tile answers
    /// `RenderUnavailable`.
    pub backend: Option<Box<dyn RenderBackend>>,
    /// What the sandbox enforces, which `Ready` reports: the caller locks the engine down before it
    /// calls [`run`], so no request is read before.
    pub sandboxed: SandboxLevel,
    /// The system fonts PDFium asks for, filled by the main process's `Fonts` message.
    pub fonts: Arc<fonts::Fonts>,
}

/// Serves the main process on `input` and `output` until it sends `Shutdown` or closes the pipe.
///
/// # Errors
/// [`ProtocolError`] when the first message isn't a `Hello` of this version, a frame is malformed,
/// or the pipe fails: the main process then restarts the engine.
pub fn run<R: Read, W: Write + Send + 'static>(mut input: R, output: W, setup: Setup) -> Result<(), ProtocolError> {
    let Setup {
        backend,
        sandboxed,
        fonts,
    } = setup;
    let out = Outbox::new(Box::new(output));
    let limits = match read_frame(&mut input, MAX_FRAME)? {
        (ToEngine::Hello { version, limits }, _) if version == PROTOCOL_VERSION => limits,
        (ToEngine::Hello { version, .. }, _) => {
            report(&out, &format!("main process speaks protocol {version}"));
            return Err(ProtocolError::Version { found: version });
        }
        _ => {
            report(&out, "the first message was not Hello");
            return Err(ProtocolError::Malformed("the first message was not Hello"));
        }
    };
    out.send(
        &FromEngine::Ready {
            version: PROTOCOL_VERSION,
            pid: std::process::id(),
            sandboxed,
        },
        &[],
    )?;
    crash::connect(&out);

    let ranges = Ranges::new(out.clone());
    fonts.connect(Arc::clone(&ranges));
    let queue = Arc::new(Queue::default());
    let worker = {
        let (out, ranges, queue) = (out.clone(), Arc::clone(&ranges), Arc::clone(&queue));
        thread::Builder::new()
            .name("engine-worker".into())
            .spawn(move || Worker::new(out, ranges, backend, limits).run(&queue))?
    };
    let alive = Arc::new(AtomicBool::new(true));
    {
        let (out, alive, queue) = (out.clone(), Arc::clone(&alive), Arc::clone(&queue));
        thread::Builder::new().name("engine-heartbeat".into()).spawn(move || {
            while alive.load(Ordering::SeqCst) {
                thread::sleep(HEARTBEAT);
                if queue.running_since().is_some_and(|started| started.elapsed() > STALLED) {
                    // Silence: the main process restarts an engine whose worker is stuck.
                    continue;
                }
                if out.send(&FromEngine::Heartbeat, &[]).is_err() {
                    break;
                }
            }
        })?;
    }

    let result = route(&mut input, &out, &ranges, &queue, &fonts);
    alive.store(false, Ordering::SeqCst);
    ranges.close();
    queue.close();
    if worker.join().is_err() {
        log("the worker thread panicked");
    }
    result
}

/// The router's loop: decodes each frame and hands it on, until `Shutdown` or the pipe closes.
fn route<R: Read>(
    input: &mut R,
    out: &Outbox,
    ranges: &Ranges,
    queue: &Queue,
    fonts: &fonts::Fonts,
) -> Result<(), ProtocolError> {
    loop {
        let (msg, payload) = match read_frame(input, MAX_FRAME) {
            Ok(frame) => frame,
            Err(ProtocolError::Closed) => return Ok(()),
            Err(error) => {
                report(out, &format!("unreadable frame: {error}"));
                return Err(error);
            }
        };
        match msg {
            ToEngine::RangeData { req, .. } | ToEngine::FontData { req } => ranges.deliver(req, Ok(payload)),
            ToEngine::RangeFailed { req, message, .. } | ToEngine::FontFailed { req, message } => {
                ranges.deliver(req, Err(message));
            }
            ToEngine::Fonts { faces } => fonts.set_faces(faces),
            ToEngine::Cancel { req } => {
                if matches!(queue.cancel(req), Cancelled::Dequeued) {
                    out.send_or_log(
                        &FromEngine::Error {
                            req: Some(req),
                            kind: FailureKind::Cancelled,
                            message: "cancelled".into(),
                        },
                        &[],
                    );
                }
            }
            ToEngine::Shutdown => return Ok(()),
            ToEngine::Hello { .. } => report(out, "Hello sent twice"),
            ToEngine::OpenDocument { req, doc, len } => queue.push(Job::Open { req, doc, len }),
            ToEngine::UnlockDocument { req, doc, password } => queue.push(Job::Unlock { req, doc, password }),
            ToEngine::GetPageInfo { req, doc } => queue.push(Job::PageInfo { req, doc }),
            ToEngine::GetProperties { req, doc } => queue.push(Job::Properties { req, doc }),
            ToEngine::Query {
                req,
                doc,
                query,
                urgent,
            } => queue.push(Job::Query {
                req,
                doc,
                query,
                urgent,
            }),
            ToEngine::AddSource {
                req,
                doc,
                source,
                password,
            } => queue.push(Job::AddSource {
                req,
                doc,
                source,
                password,
            }),
            ToEngine::AddBlob { req, doc } => queue.push(Job::AddBlob {
                req,
                doc,
                bytes: payload,
            }),
            ToEngine::RenderTile(tile) => queue.push(Job::Render(tile)),
            ToEngine::Edit { req, doc, call } => queue.push(Job::Edit { req, doc, call }),
            ToEngine::Save { req, doc, call } => queue.push(Job::Save { req, doc, call }),
            ToEngine::RenderPrintBand(band) => queue.push(Job::Print(band)),
            ToEngine::CloseDocument { doc } => queue.push(Job::Close { doc }),
            #[cfg(feature = "e2e")]
            ToEngine::DebugPanic { message } => crash::debug_panic(&message),
            #[cfg(feature = "e2e")]
            ToEngine::DebugSegv => crash::debug_segv(),
        }
    }
}

/// Logs `message` and tells the main process, which logs it too.
fn report(out: &Outbox, message: &str) {
    log(message);
    out.send_or_log(
        &FromEngine::Error {
            req: None,
            kind: FailureKind::Protocol,
            message: message.into(),
        },
        &[],
    );
}

/// One line on stderr, which the main process copies into its log. Never document content.
pub fn log(message: &str) {
    let mut err = std::io::stderr().lock();
    // Nothing to do if stderr is gone.
    let _ = writeln!(err, "{message}");
}
