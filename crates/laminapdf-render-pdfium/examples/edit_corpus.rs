//! The edit corpus (E7j; ADR 0022 §5–6): real documents with a scripted edit, whose rendered
//! pages must stay the same everywhere but where the edit changed them. `cargo xtask
//! edit-corpus` runs this once per file, under a time limit, so a hang or a crash costs one
//! file.
//!
//! - `edit_corpus generate <file.pdf> <script.json>` picks one edit of each kind the file
//!   allows (a text run one character shorter, an image replaced, a path recoloured, an
//!   object deleted), writes them as an ADR 0006 op log and prints the outcome as JSON.
//! - `edit_corpus check <file.pdf> <script.json> [saved.pdf]` replays the log, saves, reopens the
//!   copy and renders the edited pages before and after in PDFium and hayro at 96 dpi. Outside
//!   the old and new boxes of the objects the edit changed, grown by 2 px, the two renders must
//!   match; so must every page the edit didn't touch (the first three are checked). It prints
//!   the outcome as JSON; `qpdf --check` runs on the copy when `qpdf` is on the path.
//!
//! - `edit_corpus objects <file.pdf> <page>` lists a page's objects and text runs with their
//!   boxes and why any is read-only: what to look at when a check fails.
//!
//! Needs `LAMINA_PDF_PDFIUM_DIR` (`cargo xtask fetch-pdfium`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a tool: a panic is a failed run; pixel coordinates are small"
)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use laminapdf::{
    AnnotColor, ContentEdit, ContentObjectKind, ContentTextRun, Document, EditContent, EditText, NotEditable, Op,
    OpLog, OpenOptions, PageObject, PaintSetting, RectPt, SaveOptions,
};
use laminapdf_render::{RenderBackend, RenderOpenOptions, RenderRequest};
use serde_json::{Value, json};

/// Pages searched for something to edit, from the first.
const SEARCH_PAGES: u32 = 5;
/// Untouched pages compared before and after.
const OTHER_PAGES: u32 = 3;
/// Per-channel difference that counts as a changed pixel (rounding).
const TOLERANCE: u8 = 2;
/// Pixels around an edited object's box that may change (anti-aliasing).
const SLOP_PX: f64 = 2.0;
/// Randomness for saving an encrypted file, fixed so a save is the same every time.
const ENTROPY: [u8; 32] = [7; 32];
/// Points to pixels at the render resolution.
const PX_PER_PT: f64 = 96.0 / 72.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["generate", pdf, script] => generate(Path::new(pdf), Path::new(script)),
        ["objects", pdf, page] => objects(Path::new(pdf), page.parse().unwrap()),
        ["check", pdf, script] => check(Path::new(pdf), Path::new(script), None),
        ["check", pdf, script, saved] => check(Path::new(pdf), Path::new(script), Some(Path::new(saved))),
        _ => {
            panic!(
                "usage: edit_corpus generate <file.pdf> <script.json> | objects <file.pdf> <page> | check <file.pdf> <script.json> [saved.pdf]"
            )
        }
    };
    println!("{out}");
}

/// A replacement picture: eight pixels square, magenta, the same bytes every time (an op log
/// names a blob by the digest of its bytes).
fn replacement_png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 8, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[255, 0, 255].repeat(64)).unwrap();
    writer.finish().unwrap();
    out
}

/// A page's objects and runs, as the editor sees them.
fn objects(pdf: &Path, index: u32) -> Value {
    let doc = open(std::fs::read(pdf).unwrap()).unwrap();
    let boxed = |b: Option<RectPt>| b.map(|b| [b.x0.get(), b.y0.get(), b.x1.get(), b.y1.get()]);
    let objects: Vec<Value> = doc.content_objects(index).unwrap().iter().map(|o| {
        json!({ "ordinal": o.object.ordinal, "kind": format!("{:?}", o.kind), "box": boxed(o.bounds), "readOnly": o.read_only.map(NotEditable::as_str) })
    }).collect();
    let runs: Vec<Value> = doc.text_runs(index).unwrap().iter().map(|r| {
        json!({ "object": r.run.object.ordinal, "text": r.text, "box": boxed(Some(r.bounds)), "font": r.font_name, "readOnly": r.read_only.map(NotEditable::as_str) })
    }).collect();
    json!({ "objects": objects, "runs": runs })
}

