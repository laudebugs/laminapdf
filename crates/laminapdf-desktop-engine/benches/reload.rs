//! Times what the desktop does to show an edit to the page in view: the engine writes one appended
//! revision, PDFium (the pinned native build) opens the file with it, and the page is drawn again.
//! The engine runs as the app runs it, under the main process's supervisor, with the document
//! read by position from its file.
//!
//! ```sh
//! cargo xtask desktop-reload [--gate]   # fetches PDFium, runs this, checks the figures
//! # by hand, with PDFium in LAMINA_PDF_PDFIUM_DIR (`cargo xtask fetch-pdfium`):
//! cargo bench -p laminapdf-desktop-engine --bench reload -- [--out target/desktop-reload]
//! ```
//!
//! The files are the ones the web harness measures (`packages/viewer/perf/reload.json`: about 1, 10
//! and 100 MB of text pages with one image of seeded noise each). They are written under `--out`
//! with a recipe stamp, never committed, and written again when the recipe or the size is off.
//! Each file is opened afresh `RUNS` times in a new engine process, and the figure is the median of
//! the time from the edit call until the page in view is drawn again; the desktop has no quick
//! pass, so that is what the web calls the new pixels. The medians go to
//! `<out>/desktop-reload.json`, and the table to `<out>/reload.md`.
//!
//! On the 10 MB file two more cases run, each the median of `RUNS` fresh engines: the
//! twentieth turn in a row, after nineteen that each appended a revision PDFium reads on every
//! later open, and a turn after a 2 MB picture was placed, whose bytes every later save writes
//! again. They go to `desktop-reload.json` as `twentiethMs` and `afterPictureMs`, report-only.
//!
//! The same file then measures a move back over those twenty turns in the History tab, until the
//! page is drawn again: as one walk through the history (`moveOverTwentyMs`, what the app does), and
//! as twenty undos in a row (`twentyUndosMs`, what it did before, each drawing the pages again). Both
//! are report-only.
//!
//! The edit turns the page a quarter, where the web harness places a picture: when this bench was
//! written the engine had no appearance writer and refused `addContentObject`. It has one now
//! (`content-edit`), but a turn writes the same appended revision and reopens PDFium the same way,
//! so the figures stay comparable with the baselines recorded.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "a measuring tool: a panic is a failed run, and its counts are small"
)]

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use laminapdf::{BuildOptions, Builder, Image, PageSize, Pt, RectPt, SaveOptions};
use laminapdf_desktop_protocol::supervisor::{Config, RangeServer, Supervisor};
use laminapdf_desktop_protocol::{
    DocId, EditCall, FromEngine, HistoryWay, Priority, TileAppearance, TileFormat, TileRequest, ToEngine, ViewRotation,
};
use laminapdf_desktop_sandbox::{SandboxConfig, SandboxSpawner, SystemFonts};
use laminapdf_test_fixtures::Rng;
use laminapdf_test_fixtures::image::{Bitmap, write_png};

/// The files and the baselines, shared with the web harness and the gate.
const SHAPES: &str = include_str!("../../../packages/viewer/perf/reload.json");

/// Fresh opens of each file, one edit each: the median is reported.
const RUNS: usize = 3;

/// The file the twentieth edit and the placed picture are measured on, by its size in MB.
const CHAINED_FILE_MB: u64 = 10;

/// Turns in a row in the twentieth-edit case; the last one is timed.
const EDITS_IN_A_ROW: u32 = 20;

/// The placed picture's side in pixels: opaque noise, so about 2 MB of PNG.
const PICTURE_SIDE: u32 = 816;

/// Bumped when the way the files are written changes, so files written by the old way are replaced.
const RECIPE: &str = "v1";

/// The file, read by position.
struct Whole(File);

impl RangeServer for Whole {
    fn read(&self, _: DocId, offset: u64, len: u32) -> io::Result<Vec<u8>> {
        let mut buf = vec![0; len as usize];
        let mut filled = 0;
        while filled < buf.len() {
            let n = read_at(&self.0, &mut buf[filled..], offset + filled as u64)?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        buf.truncate(filled);
        Ok(buf)
    }
}

#[cfg(unix)]
fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, offset)
}

#[cfg(windows)]
fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, offset)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("reload: {message}");
            ExitCode::FAILURE
        }
    }
}

/// One file to measure, from `reload.json`.
struct Shape {
    megabytes: u64,
    pages: u32,
    side: u32,
}

