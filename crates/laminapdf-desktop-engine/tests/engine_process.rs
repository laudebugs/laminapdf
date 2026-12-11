//! The built engine binary under the main process's [`Supervisor`]: documents open and report
//! their pages from the engine, encrypted ones unlock, a killed engine is replaced, and tiles
//! match an in-process PDFium render, and a page printed band by band matches one whole print
//! render (those tests need PDFium: `cargo xtask render-golden`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "tests: a panic is a test failure; fixture offsets are small"
)]

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use laminapdf_desktop_protocol::supervisor::{Config, Event, FontServer, RangeServer, Supervisor, SupervisorError};
use laminapdf_desktop_protocol::{
    DocId, EditCall, EditReport, FailureKind, FromEngine, MergeFields, MergeFile, MergeOutline, MergeRequest, Password,
    PrintBandRequest, Priority, Query, ReqId, SaveAnswer, SaveCall, SaveRequest, SaveWritten, SavedAs, TileAppearance,
    TileFormat, TileRequest, ToEngine, ViewRotation,
};
use laminapdf_desktop_sandbox::{SandboxConfig, SandboxSpawner, SystemFonts};
use laminapdf_test_fixtures::{fixture, read_at};

/// The test's files, by document, standing in for the main process's open files.
#[derive(Default)]
struct Files(Mutex<BTreeMap<DocId, Vec<u8>>>);

impl RangeServer for Files {
    fn read(&self, doc: DocId, offset: u64, len: u32) -> io::Result<Vec<u8>> {
        let files = self.0.lock().unwrap();
        let bytes = files.get(&doc).ok_or_else(|| io::Error::other("unknown document"))?;
        if offset > bytes.len() as u64 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        let mut buf = vec![0; len as usize];
        let n = read_at(bytes, offset, &mut buf);
        buf.truncate(n);
        Ok(buf)
    }
}

/// The system's fonts, listed once for every test, as the app lists them once.
fn system_fonts() -> Arc<SystemFonts> {
    static FONTS: OnceLock<Arc<SystemFonts>> = OnceLock::new();
    Arc::clone(FONTS.get_or_init(|| Arc::new(SystemFonts::scan())))
}

struct Engine {
    supervisor: Supervisor,
    files: Arc<Files>,
    events: mpsc::Receiver<Event>,
}

impl Engine {
    fn start() -> Self {
        let files = Arc::new(Files::default());
        let (tx, events) = mpsc::channel();
        let tx = Mutex::new(tx);
        // Sandboxed, as the app starts it: every test here runs inside the sandbox (D2c).
        let spawner = SandboxSpawner::new(
            PathBuf::from(env!("CARGO_BIN_EXE_laminapdf-desktop-engine")),
            Vec::new(),
            SandboxConfig::default(),
            |line| eprintln!("engine: {line}"),
        );
        let config = Config {
            fonts: Some(system_fonts() as Arc<dyn FontServer>),
            ..Config::default()
        };
        let supervisor = Supervisor::start(
            Box::new(spawner),
            Arc::clone(&files) as Arc<dyn RangeServer>,
            config,
            move |_, event| match event {
                Event::Log(line) => eprintln!("supervisor: {line}"),
                event => {
                    let _ = tx.lock().unwrap().send(event);
                }
            },
        )
        .unwrap();
        Self {
            supervisor,
            files,
            events,
        }
    }

    fn add(&self, doc: u32, bytes: Vec<u8>) -> (DocId, u64) {
        let len = bytes.len() as u64;
        self.files.0.lock().unwrap().insert(DocId(doc), bytes);
        (DocId(doc), len)
    }

    fn open(&self, doc: DocId, len: u64) -> FromEngine {
        self.ask(|req| ToEngine::OpenDocument { req, doc, len })
    }

    fn unlock(&self, doc: DocId, password: &str) -> FromEngine {
        self.ask(|req| ToEngine::UnlockDocument {
            req,
            doc,
            password: Password::new(password.into()),
        })
    }

    /// Sends a request and returns its reply. Right after a restart the supervisor answers `Lost`
    /// until the restart handler has returned (its restoring gate): that answer is asked again.
    fn ask(&self, make: impl Fn(ReqId) -> ToEngine) -> FromEngine {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match self.supervisor.request(&make) {
                Err(SupervisorError::Lost) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                reply => return reply.unwrap().0,
            }
        }
    }

    /// The new engine's pid once it restarted; the crash event before it is skipped.
    fn restarted(&self) -> Option<u32> {
        loop {
            match self.events.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Restarted { pid }) => return Some(pid),
                Ok(Event::Crashed { .. }) => {}
                _ => return None,
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.supervisor.shutdown();
    }
}

fn lamina_pages(bytes: Vec<u8>, password: Option<&str>) -> Vec<(f32, f32, u16)> {
    let mut options = laminapdf::OpenOptions::new();
    if let Some(password) = password {
        options = options.with_password(password);
    }
    let doc = laminapdf::Document::open_bytes(bytes, options).unwrap();
    doc.page_infos()
        .unwrap()
        .iter()
        .map(|p| (p.width as f32, p.height as f32, p.rotation))
        .collect()
}

fn sizes(reply: &FromEngine) -> Vec<(f32, f32, u16)> {
    match reply {
        FromEngine::PageInfo { sizes, .. } => sizes.iter().map(|s| (s.width, s.height, s.rotate)).collect(),
        other => panic!("expected PageInfo, got {other:?}"),
    }
}

#[test]
fn a_document_should_report_the_pages_lamina_reads() {
    let engine = Engine::start();
    let bytes = fixture("corpus/fpdf2.pdf");
    let expected = lamina_pages(bytes.clone(), None);
    let (doc, len) = engine.add(1, bytes);
    assert!(
        matches!(engine.open(doc, len), FromEngine::Opened { page_count, needs_password: false, .. } if page_count as usize == expected.len())
    );
    assert_eq!(sizes(&engine.ask(|req| ToEngine::GetPageInfo { req, doc })), expected);
}

#[test]
fn bytes_that_are_not_a_pdf_should_fail_to_open_without_killing_the_engine() {
    let engine = Engine::start();
    let pid = engine.supervisor.pid();
    let (doc, len) = engine.add(1, b"not a pdf at all, just words".to_vec());
    assert!(matches!(
        engine.open(doc, len),
        FromEngine::Error {
            kind: FailureKind::Invalid,
            ..
        }
    ));
    assert_eq!(engine.supervisor.pid(), pid);
}

#[test]
fn a_file_that_fails_to_read_should_fail_the_open() {
    let engine = Engine::start();
    // The engine is told the file is longer than it is: reads past the end fail.
    let (doc, len) = engine.add(1, fixture("corpus/hello.pdf"));
    let reply = engine.open(doc, len + 1_000_000);
    assert!(matches!(reply, FromEngine::Error { .. }), "{reply:?}");
}

#[test]
fn a_killed_engine_should_restart_within_two_seconds_and_open_again() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/hello.pdf"));
    assert!(matches!(engine.open(doc, len), FromEngine::Opened { .. }));
    let before = engine.supervisor.pid();
    let killed = Instant::now();
    engine.supervisor.kill();
    let after = engine.restarted();
    let took = killed.elapsed();
    assert!(
        after.is_some() && after != before && took < Duration::from_secs(2),
        "{before:?} → {after:?} in {took:?}"
    );
    assert!(matches!(engine.open(doc, len), FromEngine::Opened { .. }));
}

#[test]
fn an_encrypted_document_should_wait_for_its_password() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("encrypted/r4-aes-128-user.pdf"));
    assert!(matches!(
        engine.open(doc, len),
        FromEngine::Opened {
            needs_password: true,
            encrypted: true,
            page_count: 0,
            ..
        }
    ));
    assert!(matches!(
        engine.ask(|req| ToEngine::GetPageInfo { req, doc }),
        FromEngine::NeedsPassword { .. }
    ));
}