/// What the file lets us edit, and why not where it doesn't: the reasons objects and runs gave.
#[derive(Default)]
struct Found {
    ops: Vec<Op>,
    kinds: Vec<&'static str>,
    reasons: Vec<String>,
}

fn open(bytes: Vec<u8>) -> Result<Document, String> {
    Document::open_bytes(bytes, OpenOptions::new()).map_err(|e| e.code().to_owned())
}

fn generate(pdf: &Path, script: &Path) -> Value {
    let mut doc = match open(std::fs::read(pdf).unwrap()) {
        Ok(doc) => doc,
        Err(code) => return json!({ "status": "refused", "reasons": [code] }),
    };
    let blob = doc.add_blob(replacement_png());
    let pages = match doc.page_count() {
        Ok(pages) => pages,
        Err(e) => return json!({ "status": "refused", "reasons": [e.code()] }),
    };
    let found = (0..pages.min(SEARCH_PAGES))
        .map(|i| pick(&doc, i, blob))
        .max_by_key(|f| f.kinds.len())
        .unwrap_or_default();
    if found.kinds.is_empty() {
        let reasons = distinct(found.reasons);
        let reasons = if reasons.is_empty() {
            vec!["nothing-to-edit".to_owned()]
        } else {
            reasons
        };
        return json!({ "status": "refused", "reasons": reasons });
    }
    let log = serde_json::to_string_pretty(&OpLog::new(found.ops)).unwrap();
    std::fs::write(script, log + "\n").unwrap();
    json!({ "status": "scripted", "edits": found.kinds })
}

/// The edits page `index` allows: the first usable text run, image and path, and one more
/// object to delete. The text edit goes first: it rewrites one object and moves no ordinal.
fn pick(doc: &Document, index: u32, blob: laminapdf::BlobId) -> Found {
    let Ok(info) = doc.page_info(index) else {
        return Found::default();
    };
    let page = info.id;
    let (objects, runs) = (
        doc.content_objects(index).unwrap_or_default(),
        doc.text_runs(index).unwrap_or_default(),
    );
    let mut found = Found::default();
    found.reasons.extend(
        objects
            .iter()
            .filter_map(|o| o.read_only)
            .map(|r| r.as_str().to_owned()),
    );
    found
        .reasons
        .extend(runs.iter().filter_map(|r| r.read_only).map(|r| r.as_str().to_owned()));
    let mut used = Vec::new();
    if let Some(run) = runs.iter().find(|r| usable_run(r)) {
        let shorter: String = run.text.chars().skip(1).collect();
        found.ops.push(EditText::new(page.clone(), run.run, shorter).into());
        found.kinds.push("text");
        used.push(run.run.object.ordinal);
    }
    let mut edits = Vec::new();
    let mut take = |kind: ContentObjectKind, name: &'static str, edit: &dyn Fn(&PageObject) -> ContentEdit| {
        let o = objects
            .iter()
            .find(|o| o.kind == kind && usable(o) && !used.contains(&o.object.ordinal));
        if let Some(o) = o {
            used.push(o.object.ordinal);
            edits.push(edit(o));
            found.kinds.push(name);
        }
    };
    take(ContentObjectKind::Image, "image", &|o| ContentEdit::ReplaceImage {
        object: o.object,
        blob,
    });
    take(ContentObjectKind::Path, "path", &|o| ContentEdit::SetPaint {
        object: o.object,
        fill: Some(PaintSetting::Colour(AnnotColor::Rgb(1.0, 0.0, 0.0))),
        stroke: None,
        line: None,
    });
    let spare = objects.iter().find(|o| usable(o) && !used.contains(&o.object.ordinal));
    if let Some(o) = spare {
        edits.push(ContentEdit::Delete { object: o.object });
        found.kinds.push("delete");
    }
    if !edits.is_empty() {
        found.ops.push(EditContent::new(page, edits).into());
    }
    found
}