/// Writes the file for `shape` to `path` unless a file written by this recipe, of about the size
/// the shape promises, is there already.
fn write_file(path: &Path, shape: &Shape) -> Result<(), String> {
    let stamp = path.with_extension("recipe");
    let recipe = format!("{RECIPE} {} {}", shape.pages, shape.side);
    // A page's noise image is side × side × 3 bytes that Flate can't shrink.
    let expected = u64::from(shape.pages) * u64::from(shape.side) * u64::from(shape.side) * 3;
    let complete = fs::metadata(path).is_ok_and(|m| m.len() >= expected);
    if complete && fs::read_to_string(&stamp).is_ok_and(|text| text == recipe) {
        return Ok(());
    }
    let mut rng = Rng::new(0x1a31_7a00 + u64::from(shape.side));
    let mut builder = Builder::new(BuildOptions::default());
    let side = shape.side;
    let mut rgba = vec![255_u8; (side * side * 4) as usize];
    for index in 0..shape.pages {
        for [r, g, b, _] in rgba.as_chunks_mut::<4>().0 {
            let [x, y, z, ..] = rng.next_u64().to_le_bytes();
            (*r, *g, *b) = (x, y, z);
        }
        let image = Image::rgba(side, side, &rgba).map_err(|e| e.to_string())?;
        let mut page = builder.page(PageSize::A4);
        let at = RectPt::from_xywh(Pt::new(56.0), Pt::new(96.0), Pt::new(160.0), Pt::new(160.0));
        page.surface().image(&image, at);
        page.finish().map_err(|e| format!("page {index}: {e}"))?;
    }
    let mut doc = builder.finish().map_err(|e| e.to_string())?;
    let saved = doc.save(&SaveOptions::default()).map_err(|e| e.to_string())?;
    if (saved.bytes.len() as u64) < expected {
        return Err(format!(
            "{}: {} bytes, fewer than the images hold",
            path.display(),
            saved.bytes.len()
        ));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(path, &saved.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    fs::write(&stamp, recipe).map_err(|e| format!("{}: {e}", stamp.display()))
}

/// The page in view drawn at the app's default zoom, as one tile: the first 1,280 × 800 pixels.
fn tile(engine: &Supervisor, doc: DocId) -> Result<(), String> {
    let (reply, _) = engine
        .request(|req| {
            ToEngine::RenderTile(TileRequest {
                req,
                doc,
                page: 0,
                scale: 1.5,
                rotation: ViewRotation::None,
                appearance: TileAppearance::Original,
                x: 0,
                y: 0,
                w: 892,
                h: 800,
                format: TileFormat::Rgba8,
                priority: Priority::Visible,
            })
        })
        .map_err(|e| e.to_string())?;
    match reply {
        FromEngine::Tile { .. } => Ok(()),
        other => Err(format!("the tile: {other:?}")),
    }
}

/// An engine running on `file`, opened, with page 1's id kept and page 1 drawn.
struct Opened {
    engine: Supervisor,
    doc: DocId,
    first_page: String,
}

fn open(engine_path: &Path, file: &Path) -> Result<Opened, String> {
    let handle = File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let len = handle.metadata().map_err(|e| e.to_string())?.len();
    let spawner = SandboxSpawner::new(
        engine_path.to_path_buf(),
        Vec::new(),
        SandboxConfig::default(),
        |line| {
            eprintln!("engine: {line}");
        },
    );
    let config = Config {
        fonts: Some(Arc::new(SystemFonts::scan())),
        ..Config::default()
    };
    let engine =
        Supervisor::start(Box::new(spawner), Arc::new(Whole(handle)), config, |_, _| {}).map_err(|e| e.to_string())?;
    let doc = DocId(1);
    engine
        .request(|req| ToEngine::OpenDocument { req, doc, len })
        .map_err(|e| e.to_string())?;
    let (pages, _) = engine
        .request(|req| ToEngine::GetPageInfo { req, doc })
        .map_err(|e| e.to_string())?;
    let FromEngine::PageInfo { ids, .. } = pages else {
        return Err("no page info".to_owned());
    };
    tile(&engine, doc)?;
    let first_page = ids.into_iter().next().ok_or("the file has no pages")?;
    Ok(Opened {
        engine,
        doc,
        first_page,
    })
}

/// Applies `log` and returns the ms the call took.
fn apply(opened: &Opened, log: &str) -> Result<f64, String> {
    edit(opened, EditCall::Apply { log: log.to_owned() })
}

/// Makes edit `call` and returns the ms it took.
fn edit(opened: &Opened, call: EditCall) -> Result<f64, String> {
    let start = Instant::now();
    let (edited, _) = opened
        .engine
        .request(|req| ToEngine::Edit {
            req,
            doc: opened.doc,
            call,
        })
        .map_err(|e| e.to_string())?;
    if !matches!(edited, FromEngine::Edited { .. }) {
        return Err(format!("the edit: {edited:?}"));
    }
    Ok(start.elapsed().as_secs_f64() * 1000.0)
}

/// Turns page 1 to `degrees` and draws it again: the ms the edit call took and the ms until the
/// page was drawn, both from the call.
fn turn(opened: &Opened, degrees: u32) -> Result<(f64, f64), String> {
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"rotatePage","args":{{"page":"{}","rotate":{degrees}}}}}]}}"#,
        opened.first_page
    );
    let start = Instant::now();
    let call = apply(opened, &log)?;
    tile(&opened.engine, opened.doc)?;
    Ok((call, start.elapsed().as_secs_f64() * 1000.0))
}