#[test]
fn a_wrong_password_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("encrypted/r4-aes-128-user.pdf"));
    engine.open(doc, len);
    assert!(matches!(
        engine.unlock(doc, "not-it"),
        FromEngine::Error {
            kind: FailureKind::WrongPassword,
            ..
        }
    ));
}

#[test]
fn the_password_should_unlock_the_document_again_in_a_restarted_engine() {
    let engine = Engine::start();
    let bytes = fixture("encrypted/r4-aes-128-user.pdf");
    let expected = lamina_pages(bytes.clone(), Some("user-pw"));
    let (doc, len) = engine.add(1, bytes);
    engine.open(doc, len);
    assert!(matches!(engine.unlock(doc, "user-pw"), FromEngine::Unlocked { .. }));
    engine.supervisor.kill();
    assert!(engine.restarted().is_some());
    // What the main process does after a restart: reopen, then unlock with the kept password.
    assert!(matches!(
        engine.open(doc, len),
        FromEngine::Opened {
            needs_password: true,
            ..
        }
    ));
    assert!(
        matches!(engine.unlock(doc, "user-pw"), FromEngine::Unlocked { page_count, .. } if page_count as usize == expected.len())
    );
    assert_eq!(sizes(&engine.ask(|req| ToEngine::GetPageInfo { req, doc })), expected);
}

#[test]
fn a_closed_document_should_be_forgotten() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/hello.pdf"));
    engine.open(doc, len);
    engine.supervisor.send(&ToEngine::CloseDocument { doc });
    assert!(matches!(
        engine.ask(|req| ToEngine::GetPageInfo { req, doc }),
        FromEngine::Error {
            kind: FailureKind::UnknownDocument,
            ..
        }
    ));
}

#[test]
#[ignore = "needs the PDFium library: cargo xtask render-golden"]
fn a_tile_should_match_an_in_process_pdfium_render() {
    // text-latin.pdf, then every example document whose fonts are all embedded: a tile of each
    // first page. The sandboxed engine can't reach the system fonts the in-process render may
    // substitute for a missing one (ADR 0008 §5, fonts).
    let mut samples = vec![("golden/text-latin.pdf".to_owned(), fixture("golden/text-latin.pdf"))];
    let examples = laminapdf_test_fixtures::fixtures_dir().join("golden/examples");
    let mut names: Vec<_> = std::fs::read_dir(&examples)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .filter(|name| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        })
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no example documents in {}", examples.display());
    for name in names {
        let rel = format!("golden/examples/{name}");
        let bytes = fixture(&rel);
        if text_in_embedded_fonts(&bytes) {
            samples.push((rel, bytes));
        }
    }
    eprintln!(
        "comparing {:?}",
        samples.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    let engine = Engine::start();
    for (n, (name, bytes)) in samples.into_iter().enumerate() {
        let (doc, len) = engine.add(n as u32 + 1, bytes.clone());
        engine.open(doc, len);
        assert_tile_matches(&engine, doc, bytes, &name);
    }
}

#[test]
fn a_print_band_of_a_document_that_is_not_open_should_be_refused() {
    let engine = Engine::start();
    let reply = engine.ask(|req| {
        ToEngine::RenderPrintBand(PrintBandRequest {
            req,
            doc: DocId(7),
            page: 0,
            dpi: 300,
            band: 0,
            format: TileFormat::Bgra8,
        })
    });
    assert!(
        matches!(
            reply,
            FromEngine::Error {
                kind: FailureKind::UnknownDocument,
                ..
            }
        ),
        "{reply:?}"
    );
}

#[test]
#[ignore = "needs the PDFium library: cargo xtask render-golden"]
fn a_page_printed_band_by_band_should_match_one_whole_print_render() {
    use laminapdf_render::{CancelToken, RenderBackend, RenderFlags, RenderLimits, RenderOpenOptions, RenderRequest};

    let bytes = fixture("golden/text-latin.pdf");
    let engine = Engine::start();
    let (doc, len) = engine.add(1, bytes.clone());
    engine.open(doc, len);
    let band = |band: u32, format: TileFormat| {
        engine
            .supervisor
            .request(|req| {
                ToEngine::RenderPrintBand(PrintBandRequest {
                    req,
                    doc,
                    page: 0,
                    dpi: 600,
                    band,
                    format,
                })
            })
            .unwrap()
    };
    // At 600 dpi a letter-size page needs several 16 MiB bands.
    let mut page = Vec::new();
    let (mut next, mut count, mut size) = (0, 1, (0, 0));
    while next < count {
        let (reply, pixels) = band(next, TileFormat::Rgba8);
        let FromEngine::PrintBand {
            dpi: 600,
            width,
            height,
            y,
            rows,
            bands,
            format: TileFormat::Rgba8,
            ..
        } = reply
        else {
            panic!("band {next}: {reply:?}");
        };
        assert_eq!(
            y as usize * width as usize * 4,
            page.len(),
            "band {next} starts where the last ended"
        );
        assert_eq!(pixels.len(), width as usize * rows as usize * 4);
        page.extend_from_slice(&pixels);
        (count, size) = (bands, (width, height));
        next += 1;
    }
    assert!(count > 1, "the page fits one band: the test proves nothing");
    assert_eq!(page.len(), size.0 as usize * size.1 as usize * 4);

    let (_, bgra) = band(0, TileFormat::Bgra8);
    let swapped: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[b, g, r, a]| [*r, *g, *b, *a])
        .collect();
    assert!(
        page.starts_with(&swapped),
        "BGRA is the same pixels, red and blue swapped"
    );

    let backend = laminapdf_render_pdfium::PdfiumBackend::from_env().unwrap();
    let source: Arc<dyn laminapdf_render::ByteSource> = Arc::new(bytes);
    // The whole page at 600 dpi is over the default per-tile limit, which is why the engine bands it.
    let whole_page = RenderLimits {
        max_render_pixels: 64 * 1024 * 1024,
        ..RenderLimits::default()
    };
    let local = backend
        .open(source, &RenderOpenOptions::new().with_limits(whole_page))
        .unwrap();
    let request = RenderRequest::page(0, 600.0 / 72.0).with_flags(RenderFlags {
        print: true,
        ..RenderFlags::default()
    });
    let mut expected = vec![0; local.plan(&request).unwrap().byte_len()];
    local.render(&request, &mut expected, &CancelToken::new()).unwrap();
    // PDFium rounds anti-aliased edges a level apart when a band starts at another origin: a
    // few hundred of the 139 million bytes differ by one level (measured with this fixture).
    let worst = page
        .iter()
        .zip(&expected)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(worst <= 1, "a band differs from the whole render by {worst} levels");
}

/// The file has text, and holds every font it uses, so both renders draw the same glyphs. A
/// file without fonts (images only) has no text for the tile to hold.
fn text_in_embedded_fonts(bytes: &[u8]) -> bool {
    let doc = laminapdf::Document::open_bytes(bytes.to_vec(), laminapdf::OpenOptions::default()).unwrap();
    let fonts = doc.properties().unwrap().fonts;
    !fonts.is_empty() && fonts.iter().all(|font| font.embedded)
}