fn usable(o: &PageObject) -> bool {
    o.read_only.is_none()
        && o.bounds
            .is_some_and(|b| b.x1.get() > b.x0.get() && b.y1.get() > b.y0.get())
}

fn usable_run(r: &ContentTextRun) -> bool {
    // A run with an unmapped glyph (U+FFFD) can't be typed back: asking for it is refused.
    r.read_only.is_none()
        && r.text.chars().count() >= 4
        && !r.text.starts_with(char::is_whitespace)
        && !r.text.contains('\u{FFFD}')
}

fn distinct(mut reasons: Vec<String>) -> Vec<String> {
    reasons.sort();
    reasons.dedup();
    reasons
}

fn check(pdf: &Path, script: &Path, keep: Option<&Path>) -> Value {
    let before_bytes = std::fs::read(pdf).unwrap();
    let mut doc = match open(before_bytes.clone()) {
        Ok(doc) => doc,
        Err(code) => return json!({ "status": "refused", "reasons": [code] }),
    };
    doc.add_blob(replacement_png());
    let log = std::fs::read_to_string(script).unwrap();
    let named = named_objects(&serde_json::from_str(&log).unwrap());
    let edited = match doc.apply_log(&log) {
        Ok(edited) => edited,
        Err(e) => return json!({ "status": "refused", "reasons": [format!("apply: {}", e.code())] }),
    };
    let after_bytes = match doc.save(&SaveOptions::new().with_entropy_seed(ENTROPY)) {
        Ok(saved) => saved.bytes,
        Err(e) => return json!({ "status": "refused", "reasons": [format!("save: {}", e.code())] }),
    };
    if let Some(path) = keep {
        std::fs::write(path, &after_bytes).unwrap();
    }
    let pages: Vec<u32> = edited
        .touched_pages
        .iter()
        .filter_map(|id| doc.page_by_id(id).ok().map(|p| p.index))
        .collect();
    verdict(&before_bytes, &after_bytes, &pages, &named)
}

/// Compares the renders and the structure of the file before and after, and names the outcome.
fn verdict(before: &[u8], after: &[u8], pages: &[u32], named: &[(u32, u64)]) -> Value {
    let (b, a) = (open(before.to_vec()).unwrap(), open(after.to_vec()));
    let Ok(a) = a else {
        return json!({ "status": "fail", "reasons": [format!("reopen: {}", a.err().unwrap())] });
    };
    let mut reasons = Vec::new();
    if a.page_count() != b.page_count() {
        reasons.push("page-count".to_owned());
    }
    let mut renderers = BTreeMap::new();
    for backend in common::backends() {
        let result = compare(backend.as_ref(), (&b, before), (&a, after), pages, named);
        if result["status"] == "fail" {
            reasons.push(format!(
                "{}: {}",
                backend.name(),
                result["why"].as_str().unwrap_or("differs")
            ));
        }
        renderers.insert(backend.name().to_owned(), result);
    }
    let qpdf = qpdf_verdict(before, after);
    if qpdf["status"] == "fail" {
        reasons.push("qpdf".to_owned());
    }
    let status = if reasons.is_empty() { "pass" } else { "fail" };
    let visible = renderers.values().any(|r| r["changed"].as_u64().unwrap_or(0) > 0);
    json!({ "status": status, "reasons": reasons, "visible": visible, "pages": pages, "renderers": renderers, "qpdf": qpdf })
}

type Side<'a> = (&'a Document, &'a [u8]);