/// One run on `file`: a new engine, the file opened and the page drawn, then the edit. Returns the
/// ms the edit call took and the ms until the page was drawn again, both from the call.
fn measure(engine_path: &Path, file: &Path) -> Result<(f64, f64), String> {
    let opened = open(engine_path, file)?;
    let figures = turn(&opened, 90)?;
    opened.engine.shutdown();
    Ok(figures)
}

/// `EDITS_IN_A_ROW` turns of page 1 in one engine: the ms until the last one was drawn.
fn twentieth(engine_path: &Path, file: &Path) -> Result<f64, String> {
    let opened = open(engine_path, file)?;
    let drawn = turn_in_a_row(&opened)?;
    opened.engine.shutdown();
    Ok(drawn)
}

/// Turns page 1 `EDITS_IN_A_ROW` times, each turn a step of the history: the ms until the last
/// one was drawn.
fn turn_in_a_row(opened: &Opened) -> Result<f64, String> {
    let mut drawn = 0.0;
    for edit in 1..=EDITS_IN_A_ROW {
        // A quarter further each time, so every turn changes the page.
        (_, drawn) = turn(opened, edit % 4 * 90)?;
    }
    Ok(drawn)
}

/// How a move back over every turn goes to the engine.
#[derive(Clone, Copy)]
enum Move {
    /// One walk through the history, which draws the pages once.
    Walk,
    /// One undo per step, each drawing the pages again.
    Undos,
}

/// `EDITS_IN_A_ROW` turns of page 1, then a move back over all of them made as `how` says: the ms
/// from the move until the page was drawn again.
fn move_back(engine_path: &Path, file: &Path, how: Move) -> Result<f64, String> {
    let opened = open(engine_path, file)?;
    turn_in_a_row(&opened)?;
    let start = Instant::now();
    match how {
        Move::Walk => {
            edit(
                &opened,
                EditCall::Walk {
                    way: HistoryWay::Undo,
                    steps: EDITS_IN_A_ROW,
                },
            )?;
        }
        Move::Undos => {
            for _ in 0..EDITS_IN_A_ROW {
                edit(&opened, EditCall::Undo)?;
            }
        }
    }
    tile(&opened.engine, opened.doc)?;
    let drawn = start.elapsed().as_secs_f64() * 1000.0;
    opened.engine.shutdown();
    Ok(drawn)
}

/// `picture` (PNG bytes) placed on page 1, then a turn: the ms until the page was drawn after it.
fn after_picture(engine_path: &Path, file: &Path, picture: &[u8]) -> Result<f64, String> {
    let opened = open(engine_path, file)?;
    let (reply, _) = opened
        .engine
        .request_with_payload(|req| ToEngine::AddBlob { req, doc: opened.doc }, picture)
        .map_err(|e| e.to_string())?;
    let FromEngine::BlobAdded { blob, .. } = reply else {
        return Err(format!("the picture: {reply:?}"));
    };
    let log = format!(
        r#"{{"v":1,"ops":[{{"op":"addContentObject","args":{{"id":"pic","page":"{}","object":{{"image":{{"blob":"{blob}"}}}},"matrix":[200,0,0,200,300,500],"alt":"decorative","modified":"D:20261207120000Z"}}}}]}}"#,
        opened.first_page
    );
    apply(&opened, &log)?;
    tile(&opened.engine, opened.doc)?;
    let (_, drawn) = turn(&opened, 90)?;
    opened.engine.shutdown();
    Ok(drawn)
}