/// Renders one tile of `doc`'s first page in the engine and in process, and compares the pixels.
fn assert_tile_matches(engine: &Engine, doc: DocId, bytes: Vec<u8>, name: &str) {
    use laminapdf_render::{CancelToken, PixelRect, RenderBackend, RenderOpenOptions, RenderRequest};

    let tile = TileRequest {
        req: ReqId(0),
        doc,
        page: 0,
        scale: 1.5,
        rotation: ViewRotation::None,
        appearance: TileAppearance::Original,
        x: 64,
        y: 128,
        w: 256,
        h: 192,
        format: TileFormat::Rgba8,
        priority: Priority::Visible,
    };
    let (reply, pixels) = engine
        .supervisor
        .request(|req| ToEngine::RenderTile(TileRequest { req, ..tile }))
        .unwrap();
    assert!(
        matches!(reply, FromEngine::Tile { w: 256, h: 192, .. }),
        "{name}: {reply:?}"
    );

    let backend = laminapdf_render_pdfium::PdfiumBackend::from_env().unwrap();
    let source: Arc<dyn laminapdf_render::ByteSource> = Arc::new(bytes);
    let local = backend.open(source, &RenderOpenOptions::new()).unwrap();
    let request = RenderRequest::page(0, 1.5).with_clip(PixelRect {
        x: 64,
        y: 128,
        width: 256,
        height: 192,
    });
    let mut expected = vec![0; local.plan(&request).unwrap().byte_len()];
    local.render(&request, &mut expected, &CancelToken::new()).unwrap();
    assert!(
        pixels.as_chunks::<4>().0.iter().any(|[r, ..]| *r < 128),
        "the tile holds no text"
    );
    assert!(
        pixels == expected,
        "{name}: the engine's tile differs from the in-process render"
    );
}

#[test]
#[ignore = "needs the PDFium library: cargo xtask render-golden"]
fn text_in_a_non_embedded_standard_font_should_still_render_in_the_sandbox() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/text-std14.pdf"));
    engine.open(doc, len);
    let tile = |req| {
        ToEngine::RenderTile(TileRequest {
            req,
            doc,
            page: 0,
            scale: 1.0,
            rotation: ViewRotation::None,
            appearance: TileAppearance::Original,
            x: 0,
            y: 0,
            w: 512,
            h: 512,
            format: TileFormat::Rgba8,
            priority: Priority::Visible,
        })
    };
    let (reply, pixels) = engine.supervisor.request(tile).unwrap();
    assert!(matches!(reply, FromEngine::Tile { .. }), "{reply:?}");
    // PDFium's built-in fonts stand in for the system's: the text is drawn, not left out.
    let dark = pixels.as_chunks::<4>().0.iter().filter(|[r, ..]| *r < 128).count();
    assert!(dark > 500, "only {dark} dark pixels");
}

/// Chinese text in a font the file doesn't embed: the sandboxed engine can't open the system's
/// fonts, so its glyphs come from a face the main process serves (Windows: PDFium's GDI mapper).
#[test]
#[ignore = "needs the PDFium library: cargo xtask render-golden"]
fn cjk_text_in_a_font_the_file_does_not_embed_should_render_in_the_sandbox() {
    let has_cjk = system_fonts()
        .faces()
        .iter()
        .any(|face| face.charsets.contains(laminapdf_desktop_protocol::Charsets::GB2312));
    if !has_cjk && !cfg!(windows) {
        eprintln!("this system has no Simplified Chinese font: nothing to render with");
        return;
    }
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("desktop/cjk-not-embedded.pdf"));
    engine.open(doc, len);
    let started = Instant::now();
    let (reply, pixels) = engine
        .supervisor
        .request(|req| {
            ToEngine::RenderTile(TileRequest {
                req,
                doc,
                page: 0,
                scale: 1.0,
                rotation: ViewRotation::None,
                appearance: TileAppearance::Original,
                x: 0,
                y: 0,
                w: 300,
                h: 100,
                format: TileFormat::Rgba8,
                priority: Priority::Visible,
            })
        })
        .unwrap();
    eprintln!("first CJK tile in {:?}", started.elapsed());
    assert!(matches!(reply, FromEngine::Tile { .. }), "{reply:?}");
    // Six glyphs at 40 pt cover thousands of pixels; a missing font leaves the page blank.
    let dark = pixels.as_chunks::<4>().0.iter().filter(|[r, ..]| *r < 128).count();
    assert!(dark > 1500, "only {dark} dark pixels: the glyphs didn't render");
}

/// The report of an edit call on `doc`.
fn edit(engine: &Engine, doc: DocId, call: &EditCall) -> EditReport {
    match engine.ask(|req| ToEngine::Edit {
        req,
        doc,
        call: call.clone(),
    }) {
        FromEngine::Edited { report, .. } => *report,
        other => panic!("expected Edited, got {other:?}"),
    }
}

/// An op log rotating page `id` to `rotate` degrees.
fn rotate(id: &str, rotate: u16) -> EditCall {
    EditCall::Apply {
        log: format!(r#"{{"v":1,"ops":[{{"op":"rotatePage","args":{{"page":"{id}","rotate":{rotate}}}}}]}}"#),
    }
}

#[test]
fn an_edit_should_turn_a_page_and_undo_and_redo_should_take_it_back_and_again() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, sizes, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let first = ids[0].clone();
    let turned = edit(&engine, doc, &rotate(&first, 90));
    let undone = edit(&engine, doc, &EditCall::Undo);
    let redone = edit(&engine, doc, &EditCall::Redo);
    let rotation = |report: &EditReport| report.pages[0].size.rotate;
    assert_eq!(
        (
            turned.changed,
            turned.touched.clone(),
            rotation(&turned),
            rotation(&undone),
            rotation(&redone)
        ),
        (true, vec![first], 90, sizes[0].rotate, 90)
    );
}

#[test]
fn a_sanitise_preview_should_list_what_the_sanitise_then_removes_and_change_nothing() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("sanitise/hidden-everything.pdf"));
    engine.open(doc, len);
    let every = r#"["history","metadata","attachments","active-content","annotations","hidden-content"]"#;
    let preview = edit(
        &engine,
        doc,
        &EditCall::PreviewSanitise {
            categories: every.into(),
        },
    );
    // Nothing changed, so there is nothing to undo.
    let undo = edit(&engine, doc, &EditCall::Undo);
    let applied = edit(
        &engine,
        doc,
        &EditCall::Apply {
            log: format!(r#"{{"v":1,"ops":[{{"op":"sanitise","args":{{"categories":{every}}}}}]}}"#),
        },
    );
    let report = |r: &EditReport| serde_json::from_str::<serde_json::Value>(r.sanitised.as_deref().unwrap()).unwrap();
    assert_eq!((preview.changed, undo.changed, applied.changed), (false, false, true));
    assert_ne!(report(&preview)["attachments"].as_array().map(Vec::len), Some(0));
    // The engine edits content (#938), so it lists the hidden content and never warns that it kept it.
    let kept = report(&preview)["warnings"].to_string().contains("hidden-content-kept");
    let hidden = report(&preview)["hiddenContent"].as_array().map_or(0, Vec::len);
    assert!(!kept && hidden > 0, "hidden-content-kept {kept}, {hidden} hidden items");
    assert_eq!(report(&preview), report(&applied));
}

#[test]
fn an_undo_with_nothing_to_undo_should_change_nothing() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let report = edit(&engine, doc, &EditCall::Undo);
    assert!(!report.changed && report.reversal.is_none());
}

#[test]
fn an_op_on_a_page_that_does_not_exist_should_be_refused_with_its_code() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let reply = engine.ask(|req| ToEngine::Edit {
        req,
        doc,
        call: rotate("p9999.0", 90),
    });
    assert!(
        matches!(&reply, FromEngine::Error { kind: FailureKind::EditRefused, message, .. } if message == "unknown-page"),
        "{reply:?}"
    );
}

/// The Properties dialog's data for `doc`, parsed.
fn properties(engine: &Engine, doc: DocId) -> serde_json::Value {
    match engine.ask(|req| ToEngine::GetProperties { req, doc }) {
        FromEngine::Properties { json, .. } => {
            serde_json::from_str(&json).unwrap_or_else(|error| panic!("the data isn't JSON: {error}"))
        }
        other => panic!("expected Properties, got {other:?}"),
    }
}

#[test]
fn the_properties_should_show_a_metadata_edit_before_it_is_saved() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/metadata.pdf"));
    engine.open(doc, len);
    edit(
        &engine,
        doc,
        &EditCall::Apply {
            log: r#"{"v":1,"ops":[{"op":"setMetadata","args":{"patch":{"title":"Edited title"}}}]}"#.into(),
        },
    );
    let data = properties(&engine, doc);
    assert_eq!(
        (
            &data["metadata"]["title"],
            data["xmp"]["xml"].as_str().map(|x| x.contains("Edited title"))
        ),
        (&serde_json::json!("Edited title"), Some(true))
    );
}