/// One renderer's verdict: the edited pages differ only inside the masks, the others not at all.
fn compare(backend: &dyn RenderBackend, before: Side, after: Side, pages: &[u32], named: &[(u32, u64)]) -> Value {
    let opts = RenderOpenOptions::new();
    let Ok(was) = common::open(backend, before.1.to_vec(), &opts) else {
        return json!({ "status": "skipped", "why": "the original didn't open" });
    };
    let now = match common::open(backend, after.1.to_vec(), &opts) {
        Ok(doc) => doc,
        Err(e) => return json!({ "status": "fail", "why": format!("the edited copy didn't open: {e}") }),
    };
    let req = |i: u32| RenderRequest::page(i, common::DPI / 72.0);
    let (mut changed, mut outside, mut others) = (0, 0, 0);
    let mut stray_box: Option<[u32; 4]> = None;
    let mut mask_boxes: Vec<[f64; 4]> = Vec::new();
    for &i in pages {
        let Ok(old) = common::render(was.as_ref(), &req(i)) else {
            return json!({ "status": "skipped", "why": "the original page didn't render" });
        };
        let Ok(new) = common::render(now.as_ref(), &req(i)) else {
            return json!({ "status": "fail", "why": "the edited page didn't render" });
        };
        let masks = masks(before.0, after.0, i, named);
        mask_boxes.extend(
            masks.iter().map(|b| {
                [b.x0.get(), b.y0.get(), b.x1.get(), b.y1.get()].map(|v| (v * PX_PER_PT * 10.0).round() / 10.0)
            }),
        );
        let pixels = differing(&old, &new);
        changed += pixels.len();
        let strays: Vec<_> = pixels.iter().copied().filter(|&p| !inside(&masks, p)).collect();
        outside += strays.len();
        for &(x, y) in &strays {
            let [x0, y0, x1, y1] = stray_box.get_or_insert([x, y, x, y]);
            (*x0, *y0, *x1, *y1) = ((*x0).min(x), (*y0).min(y), (*x1).max(x), (*y1).max(y));
        }
        if !strays.is_empty() {
            dump(backend.name(), i, [&old, &new], &strays, &masks);
        }
    }
    for i in untouched(was.page_count(), pages) {
        if let (Ok(old), Ok(new)) = (
            common::render(was.as_ref(), &req(i)),
            common::render(now.as_ref(), &req(i)),
        ) {
            others += differing(&old, &new).len();
        }
    }
    let status = if outside == 0 && others == 0 { "ok" } else { "fail" };
    let why = if outside > 0 {
        "pixels changed outside the edited boxes"
    } else {
        "an untouched page changed"
    };
    json!({ "status": status, "why": why, "changed": changed, "outside": outside, "others": others, "strayBox": stray_box, "masks": mask_boxes })
}

/// With `EDIT_CORPUS_DIFFS=<dir>` set, writes what a failing page looked like: the render before
/// and after, and the after with the stray pixels green and the masks outlined in blue.
fn dump(backend: &str, page: u32, [old, new]: [&common::Bitmap; 2], strays: &[(u32, u32)], masks: &[RectPt]) {
    let Some(dir) = std::env::var_os("EDIT_CORPUS_DIFFS") else {
        return;
    };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let mut marked = common::Bitmap {
        width: new.width,
        height: new.height,
        rgba: new.rgba.clone(),
    };
    let mut paint = |x: u32, y: u32, rgb: [u8; 3]| {
        if x < marked.width && y < marked.height {
            let i = ((y * marked.width + x) * 4) as usize;
            marked.rgba[i..i + 3].copy_from_slice(&rgb);
        }
    };
    for b in masks {
        let (x0, y0) = ((b.x0.get() * PX_PER_PT) as u32, (b.y0.get() * PX_PER_PT) as u32);
        let (x1, y1) = ((b.x1.get() * PX_PER_PT) as u32, (b.y1.get() * PX_PER_PT) as u32);
        for x in x0..=x1 {
            paint(x, y0, [0, 0, 255]);
            paint(x, y1, [0, 0, 255]);
        }
        for y in y0..=y1 {
            paint(x0, y, [0, 0, 255]);
            paint(x1, y, [0, 0, 255]);
        }
    }
    for &(x, y) in strays {
        paint(x, y, [0, 200, 0]);
    }
    for (name, bitmap) in [("before", old), ("after", new), ("marked", &marked)] {
        laminapdf_test_fixtures::image::write_png(&dir.join(format!("{backend}-p{}-{name}.png", page + 1)), bitmap);
    }
}

/// The first few pages the edit didn't touch.
fn untouched(count: u32, touched: &[u32]) -> Vec<u32> {
    (0..count)
        .filter(|i| !touched.contains(i))
        .take(OTHER_PAGES as usize)
        .collect()
}