/// A PNG of `PICTURE_SIDE` square opaque noise, written under `out` and read back.
fn picture(out: &Path) -> Result<Vec<u8>, String> {
    let mut rng = Rng::new(0x2b0b);
    let mut rgba = vec![255_u8; (PICTURE_SIDE * PICTURE_SIDE * 4) as usize];
    for [r, g, b, _] in rgba.as_chunks_mut::<4>().0 {
        let [x, y, z, ..] = rng.next_u64().to_le_bytes();
        (*r, *g, *b) = (x, y, z);
    }
    let path = out.join("picture.png");
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    write_png(
        &path,
        &Bitmap {
            width: PICTURE_SIDE,
            height: PICTURE_SIDE,
            rgba,
        },
    );
    fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn run() -> Result<(), String> {
    let out = out_dir()?;
    let engine = PathBuf::from(env!("CARGO_BIN_EXE_laminapdf-desktop-engine"));
    let shapes: serde_json::Value = serde_json::from_str(SHAPES).map_err(|e| e.to_string())?;
    let files = shapes["files"].as_array().ok_or("reload.json has no files")?;
    let mut medians = serde_json::Map::new();
    let mut chained = None;
    let mut table =
        String::from("| File | Pages | Edit call (ms) | Page drawn again (ms) |\n| --- | --- | --- | --- |\n");
    for file in files {
        let shape = Shape {
            megabytes: file["megabytes"].as_u64().ok_or("a file has no megabytes")?,
            pages: file["pages"].as_u64().ok_or("a file has no pages")? as u32,
            side: file["side"].as_u64().ok_or("a file has no side")? as u32,
        };
        let path = out.join(format!("reload-{}mb.pdf", shape.megabytes));
        write_file(&path, &shape)?;
        let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
        let (mut calls, mut drawn) = (Vec::new(), Vec::new());
        for _ in 0..RUNS {
            let (call, shown) = measure(&engine, &path)?;
            calls.push(call);
            drawn.push(shown);
        }
        let (call, shown) = (median(&mut calls), median(&mut drawn));
        let _ = writeln!(
            table,
            "| {} MB ({:.1} MiB) | {} | {call:.0} | {shown:.0} |",
            shape.megabytes,
            size as f64 / 1_048_576.0,
            shape.pages,
        );
        medians.insert(shape.megabytes.to_string(), serde_json::json!(shown));
        if shape.megabytes == CHAINED_FILE_MB {
            chained = Some(path);
        }
    }
    let chained = chained.ok_or(format!("reload.json has no {CHAINED_FILE_MB} MB file"))?;
    let png = picture(&out)?;
    let (mut twentieths, mut after, mut walks, mut undos) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for _ in 0..RUNS {
        twentieths.push(twentieth(&engine, &chained)?);
        after.push(after_picture(&engine, &chained, &png)?);
        walks.push(move_back(&engine, &chained, Move::Walk)?);
        undos.push(move_back(&engine, &chained, Move::Undos)?);
    }
    let (twentieth_ms, after_picture_ms) = (median(&mut twentieths), median(&mut after));
    let (walk_ms, undos_ms) = (median(&mut walks), median(&mut undos));
    let _ = writeln!(
        table,
        "\n{CHAINED_FILE_MB} MB file, page drawn again: the twentieth turn in a row {twentieth_ms:.0} ms; \
         a turn after a {:.1} MiB picture was placed {after_picture_ms:.0} ms",
        png.len() as f64 / 1_048_576.0
    );
    let _ = writeln!(
        table,
        "\n{CHAINED_FILE_MB} MB file, a move back over {EDITS_IN_A_ROW} steps until the page is drawn again: \
         one walk {walk_ms:.0} ms; {EDITS_IN_A_ROW} undos in a row {undos_ms:.0} ms"
    );
    print!("{table}");
    fs::write(out.join("reload.md"), &table).map_err(|e| e.to_string())?;
    let json = serde_json::json!({
        "medianMs": medians,
        "twentiethMs": twentieth_ms,
        "afterPictureMs": after_picture_ms,
        "moveOverTwentyMs": walk_ms,
        "twentyUndosMs": undos_ms,
    });
    fs::write(out.join("desktop-reload.json"), format!("{json:#}\n")).map_err(|e| e.to_string())?;
    Ok(())
}

/// `--out DIR` (default `target/desktop-reload`); `cargo bench` also passes `--bench`.
fn out_dir() -> Result<PathBuf, String> {
    let mut out = PathBuf::from("target/desktop-reload");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bench" => {}
            "--out" => out = PathBuf::from(args.next().ok_or("--out needs a value")?),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    Ok(out)
}