#[test]
fn the_properties_of_a_locked_document_should_wait_for_its_password() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("encrypted/r4-aes-128-user.pdf"));
    engine.open(doc, len);
    assert!(matches!(
        engine.ask(|req| ToEngine::GetProperties { req, doc }),
        FromEngine::NeedsPassword { .. }
    ));
}

/// The engine's answer to `query` on `doc`, parsed.
fn answer(engine: &Engine, doc: DocId, query: &Query) -> serde_json::Value {
    match engine.ask(|req| ToEngine::Query {
        req,
        doc,
        query: query.clone(),
        urgent: false,
    }) {
        FromEngine::Answer { json, .. } => {
            serde_json::from_str(&json).unwrap_or_else(|error| panic!("the answer isn't JSON: {error}"))
        }
        other => panic!("expected Answer, got {other:?}"),
    }
}

#[test]
fn the_label_ranges_should_show_a_label_edit_before_it_is_saved() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let before = answer(&engine, doc, &Query::LabelRanges);
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"setPageLabels","args":{{"ranges":[{{"page":"{}","style":"lowerRoman"}}]}}}}]}}"#,
        ids[0]
    );
    edit(&engine, doc, &EditCall::Apply { log });
    let after = answer(&engine, doc, &Query::LabelRanges);
    assert_eq!(
        (before, after[0]["style"].as_str()),
        (serde_json::json!([]), Some("lowerRoman"))
    );
}

#[test]
fn deleting_a_page_of_a_certified_file_should_be_asked_about_first() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("signed/certified-p1.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"deletePages","args":{{"pages":["{}"],"references":"retarget"}}}}]}}"#,
        ids[0]
    );
    let found = answer(&engine, doc, &Query::WouldViolate { log });
    assert_eq!(found[0]["restriction"].as_str(), Some("docMdp"));
}

/// The answer to a save call on `doc`, and the bytes its frame carried.
fn save(engine: &Engine, doc: DocId, call: &SaveCall) -> Result<(SaveAnswer, Vec<u8>), (FailureKind, String)> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let reply = engine.supervisor.request(|req| ToEngine::Save {
            req,
            doc,
            call: call.clone(),
        });
        match reply {
            Err(SupervisorError::Lost) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok((FromEngine::Saved { answer, .. }, payload)) => return Ok((*answer, payload)),
            Ok((FromEngine::Error { kind, message, .. }, _)) => return Err((kind, message)),
            other => panic!("expected Saved, got {other:?}"),
        }
    }
}

/// Writes `doc`'s save with `request` and reads its output back in parts of `part` bytes.
fn write_and_read(engine: &Engine, doc: DocId, request: SaveRequest, part: u32) -> (SaveWritten, Vec<u8>) {
    let Ok((SaveAnswer::Written(written), _)) = save(engine, doc, &SaveCall::Write(request)) else {
        panic!("expected Written");
    };
    let mut output = Vec::new();
    while (output.len() as u64) < written.len {
        let call = SaveCall::Read {
            offset: output.len() as u64,
            len: part,
        };
        let (_, bytes) = save(engine, doc, &call).unwrap();
        assert!(!bytes.is_empty(), "a read inside the output came back empty");
        output.extend(bytes);
    }
    (written, output)
}

/// The rotation of `bytes`' first page.
fn first_rotation(bytes: Vec<u8>) -> u16 {
    lamina_pages(bytes, None)[0].2
}

/// Opens `name` as document 1 and turns its first page to `degrees`; returns the document and
/// the file's bytes.
fn open_and_turn(engine: &Engine, name: &str, degrees: u16) -> (DocId, Vec<u8>) {
    let bytes = fixture(name);
    let (doc, len) = engine.add(1, bytes.clone());
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    edit(engine, doc, &rotate(&ids[0], degrees));
    (doc, bytes)
}

#[test]
fn an_incremental_save_should_give_only_the_revision_to_append_and_adopt_the_file_with_it() {
    let engine = Engine::start();
    let (doc, file) = open_and_turn(&engine, "corpus/fpdf2.pdf", 90);
    let (written, tail) = write_and_read(&engine, doc, SaveRequest::default(), 100);
    let saved = [file.as_slice(), tail.as_slice()].concat();
    // The main process writes the file, then the engine adopts it: the next save appends to it.
    engine.add(1, saved.clone());
    let adopted = save(&engine, doc, &SaveCall::Adopt).map(|(answer, _)| answer);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    edit(&engine, doc, &rotate(&ids[0], 180));
    let (_, next) = write_and_read(&engine, doc, SaveRequest::default(), 1 << 20);
    let again = [saved.as_slice(), next.as_slice()].concat();
    assert_eq!(
        (
            written.mode,
            tail.len() as u64 == written.len,
            adopted,
            first_rotation(saved),
            first_rotation(again)
        ),
        (SavedAs::Incremental, true, Ok(SaveAnswer::Adopted), 90, 180)
    );
}

#[test]
fn a_full_rewrite_should_give_the_whole_file() {
    let engine = Engine::start();
    let (doc, _) = open_and_turn(&engine, "corpus/fpdf2.pdf", 270);
    let request = SaveRequest {
        rewrite: true,
        ..SaveRequest::default()
    };
    let (written, file) = write_and_read(&engine, doc, request, 1 << 20);
    engine.add(1, file.clone());
    let adopted = save(&engine, doc, &SaveCall::Adopt).map(|(answer, _)| answer);
    // The rewritten file is the document's now: the next edit and save go on from it.
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let turned = edit(&engine, doc, &rotate(&ids[0], 0));
    let (_, next) = write_and_read(&engine, doc, SaveRequest::default(), 1 << 20);
    let again = [file.as_slice(), next.as_slice()].concat();
    assert_eq!(
        (
            written.mode,
            adopted,
            first_rotation(file),
            turned.pages[0].size.rotate,
            first_rotation(again)
        ),
        (SavedAs::FullRewrite, Ok(SaveAnswer::Adopted), 270, 0, 0)
    );
}

#[test]
fn a_plan_should_say_how_the_save_would_go() {
    let engine = Engine::start();
    let (doc, _) = open_and_turn(&engine, "corpus/fpdf2.pdf", 90);
    let Ok((SaveAnswer::Planned(plan), _)) = save(&engine, doc, &SaveCall::Plan(SaveRequest::default())) else {
        panic!("expected Planned");
    };
    assert_eq!(
        (plan.mode, plan.refusal, plan.unchanged),
        (Some(SavedAs::Incremental), None, false)
    );
}

/// A sanitise of the earlier versions alone on a signed file changes no object: it only asks the
/// next save to rewrite the file, which the webview's step takes back with `CancelRewrite`.
#[test]
fn a_rewrite_only_sanitise_should_ask_for_the_rewrite_and_cancel_rewrite_should_drop_it() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("signed/approval.pdf"));
    engine.open(doc, len);
    let plan = |engine: &Engine| {
        let Ok((SaveAnswer::Planned(plan), _)) = save(engine, doc, &SaveCall::Plan(SaveRequest::default())) else {
            panic!("expected Planned");
        };
        (
            plan.unchanged,
            plan.would_invalidate.len() + plan.refusal.iter().count() > 0,
        )
    };
    let applied = edit(
        &engine,
        doc,
        &EditCall::Apply {
            log: r#"{"v":1,"ops":[{"op":"sanitise","args":{"categories":["history"]}}]}"#.into(),
        },
    );
    let asked = plan(&engine);
    let cancelled = edit(&engine, doc, &EditCall::CancelRewrite);
    assert_eq!(
        (
            applied.changed,
            applied.sanitised.is_some(),
            asked,
            cancelled.changed,
            plan(&engine)
        ),
        (false, true, (false, true), false, (true, false))
    );
}