/// The boxes of what the edit touched on page `index`: the objects the script names, as they were
/// (a paint edit changes the colour operators before a path and leaves the path's own bytes, and
/// so its hash, as they were), and the objects that are in only one of the two versions: what the
/// edit removed, changed or added.
fn masks(before: &Document, after: &Document, index: u32, named: &[(u32, u64)]) -> Vec<RectPt> {
    let (b, a) = (
        before.content_objects(index).unwrap_or_default(),
        after.content_objects(index).unwrap_or_default(),
    );
    let named = b.iter().filter(|o| named.contains(&(o.object.ordinal, o.object.hash)));
    named
        .chain(unmatched(&b, &a))
        .chain(unmatched(&a, &b))
        .filter_map(|o| o.bounds)
        .collect()
}

/// Every object reference (`{ "ordinal": …, "hash": "…" }`) an op log holds.
fn named_objects(log: &Value) -> Vec<(u32, u64)> {
    match log {
        Value::Object(map) => match (
            map.get("ordinal").and_then(Value::as_u64),
            map.get("hash").and_then(Value::as_str),
        ) {
            (Some(ordinal), Some(hash)) => {
                vec![(ordinal as u32, u64::from_str_radix(hash, 16).unwrap())]
            }
            _ => map.values().flat_map(named_objects).collect(),
        },
        Value::Array(items) => items.iter().flat_map(named_objects).collect(),
        _ => Vec::new(),
    }
}

/// The objects of `these` whose bytes (by hash) `others` doesn't have as often.
fn unmatched<'a>(these: &'a [PageObject], others: &[PageObject]) -> impl Iterator<Item = &'a PageObject> {
    let mut available: BTreeMap<u64, usize> = BTreeMap::new();
    for o in others {
        *available.entry(o.object.hash).or_default() += 1;
    }
    these.iter().filter(move |o| match available.get_mut(&o.object.hash) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    })
}

/// The pixels that differ by more than a rounding step, as (x, y); a changed size is every pixel.
fn differing(old: &common::Bitmap, new: &common::Bitmap) -> Vec<(u32, u32)> {
    if (old.width, old.height) != (new.width, new.height) {
        return vec![(0, 0)];
    }
    let mut out = Vec::new();
    for y in 0..old.height {
        for x in 0..old.width {
            let i = ((y * old.width + x) * 4) as usize;
            if (0..4).any(|c| old.rgba[i + c].abs_diff(new.rgba[i + c]) > TOLERANCE) {
                out.push((x, y));
            }
        }
    }
    out
}

/// Whether the pixel lies in one of the boxes (page points, top left), grown by [`SLOP_PX`].
fn inside(boxes: &[RectPt], (x, y): (u32, u32)) -> bool {
    let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    boxes.iter().any(|b| {
        let (x0, y0) = (b.x0.get() * PX_PER_PT - SLOP_PX, b.y0.get() * PX_PER_PT - SLOP_PX);
        let (x1, y1) = (b.x1.get() * PX_PER_PT + SLOP_PX, b.y1.get() * PX_PER_PT + SLOP_PX);
        x >= x0 && x <= x1 && y >= y0 && y <= y1
    })
}

/// `qpdf --check` on both files: the edit fails it only by turning a file qpdf accepts into one it
/// rejects (exit 2). Skipped when `qpdf` isn't installed.
fn qpdf_verdict(before: &[u8], after: &[u8]) -> Value {
    let dir = std::env::temp_dir().join(format!("edit-corpus-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |name: &str, bytes: &[u8]| -> Option<i32> {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        Command::new("qpdf")
            .arg("--check")
            .arg(&path)
            .output()
            .ok()?
            .status
            .code()
    };
    let (was, now) = (run("before.pdf", before), run("after.pdf", after));
    std::fs::remove_dir_all(&dir).unwrap();
    match (was, now) {
        (Some(was), Some(now)) => {
            let broke = now == 2 && was != 2;
            json!({ "status": if broke { "fail" } else { "ok" }, "before": was, "after": now })
        }
        _ => json!({ "status": "skipped", "why": "qpdf isn't installed" }),
    }
}