#[test]
fn an_adoption_with_no_output_waiting_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let refused = save(&engine, doc, &SaveCall::Adopt);
    assert_eq!(refused, Err((FailureKind::SaveRefused, "no-pending-save".to_owned())));
}

#[test]
fn an_edit_after_a_write_should_drop_the_output_it_made_stale() {
    let engine = Engine::start();
    let (doc, _) = open_and_turn(&engine, "corpus/fpdf2.pdf", 90);
    write_and_read(&engine, doc, SaveRequest::default(), 1 << 20);
    edit(&engine, doc, &EditCall::Undo);
    let refused = save(&engine, doc, &SaveCall::Adopt);
    assert_eq!(refused, Err((FailureKind::SaveRefused, "no-pending-save".to_owned())));
}

/// The report of adding document `source` to `doc` as a source: the source's ID and its pages'.
fn add_source(engine: &Engine, doc: DocId, source: DocId) -> (String, Vec<String>) {
    match engine.ask(|req| ToEngine::AddSource {
        req,
        doc,
        source,
        password: None,
    }) {
        FromEngine::SourceAdded { source_id, pages, .. } => (source_id, pages),
        other => panic!("expected SourceAdded, got {other:?}"),
    }
}

#[test]
fn a_source_should_give_the_ids_of_its_pages_and_insert_them_into_the_document() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let (other, other_len) = engine.add(2, fixture("corpus/fpdf2.pdf"));
    engine.open(other, other_len);
    let (source, pages) = add_source(&engine, doc, other);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc: other }) else {
        panic!("expected PageInfo");
    };
    let before = ids.len();
    assert_eq!(pages.len(), before, "one ID for each page of the source document");
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"insertPagesFrom","args":{{"source":"{source}","pages":["{}"],"at":"end"}}}}]}}"#,
        pages[0]
    );
    let report = edit(&engine, doc, &EditCall::Apply { log });
    // The same bytes are the same source, which the edit session already holds.
    let again = add_source(&engine, doc, other);
    assert_eq!(
        (report.changed, report.pages.len(), again.0 == source),
        (true, before + 1, true)
    );
}

#[test]
fn a_source_that_is_not_open_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let reply = engine.ask(|req| ToEngine::AddSource {
        req,
        doc,
        source: DocId(9),
        password: None,
    });
    assert!(
        matches!(
            reply,
            FromEngine::Error {
                kind: FailureKind::UnknownDocument,
                ..
            }
        ),
        "{reply:?}"
    );
}

#[test]
fn a_document_should_not_be_its_own_source() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let reply = engine.ask(|req| ToEngine::AddSource {
        req,
        doc,
        source: doc,
        password: None,
    });
    assert!(
        matches!(
            reply,
            FromEngine::Error {
                kind: FailureKind::Protocol,
                ..
            }
        ),
        "{reply:?}"
    );
}

#[test]
fn an_encrypted_source_should_need_its_password_to_be_added() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let (locked, locked_len) = engine.add(2, fixture("encrypted/r4-aes-128-user.pdf"));
    engine.open(locked, locked_len);
    let without = engine.ask(|req| ToEngine::AddSource {
        req,
        doc,
        source: locked,
        password: None,
    });
    let with = engine.ask(|req| ToEngine::AddSource {
        req,
        doc,
        source: locked,
        password: Some(Password::new("user-pw".into())),
    });
    assert!(
        matches!(
            without,
            FromEngine::Error {
                kind: FailureKind::WrongPassword,
                ..
            }
        ) && matches!(with, FromEngine::SourceAdded { .. }),
        "{without:?} {with:?}"
    );
}

#[test]
fn two_sources_should_merge_into_the_document_as_one_step() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let mut sources = Vec::new();
    for (id, name) in [
        (2, "golden/examples/hello.pdf"),
        (3, "golden/examples/extract_pages.pdf"),
    ] {
        let (other, other_len) = engine.add(id, fixture(name));
        engine.open(other, other_len);
        sources.push(add_source(&engine, doc, other).0);
    }
    // The merge names each file's bookmark by its title, read from the file's properties.
    let read = properties(&engine, DocId(2));
    assert_eq!(read["properties"]["pageCount"], 1, "{read}");
    let list: Vec<String> = sources
        .iter()
        .map(|s| format!(r#"{{"source":"{s}","title":"t"}}"#))
        .collect();
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"mergeDocuments","args":{{"sources":[{}],"at":"end","options":{{"outline":"perFile","fields":"rename"}}}}}}]}}"#,
        list.join(",")
    );
    // What the Organise mode asks first: a document nothing signs breaks nothing.
    assert_eq!(
        answer(&engine, doc, &Query::WouldViolate { log: log.clone() }),
        serde_json::json!([])
    );
    let report = edit(&engine, doc, &EditCall::Apply { log });
    assert_eq!((report.changed, report.pages.len()), (true, 7));
}

#[test]
fn a_merge_into_a_new_document_should_hold_this_documents_pages_then_each_files_and_leave_it_unchanged() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    // An edit first: the new document has the pages as they stand now.
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    edit(&engine, doc, &rotate(&ids[0], 90));
    let (hello, hello_len) = engine.add(2, fixture("golden/examples/hello.pdf"));
    engine.open(hello, hello_len);
    let request = MergeRequest {
        title: "insert_pages".into(),
        files: vec![MergeFile {
            source: hello,
            password: None,
            title: "hello".into(),
        }],
        outline: MergeOutline::PerFile,
        fields: MergeFields::Rename,
    };
    let Ok((SaveAnswer::Written(written), _)) = save(&engine, doc, &SaveCall::Merge(request)) else {
        panic!("expected Written");
    };
    let mut output = Vec::new();
    while (output.len() as u64) < written.len {
        let call = SaveCall::Read {
            offset: output.len() as u64,
            len: 1 << 20,
        };
        output.extend(save(&engine, doc, &call).unwrap().1);
    }
    let pages = lamina_pages(output, None);
    // Four pages, the first as turned; the document keeps its three and its edit.
    let FromEngine::PageInfo { ids: after, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    assert_eq!(
        (pages.len(), pages[0].2, written.mode, after.len()),
        (4, 90, SavedAs::FullRewrite, 3)
    );
}

#[test]
fn a_merge_with_a_file_that_is_not_open_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let request = MergeRequest {
        title: "t".into(),
        files: vec![MergeFile {
            source: DocId(9),
            password: None,
            title: "x".into(),
        }],
        outline: MergeOutline::None,
        fields: MergeFields::Link,
    };
    let refused = save(&engine, doc, &SaveCall::Merge(request));
    assert_eq!(
        refused.map(|_| ()).map_err(|(kind, _)| kind),
        Err(FailureKind::UnknownDocument)
    );
}

/// The whole output of the save call `call` on `doc`, read in parts.
fn written_output(engine: &Engine, doc: DocId, call: &SaveCall) -> Vec<u8> {
    let Ok((SaveAnswer::Written(written), _)) = save(engine, doc, call) else {
        panic!("expected Written");
    };
    let mut output = Vec::new();
    while (output.len() as u64) < written.len {
        let part = SaveCall::Read {
            offset: output.len() as u64,
            len: 1 << 20,
        };
        output.extend(save(engine, doc, &part).unwrap().1);
    }
    output
}

#[test]
fn a_copy_with_a_change_should_hold_it_and_leave_the_document_as_it_was() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let EditCall::Apply { log } = rotate(&ids[0], 90) else {
        panic!("a log");
    };
    let request = SaveRequest {
        rewrite: true,
        invalidate_signatures: true,
        ..SaveRequest::default()
    };
    let copy = written_output(&engine, doc, &SaveCall::CopyWith { log, request });
    let FromEngine::PageInfo { sizes, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    // The copy has the change; the document doesn't, and has nothing to undo.
    let nothing = edit(&engine, doc, &EditCall::Undo);
    assert_eq!(
        (lamina_pages(copy, None)[0].2, sizes[0].rotate, nothing.changed),
        (90, 0, false)
    );
}

#[test]
fn a_copy_with_a_change_that_changes_nothing_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let EditCall::Apply { log } = rotate(&ids[0], 0) else {
        panic!("a log");
    };
    let refused = save(
        &engine,
        doc,
        &SaveCall::CopyWith {
            log,
            request: SaveRequest::default(),
        },
    );
    assert_eq!(
        refused.map(|_| ()).map_err(|(kind, _)| kind),
        Err(FailureKind::SaveRefused)
    );
}

#[test]
fn a_part_should_hold_the_pages_asked_for_in_that_order_and_leave_the_document_unchanged() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let call = SaveCall::Part {
        pages: vec![ids[2].clone(), ids[0].clone()],
    };
    let part = written_output(&engine, doc, &call);
    let FromEngine::PageInfo { ids: after, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    assert_eq!((lamina_pages(part, None).len(), after), (2, ids));
}

#[test]
fn a_part_of_a_page_that_does_not_exist_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let refused = save(
        &engine,
        doc,
        &SaveCall::Part {
            pages: vec!["p9999.0".into()],
        },
    );
    assert_eq!(
        refused.map(|_| ()).map_err(|(kind, _)| kind),
        Err(FailureKind::SaveRefused)
    );
}

/// The ID of the first file `doc` carries.
fn first_attachment(engine: &Engine, doc: DocId) -> String {
    let files = answer(engine, doc, &Query::Attachments);
    files[0]["id"].as_str().unwrap().to_owned()
}

#[test]
fn an_attached_file_should_save_out_exactly_as_attached_and_leave_the_document_unchanged() {
    let engine = Engine::start();
    let bytes = fixture("attachments/associated.pdf");
    let (doc, len) = engine.add(1, bytes.clone());
    engine.open(doc, len);
    let id = first_attachment(&engine, doc);
    let saved = written_output(&engine, doc, &SaveCall::Attachment { id: id.clone() });
    let expected = laminapdf::Document::open_bytes(bytes, laminapdf::OpenOptions::default())
        .unwrap()
        .attachment_bytes(&id.parse().unwrap())
        .unwrap()
        .bytes;
    assert_eq!(saved, expected);
}

#[test]
fn an_attachment_that_does_not_exist_should_be_refused_to_save_out() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("attachments/associated.pdf"));
    engine.open(doc, len);
    let refused = save(&engine, doc, &SaveCall::Attachment { id: "e9999".into() });
    assert_eq!(
        refused.map(|_| ()).map_err(|(kind, _)| kind),
        Err(FailureKind::SaveRefused)
    );
}

#[test]
fn a_file_to_attach_should_get_an_id_an_attach_edit_names_it_by() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/examples/insert_pages.pdf"));
    engine.open(doc, len);
    let contents = b"a,b\n1,2\n";
    let reply = engine
        .supervisor
        .request_with_payload(|req| ToEngine::AddBlob { req, doc }, contents)
        .unwrap()
        .0;
    let FromEngine::BlobAdded { blob, .. } = reply else {
        panic!("expected BlobAdded, got {reply:?}");
    };
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"attachFile","args":{{"name":"data.csv","file":"{blob}","mime":"text/csv","attachTo":"document","relationship":"unspecified"}}}}]}}"#
    );
    edit(&engine, doc, &EditCall::Apply { log });
    let files = answer(&engine, doc, &Query::Attachments);
    let id = files[0]["id"].as_str().unwrap().to_owned();
    let saved = written_output(&engine, doc, &SaveCall::Attachment { id });
    assert_eq!(
        (files[0]["name"].as_str(), saved.as_slice()),
        (Some("data.csv"), &contents[..])
    );
}

#[test]
fn edit_modes_reads_should_answer_from_the_document_the_edits_change() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/hello.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let page = &ids[0];
    let reply = engine
        .supervisor
        .request_with_payload(
            |req| ToEngine::AddBlob { req, doc },
            &fixture("content/add/logo-alpha.png"),
        )
        .unwrap()
        .0;
    let FromEngine::BlobAdded { blob, .. } = reply else {
        panic!("expected BlobAdded, got {reply:?}");
    };
    let when = "D:20261205120000Z";
    let log = format!(
        r#"{{"v":1,"ops":[
            {{"op":"addContentObject","args":{{"id":"pic","page":"{page}","object":{{"image":{{"blob":"{blob}"}}}},"matrix":[64,0,0,64,72,72],"alt":"decorative","modified":"{when}"}}}},
            {{"op":"addContentObject","args":{{"id":"box","page":"{page}","object":{{"shape":{{"path":{{"rect":{{"rect":[100,100,200,160]}}}},"fill":[1,0,0]}}}},"matrix":[1,0,0,1,0,0],"alt":"decorative","modified":"{when}"}}}},
            {{"op":"addText","args":{{"id":"words","page":"{page}","rect":[72,300,300,340],"runs":[{{"text":"Added on the desktop"}}],"fonts":["helvetica"],"size":14,"modified":"{when}"}}}}
        ]}}"#
    );
    // Read before the edit too, so a read that answered from a copy opened once would show.
    let before = answer(&engine, doc, &Query::AddedObjects { index: 0 });
    edit(&engine, doc, &EditCall::Apply { log });
    let added = answer(&engine, doc, &Query::AddedObjects { index: 0 });
    let names: Vec<_> = added
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["id"].as_str())
        .collect();
    // The text box is a form of its own, which the page's text (not its editable runs) reads into.
    let text = answer(&engine, doc, &Query::PageText { index: 0 });
    let spelled = text["glyphText"].as_str().unwrap_or_default().replace(' ', "");
    assert_eq!(
        (before, names, spelled.contains("Addedonthedesktop")),
        (serde_json::json!([]), vec!["pic", "box", "words"], true)
    );
}

#[test]
fn a_text_box_should_be_set_in_a_font_given_by_its_bytes() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/hello.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let reply = engine
        .supervisor
        .request_with_payload(
            |req| ToEngine::AddBlob { req, doc },
            &fixture("fonts/NotoSans-Regular.ttf"),
        )
        .unwrap()
        .0;
    let FromEngine::BlobAdded { blob, .. } = reply else {
        panic!("expected BlobAdded, got {reply:?}");
    };
    // The engine is built with Lamina PDF's `text`, which lays the box out in the font's own glyphs.
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"addText","args":{{"id":"words","page":"{}","rect":[72,300,300,340],"runs":[{{"text":"Façade"}}],"fonts":["{blob}"],"size":14,"modified":"D:20261205120000Z"}}}}]}}"#,
        ids[0]
    );
    let report = edit(&engine, doc, &EditCall::Apply { log });
    let added = answer(&engine, doc, &Query::AddedObjects { index: 0 });
    assert_eq!((report.changed, added[0]["id"].as_str()), (true, Some("words")));
}

#[test]
fn the_objects_a_page_draws_should_name_each_for_its_path_details() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/vectors.pdf"));
    engine.open(doc, len);
    let objects = answer(&engine, doc, &Query::ContentObjects { index: 0 });
    let path = objects
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["kind"] == "path")
        .expect("the page draws a path");
    let details = answer(
        &engine,
        doc,
        &Query::PathDetails {
            index: 0,
            object: path["object"].to_string(),
        },
    );
    assert!(
        details["path"]["steps"].as_array().is_some_and(|s| !s.is_empty()) && details["lineWidth"].is_number(),
        "{details}"
    );
}

#[test]
fn a_text_plan_should_say_how_an_edit_would_go_and_change_nothing() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/hello.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let runs = answer(&engine, doc, &Query::TextRuns { index: 0 });
    let run = &runs[0]["run"];
    let op = format!(r#"{{"page":"{}","run":{run},"text":"Hello"}}"#, ids[0]);
    let plan = answer(&engine, doc, &Query::PlanEditText { op });
    let undo = edit(&engine, doc, &EditCall::Undo);
    assert_eq!(
        (plan["fidelity"].is_string(), plan["grewBy"].is_number(), undo.changed),
        (true, true, false)
    );
}

#[test]
fn a_path_named_by_a_value_that_is_not_an_object_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/vectors.pdf"));
    engine.open(doc, len);
    let reply = engine.ask(|req| ToEngine::Query {
        req,
        doc,
        query: Query::PathDetails {
            index: 0,
            object: "[]".into(),
        },
        urgent: false,
    });
    assert!(
        matches!(&reply, FromEngine::Error { message, .. } if message == "invalid-argument"),
        "{reply:?}"
    );
}

/// How document `doc` is protected, as the engine's security call answers it.
fn security(engine: &Engine, doc: DocId) -> serde_json::Value {
    let report = edit(engine, doc, &EditCall::Security);
    serde_json::from_str(&report.security.unwrap()).unwrap()
}

/// An encrypted file opened with its open password takes edits (drawn from copies PDFium opens with
/// the kept password), its limits gate the tools until its permissions password is given, and a
/// wrong one changes nothing.
#[test]
fn an_encrypted_document_should_take_edits_and_lift_its_limits_with_the_permissions_password() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("encrypted/r4-aes-128-user.pdf"));
    engine.open(doc, len);
    engine.unlock(doc, "user-pw");
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let turned = edit(&engine, doc, &rotate(&ids[0], 90));
    let before = security(&engine, doc);
    let wrong = engine.ask(|req| ToEngine::Edit {
        req,
        doc,
        call: EditCall::AuthenticateOwner {
            password: Password::new(fixture_password("r4-aes-128-user.pdf", "user")),
        },
    });
    let lifted = edit(
        &engine,
        doc,
        &EditCall::AuthenticateOwner {
            password: Password::new(fixture_password("r4-aes-128-user.pdf", "owner")),
        },
    );
    let after: serde_json::Value = serde_json::from_str(&lifted.security.unwrap()).unwrap();
    assert!(turned.changed);
    assert_eq!(before["info"]["openedWith"], "user");
    assert_eq!(before["needsPassword"], true);
    assert!(matches!(wrong, FromEngine::Error { ref message, .. } if message == "wrong-password"));
    assert_eq!(
        (after["info"]["openedWith"].clone(), after["forbidden"].clone()),
        ("owner".into(), serde_json::json!([]))
    );
}

/// A protect is drawn under the passwords it set, and every save is given entropy, so the saved
/// file is encrypted; cancelling a protect waiting for the save drops it.
#[test]
fn a_protect_should_draw_and_save_encrypted_and_cancel_encryption_should_drop_it() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let protect = EditCall::Apply {
        log: r#"{"v":1,"ops":[{"op":"setEncryption","args":{"user":"user-pw","owner":"owner-pw"}}]}"#.into(),
    };
    edit(&engine, doc, &protect);
    let pending = security(&engine, doc)["pending"].clone();
    edit(&engine, doc, &EditCall::CancelEncryption);
    let cancelled = security(&engine, doc)["pending"].clone();
    edit(&engine, doc, &protect);
    let turned = edit(&engine, doc, &rotate(&ids[0], 90));
    let (_, bytes) = write_and_read(&engine, doc, SaveRequest::default(), 1 << 20);
    assert_eq!((pending, cancelled), ("set".into(), serde_json::Value::Null));
    assert!(turned.changed, "an edit after a protect is drawn under its passwords");
    assert_eq!(lamina_pages(bytes.clone(), Some("user-pw")).len(), 1);
    assert!(laminapdf::Document::open_bytes(bytes, laminapdf::OpenOptions::new()).is_err());
}

/// The page an edit of an encrypted file changed is drawn: PDFium opens the copy with the kept password.
#[test]
#[ignore = "needs the PDFium library: cargo xtask render-golden"]
fn an_edited_page_of_an_encrypted_document_should_draw() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("encrypted/r4-aes-128-user.pdf"));
    engine.open(doc, len);
    engine.unlock(doc, "user-pw");
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    edit(&engine, doc, &rotate(&ids[0], 90));
    let (tile, _) = engine
        .supervisor
        .request(|req| {
            ToEngine::RenderTile(TileRequest {
                req,
                doc,
                page: 0,
                scale: 0.25,
                rotation: ViewRotation::None,
                appearance: TileAppearance::Original,
                x: 0,
                y: 0,
                w: 32,
                h: 32,
                format: TileFormat::Rgba8,
                priority: Priority::Visible,
            })
        })
        .unwrap();
    assert!(
        matches!(tile, FromEngine::Tile { .. }),
        "the edited page wasn't drawn: {tile:?}"
    );
}

/// Save a protected copy… of a signed file: the copy is encrypted, and the document keeps no protect.
#[test]
fn a_protected_copy_should_be_encrypted_and_leave_the_document_unprotected() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("signed/approval.pdf"));
    engine.open(doc, len);
    let request = SaveRequest {
        rewrite: true,
        invalidate_signatures: true,
        ..SaveRequest::default()
    };
    let log = r#"{"v":1,"ops":[{"op":"setEncryption","args":{"user":"user-pw","owner":"owner-pw"}}]}"#.to_owned();
    let copy = written_output(&engine, doc, &SaveCall::CopyWith { log, request });
    assert!(laminapdf::Document::open_bytes(copy.clone(), laminapdf::OpenOptions::new()).is_err());
    assert_eq!(lamina_pages(copy, Some("user-pw")).len(), 1);
    assert_eq!(security(&engine, doc)["pending"], serde_json::Value::Null);
}

/// The answer to `call` on `doc`: the report, or the refusal's code.
fn try_edit(engine: &Engine, doc: DocId, call: &EditCall) -> Result<EditReport, String> {
    match engine.ask(|req| ToEngine::Edit {
        req,
        doc,
        call: call.clone(),
    }) {
        FromEngine::Edited { report, .. } => Ok(*report),
        FromEngine::Error { message, .. } => Err(message),
        other => panic!("expected Edited or Error, got {other:?}"),
    }
}

/// An op log of one op named `op` with `args`.
fn log_of(op: &str, args: &str) -> EditCall {
    EditCall::Apply {
        log: format!(r#"{{"v":1,"ops":[{{"op":"{op}","args":{args}}}]}}"#),
    }
}

/// A file opened without a password whose limits forbid comments and content changes refuses
/// those edits (`edit-forbidden`), takes the page changes it allows, and takes them all once its
/// permissions password is given; a copy with a forbidden change is refused too.
#[test]
fn an_edit_the_files_limits_forbid_should_be_refused_until_the_permissions_password() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("encrypted/written/r6-owner-permissions.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let title = log_of("setMetadata", r#"{"patch":{"title":"Edited"}}"#);
    let comment = log_of("addAnnot", "{}");
    let refused = (try_edit(&engine, doc, &title), try_edit(&engine, doc, &comment));
    let turned = try_edit(&engine, doc, &rotate(&ids[0], 90));
    let EditCall::Apply { log } = title.clone() else {
        panic!("a log")
    };
    let copy = save(
        &engine,
        doc,
        &SaveCall::CopyWith {
            log,
            request: SaveRequest::default(),
        },
    );
    edit(
        &engine,
        doc,
        &EditCall::AuthenticateOwner {
            password: Password::new(written_owner_password()),
        },
    );
    let lifted = try_edit(&engine, doc, &title);
    assert_eq!(
        (refused.0.err(), refused.1.err()),
        (Some("edit-forbidden".to_owned()), Some("edit-forbidden".to_owned()))
    );
    assert!(turned.is_ok(), "rotating is allowed: {turned:?}");
    assert_eq!(copy.err().map(|(_, code)| code), Some("edit-forbidden".to_owned()));
    assert!(lifted.is_ok(), "the permissions password lifts the limits: {lifted:?}");
}

/// Undoing a later protect makes the earlier one again, and a redo makes the later one again: the
/// engine keeps their op logs, so what the next save writes follows the history.
#[test]
fn undoing_a_later_protect_should_keep_the_earlier_one_and_redo_should_bring_it_back() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let first = log_of("setEncryption", r#"{"user":"user-pw"}"#);
    let second = log_of("setEncryption", r#"{"user":"open-pw","owner":"owner-pw"}"#);
    edit(&engine, doc, &first);
    edit(&engine, doc, &second);
    edit(&engine, doc, &EditCall::CancelEncryption);
    let (_, undone) = write_and_read(&engine, doc, SaveRequest::default(), 1 << 20);
    save(&engine, doc, &SaveCall::Drop).unwrap();
    edit(&engine, doc, &EditCall::RedoProtection);
    let (_, redone) = write_and_read(&engine, doc, SaveRequest::default(), 1 << 20);
    assert!(
        !lamina_pages(undone.clone(), Some("user-pw")).is_empty(),
        "the first protect stays"
    );
    assert!(laminapdf::Document::open_bytes(undone, laminapdf::OpenOptions::new().with_password("open-pw")).is_err());
    assert!(
        !lamina_pages(redone, Some("open-pw")).is_empty(),
        "the redo makes the second again"
    );
}

/// The security call says what the protect waiting for the save sets, with whether each password
/// was given and never the password itself.
#[test]
fn the_protect_waiting_for_the_save_should_be_described_without_its_passwords() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    edit(
        &engine,
        doc,
        &log_of(
            "setEncryption",
            r#"{"owner":"owner-pw","permissions":{"print":"none","copy":false}}"#,
        ),
    );
    let report = edit(&engine, doc, &EditCall::Security);
    let text = report.security.unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        json["pendingProtection"],
        serde_json::json!({
            "requireOpen": false,
            "limit": true,
            "permissions": { "print": "none", "copy": false, "fillForms": true, "comment": true, "assemble": true },
            "encryptMetadata": true,
        })
    );
    assert!(!text.contains("owner-pw"));
}

/// `fpdf2.pdf` protected with the permissions password alone, whose limits allow filling in the
/// form and signing and nothing else: it opens with no password, bound by them.
fn fill_only() -> Vec<u8> {
    let mut doc = laminapdf::Document::open_bytes(fixture("corpus/fpdf2.pdf"), laminapdf::OpenOptions::new()).unwrap();
    doc.apply_log(
        r#"{"v":1,"ops":[{"op":"setEncryption","args":{"owner":"owner-pw","permissions":{"comment":false,"assemble":false,"fillForms":true}}}]}"#,
    )
    .unwrap();
    doc.save(&laminapdf::SaveOptions::default().with_entropy_seed([7; 32]))
        .unwrap()
        .bytes
}

/// A file whose limits allow filling in the form and signing refuses a sign that makes a new
/// signature field (creating a field needs bits 4 and 6; bit 9 fills the fields it has).
#[test]
fn a_sign_into_a_new_field_should_be_refused_where_only_filling_is_allowed() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fill_only());
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let sign = log_of(
        "sign",
        &format!(
            r#"{{"target":{{"kind":"newField","page":"{}","rect":{{"x0":0,"y0":0,"x1":100,"y1":40}},"name":"Sig"}},"params":{{"signingTime":"D:20261130120000Z"}}}}"#,
            ids[0]
        ),
    );
    assert_eq!(try_edit(&engine, doc, &sign).err(), Some("edit-forbidden".to_owned()));
}

/// A protect mixed with other ops is refused (`invalid-op`): the webview makes a change of
/// protection a step of its own.
#[test]
fn a_protect_mixed_with_other_ops_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let mixed = EditCall::Apply {
        log: r#"{"v":1,"ops":[{"op":"setMetadata","args":{"patch":{"title":"T"}}},{"op":"setEncryption","args":{"user":"open-pw"}}]}"#.into(),
    };
    assert_eq!(try_edit(&engine, doc, &mixed).err(), Some("invalid-op".to_owned()));
    let report = edit(&engine, doc, &EditCall::Security);
    let security: serde_json::Value = serde_json::from_str(&report.security.unwrap()).unwrap();
    assert_eq!(security["pending"], serde_json::Value::Null);
}

/// The engine keeps at most 64 changes of protection between saves: the next is refused.
#[test]
fn a_65th_protect_before_a_save_should_be_refused() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    let protect = log_of("setEncryption", r#"{"user":"open-pw"}"#);
    for _ in 0..64 {
        edit(&engine, doc, &protect);
    }
    assert_eq!(
        try_edit(&engine, doc, &protect).err(),
        Some("limit-exceeded".to_owned())
    );
}

/// An op log the engine can't read through its own view of the ops (args given as an array,
/// which the core's op log accepts) is refused before anything applies (`invalid-op-log`): no
/// protect slips past the guards, none waits for the save, and no password is kept.
#[test]
fn an_op_log_with_array_args_should_be_refused_before_anything_applies() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("corpus/fpdf2.pdf"));
    engine.open(doc, len);
    for log in [
        r#"{"v":1,"ops":[{"op":"setMetadata","args":[{"title":"T"}]},{"op":"setEncryption","args":{"user":"pw"}}]}"#,
        r#"{"v":1,"ops":[{"op":"setEncryption","args":["open-pw"]}]}"#,
    ] {
        let call = EditCall::Apply { log: log.into() };
        assert_eq!(
            try_edit(&engine, doc, &call).err(),
            Some("invalid-op-log".to_owned()),
            "{log}"
        );
        let EditCall::Apply { log } = call else { panic!("a log") };
        let copy = save(
            &engine,
            doc,
            &SaveCall::CopyWith {
                log,
                request: SaveRequest::default(),
            },
        );
        assert_eq!(copy.err().map(|(_, code)| code), Some("invalid-op-log".to_owned()));
    }
    let report = edit(&engine, doc, &EditCall::Security);
    let security: serde_json::Value = serde_json::from_str(&report.security.unwrap()).unwrap();
    assert_eq!(security["pending"], serde_json::Value::Null);
    // Saved after an edit, the file opens without a password: nothing was protected.
    edit(&engine, doc, &log_of("setMetadata", r#"{"patch":{"title":"After"}}"#));
    let whole = SaveRequest {
        rewrite: true,
        ..SaveRequest::default()
    };
    let (_, saved) = write_and_read(&engine, doc, whole, 1 << 20);
    assert_eq!(lamina_pages(saved, None).len(), 1);
}

/// A fixture's password (`user` or `owner`), as `fixtures/encrypted/passwords.json` lists it.
fn fixture_password(file: &str, which: &str) -> String {
    let listed: serde_json::Value = serde_json::from_slice(&fixture("encrypted/passwords.json")).unwrap();
    listed["files"][file][which].as_str().unwrap().to_owned()
}

/// The permissions password of the files in `fixtures/encrypted/written/`, as its `expected.json` gives it.
fn written_owner_password() -> String {
    let expected: serde_json::Value = serde_json::from_slice(&fixture("encrypted/written/expected.json")).unwrap();
    expected["owner_password"].as_str().unwrap().to_owned()
}

#[test]
fn page_marks_should_list_a_mark_on_each_page_it_was_added_to() {
    let engine = Engine::start();
    let (doc, len) = engine.add(1, fixture("golden/hello.pdf"));
    engine.open(doc, len);
    let FromEngine::PageInfo { ids, .. } = engine.ask(|req| ToEngine::GetPageInfo { req, doc }) else {
        panic!("expected PageInfo");
    };
    let page = &ids[0];
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"addWatermark","args":{{"id":"draft","pages":["{page}"],"mark":{{"text":{{"text":"DRAFT","fonts":["helvetica"],"size":96.0}}}},"modified":"D:20261206120000Z"}}}}]}}"#
    );
    edit(&engine, doc, &EditCall::Apply { log });
    let marks = answer(&engine, doc, &Query::PageMarks);
    let ids: Vec<_> = marks[0]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["id"].as_str())
        .collect();
    assert_eq!(ids, ["draft"], "{marks}");
}
