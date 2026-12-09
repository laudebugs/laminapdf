// The harness page: the viewer over one fixture, and `window.__laminaPerf` (perf/types.ts), which
// perf/run.ts drives with Playwright. Only this page has the hook; the package ships none of it.
// With `?open=<name>` it opens that fixture at once, fetching it while the backend loads, as an
// app does when a file is chosen during startup (the cold scenario).

import pdfiumWasm from "@embedpdf/pdfium/pdfium.wasm?url";
import type { RenderSource } from "@laminapdf/render";
import { initPdfium } from "@laminapdf/render-pdfium";
import { Document, init } from "@laminapdf/sdk";
import { createViewer, type LinkPreviewRequest, ViewerClient, type Zoom } from "@laminapdf/viewer";
import type {
  EditTiming,
  FindTiming,
  HideTiming,
  MemorySample,
  PageEditKind,
  PerfHook,
  Recording,
  RedrawCase,
  RedrawParts,
} from "../types.ts";

const host = document.querySelector<HTMLDivElement>("#viewer");
if (host === null) throw new Error("the page has no #viewer");

async function fixture(name: string): Promise<Blob> {
  const response = await fetch(`./${name}.pdf`);
  if (!response.ok) throw new Error(`fixture ${name}: HTTP ${response.status}`);
  return response.blob();
}

const params = new URLSearchParams(location.search);
const auto = params.get("open");
// `&remote` opens it by its address, with Range requests from the document worker, as the reader
// opens a linked file; otherwise the page fetches it whole, as a file chosen on the device arrives.
const autoFile =
  auto === null
    ? undefined
    : params.has("remote")
      ? Promise.resolve({ url: new URL(`./${auto}.pdf`, location.href).href })
      : fixture(auto);

const client = await ViewerClient.create({ backend: { backend: "pdfium", wasm: pdfiumWasm } });
const viewer = createViewer({ client });
viewer.mount(host);

const frame = () => new Promise<number>((resolve) => requestAnimationFrame(resolve));

/** Resolves once `done()` holds, checking each frame; throws `what` if `limitMs` passes first. */
async function until(done: () => boolean, limitMs: number, what: string): Promise<void> {
  const start = performance.now();
  while (!done()) {
    if (performance.now() - start > limitMs) throw new Error(`${what} within ${limitMs} ms`);
    await frame();
  }
}

const firstPainted = () => {
  const state = viewer.stats().pages[0];
  return state === "low" || state === "sharp";
};

/** Every page in view is sharp (or failed, which also ends its rendering). */
function allSharp(): boolean {
  const { first, last } = viewer.getState().visibleRange;
  const pages = viewer.stats().pages;
  for (let i = first; i <= last; i++) {
    if (pages[i] !== "sharp" && pages[i] !== "error") return false;
  }
  return last >= first;
}

// When the view last scrolled or zoomed, and since when every visible page has been sharp (null
// while one isn't). Checked on each event and each frame, so the moment a page turns sharp is
// caught when `renderstats` reports it, not when the harness next asks.
let lastChange = performance.now();
let sharpSince: number | null = null;
function checkSharp(): void {
  if (!allSharp()) sharpSince = null;
  else sharpSince ??= performance.now();
}
viewer.element.addEventListener("scroll", () => {
  lastChange = performance.now();
  checkSharp();
});
viewer.on("zoomchange", () => {
  lastChange = performance.now();
  checkSharp();
});
viewer.on("renderstats", checkSharp);
function watch(): void {
  checkSharp();
  requestAnimationFrame(watch);
}
requestAnimationFrame(watch);

/** Resolves with the time of the first `renderstats` event at which `done()` holds (now, if it already does). */
function at(done: () => boolean, limitMs: number, what: string): Promise<number> {
  return new Promise((resolve, reject) => {
    if (done()) {
      resolve(performance.now());
      return;
    }
    const timer = setTimeout(() => {
      off();
      reject(new Error(`${what} within ${limitMs} ms`));
    }, limitMs);
    const off = viewer.on("renderstats", () => {
      if (!done()) return;
      clearTimeout(timer);
      off();
      resolve(performance.now());
    });
  });
}

/**
 * Applies `ops` to page `index` and times the call, until the page in view shows what the edit
 * drew (`whenDrawn`, not its render state: an edit that keeps the page's size leaves it "low" with
 * its old pixels at once), and until it is sharp again.
 */
async function timeEdit(index: number, ops: Parameters<typeof viewer.applyEdit>[0]): Promise<EditTiming> {
  const start = performance.now();
  await viewer.applyEdit(ops);
  const applyMs = performance.now() - start;
  const drawn = await Promise.race([
    viewer.whenDrawn(index).then(() => true),
    new Promise<boolean>((resolve) => setTimeout(() => resolve(false), 60_000)),
  ]);
  if (!drawn) throw new Error("the page didn't show the edit within 60000 ms");
  const firstPixels = performance.now();
  const sharp = await at(() => viewer.stats().pages[index] === "sharp", 60_000, "the page wasn't sharp again");
  return { applyMs, firstPixelsMs: firstPixels - start, sharpMs: sharp - start };
}

/** Turns the page in view a quarter, and times the call, its new pixels and sharp again. */
function edit(): Promise<EditTiming> {
  const index = viewer.getState().currentPage;
  const page = client.document?.pages[index];
  if (page === undefined) throw new Error(`page ${index} isn't open`);
  const ops = [{ op: "rotatePage", args: { page: page.id, rotate: (page.rotation + 90) % 360 } }];
  return timeEdit(index, ops as Parameters<typeof viewer.applyEdit>[0]);
}

/**
 * Places a picture on the page in view as page content and times it: the worker adds the object,
 * writes the revision, reopens PDFium from the file with it and the viewer draws the page again.
 */
async function contentEdit(): Promise<EditTiming> {
  const index = viewer.getState().currentPage;
  const page = client.document?.pages[index];
  if (page === undefined) throw new Error(`page ${index} isn't open`);
  const blob = await client.addBlob(await logoBytes());
  return timeEdit(index, [placeLogo(page.id, blob)] as Parameters<typeof viewer.applyEdit>[0]);
}

/** The picture a content edit places, fetched once. */
let logo: Promise<Uint8Array> | undefined;
function logoBytes(): Promise<Uint8Array> {
  logo ??= fetch("./logo.png")
    .then((response) => response.arrayBuffer())
    .then((buffer) => new Uint8Array(buffer));
  return logo;
}

/** Edits made on this page, so each content object's ID is new. */
let placed = 0;

/** The op that places the picture `blob` on page `page`. */
function placeLogo(page: string, blob: string) {
  return {
    op: "addContentObject",
    args: {
      id: `logo-${placed++}`,
      page,
      object: { image: { blob } },
      matrix: [120, 0, 0, 120, 400, 60],
      alt: { text: "A test picture" },
      modified: "D:20261127120000Z",
    },
  };
}

/**
 * How long the SDK takes to write the revision of that edit on fixture `name`, as the worker does
 * it (`saveCopy`, appended revision only): the part of the call that grows with the file, apart
 * from PDFium's reopen. Run in the page, so it doesn't touch the viewer's document.
 */
async function saveCopyMs(name: string): Promise<number> {
  await init();
  const doc = Document.open(new Uint8Array(await (await fixture(name)).arrayBuffer()));
  try {
    const blob = doc.addBlob(await logoBytes());
    doc.apply([placeLogo(doc.pageInfo(0).id, blob)] as Parameters<typeof doc.apply>[0]);
    const start = performance.now();
    doc.saveCopy({ mode: "auto", output: "appendedOnly", invalidateSignatures: true });
    return performance.now() - start;
  } finally {
    doc.free();
  }
}

/** PDFium for `redrawParts`, loaded once: the page's own, apart from the viewer's worker. */
let pdfium: ReturnType<typeof initPdfium> | undefined;

/** The picture `name` (a PNG the harness serves), fetched each time: the large one is only used once. */
async function picture(name: string): Promise<Uint8Array> {
  const response = await fetch(`./${name}.png`);
  if (!response.ok) throw new Error(`picture ${name}: HTTP ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

/**
 * Makes `redraw`'s edits on its fixture, then takes the last redraw apart as the worker makes it
 * (`redraw` and `reopen` in src/worker/edit.ts): the model's copy of every change since the file
 * was opened, then PDFium opening the file followed by that copy, read in place. Each source read
 * is counted and timed, so the bytes handed to PDFium show apart from its parsing.
 */
async function redrawParts({ fixture: name, edits, picture: placed }: RedrawCase): Promise<RedrawParts> {
  await init();
  pdfium ??= initPdfium(pdfiumWasm);
  const backend = await pdfium;
  const file = new Uint8Array(await (await fixture(name)).arrayBuffer());
  const doc = Document.open(file);
  try {
    const page = doc.pageInfo(0).id;
    const copy = () => doc.saveCopy({ mode: "auto", output: "appendedOnly", invalidateSignatures: true });
    // The worker writes a copy after every edit, and only the first hashes the file as last
    // saved. So every edit before the timed one is followed by its untimed copy, as there.
    if (placed !== undefined) {
      doc.apply([placeLogo(page, doc.addBlob(await picture(placed)))] as Parameters<typeof doc.apply>[0]);
      copy();
    }
    const logo = doc.addBlob(await logoBytes());
    for (let i = 1; i < edits; i++) {
      doc.apply([placeLogo(page, logo)] as Parameters<typeof doc.apply>[0]);
      copy();
    }
    doc.apply([placeLogo(page, logo)] as Parameters<typeof doc.apply>[0]);
    const copyStart = performance.now();
    const { bytes, report } = copy();
    const copyMs = performance.now() - copyStart;
    const fullRewrite = report.mode === "fullRewrite";
    const reads = { ms: 0, bytes: 0 };
    const source = countingJoinedSource(fullRewrite ? [bytes] : [file, bytes], reads);
    const openStart = performance.now();
    const opened = backend.open(source);
    const openMs = performance.now() - openStart;
    opened.close();
    return { copyMs, copyBytes: bytes.length, fullRewrite, openMs, readMs: reads.ms, readBytes: reads.bytes };
  } finally {
    doc.free();
  }
}

/**
 * `parts` one after another as one source, with the same view-or-copy reads as `joined` in
 * src/worker/edit.ts: a view where a read falls in one part, a copy only across a part's end. Each
 * read's time and size are added to `reads`. A copy of `joined` rather than an import: the harness
 * page sees only the package's public API, and the worker's helper isn't part of it.
 */
function countingJoinedSource(parts: readonly Uint8Array[], reads: { ms: number; bytes: number }): RenderSource {
  const size = parts.reduce((sum, part) => sum + part.length, 0);
  return {
    size,
    readSync(offset, length) {
      const start = performance.now();
      const end = Math.min(size, offset + length);
      const pieces: Uint8Array[] = [];
      let partStart = 0;
      for (const part of parts) {
        const from = Math.max(offset, partStart);
        const to = Math.min(end, partStart + part.length);
        if (from < to) pieces.push(part.subarray(from - partStart, to - partStart));
        partStart += part.length;
      }
      const out = pieces.length === 1 ? (pieces[0] as Uint8Array) : joinedPieces(pieces);
      reads.ms += performance.now() - start;
      reads.bytes += out.length;
      return out;
    },
  };
}

function joinedPieces(pieces: readonly Uint8Array[]): Uint8Array {
  const out = new Uint8Array(pieces.reduce((sum, piece) => sum + piece.length, 0));
  let at = 0;
  for (const piece of pieces) {
    out.set(piece, at);
    at += piece.length;
  }
  return out;
}

/**
 * Hides the first annotation of the page in view, as a drag does, and times until the part in
 * view is drawn without it; then shows it again and times that (from the bitmap cache).
 */
async function hideAnnotation(): Promise<HideTiming> {
  const index = viewer.getState().currentPage;
  const start = performance.now();
  await viewer.hideAnnotations(index, [0]);
  const hidden = performance.now();
  await viewer.hideAnnotations(index, []);
  return { hideMs: hidden - start, showMs: performance.now() - hidden };
}

/** The page-list edit `kind` at the page in view: the ops, and their label. */
function pageEditOps(kind: PageEditKind, index: number): unknown[] {
  const pages = client.document?.pages ?? [];
  const page = pages[index];
  if (page === undefined) throw new Error(`page ${index} isn't open`);
  if (kind === "delete") return [{ op: "deletePages", args: { pages: [page.id], references: "retarget" } }];
  // The 200 pages after the one in view go to the end, so the pages below it change.
  if (kind === "move") {
    const moved = pages.slice(index + 1, index + 201).map((p) => p.id);
    return [{ op: "movePages", args: { pages: moved, to: "end" } }];
  }
  return [
    {
      op: "insertBlankPages",
      args: { at: { before: page.id }, count: 10, size: { width: page.width, height: page.height }, rotate: 0 },
    },
  ];
}

/** Edits the page list at the page in view and times the call, the visible pages' first new pixels and sharp. */
async function pageEdit(kind: PageEditKind): Promise<EditTiming> {
  const ops = pageEditOps(kind, viewer.getState().currentPage);
  const start = performance.now();
  await viewer.applyEdit(ops as Parameters<typeof viewer.applyEdit>[0]);
  const applyMs = performance.now() - start;
  const visible = () => {
    const { first, last } = viewer.getState().visibleRange;
    const states = viewer.stats().pages;
    const shown: string[] = [];
    for (let page = first; page <= last; page++) shown.push(states[page] ?? "unmounted");
    return shown;
  };
  const firstPixels = await at(
    () => visible().every((s) => s === "low" || s === "sharp"),
    20_000,
    "the pages didn't redraw",
  );
  const sharp = await at(() => visible().every((s) => s === "sharp"), 20_000, "the pages weren't sharp again");
  return { applyMs, firstPixelsMs: firstPixels - start, sharpMs: sharp - start };
}

async function memory(): Promise<MemorySample> {
  const reported = (performance as Performance & { memory?: { usedJSHeapSize: number } }).memory;
  const heap = reported?.usedJSHeapSize ?? null;
  const worker = await client.memory();
  const bitmaps = viewer.stats().cacheBytes;
  let canvases = 0;
  for (const canvas of viewer.element.querySelectorAll("canvas")) canvases += canvas.width * canvas.height * 4;
  const wasm = worker.backend + worker.sdk;
  return { heap, wasm, bitmaps, canvases, total: (heap ?? 0) + wasm + bitmaps + canvases };
}

interface Live {
  readonly frames: number[];
  readonly longTasks: number[];
  last: number | undefined;
  peak: MemorySample | undefined;
  readonly sampler: ReturnType<typeof setInterval>;
}
let live: Live | undefined;

const longTaskApi = PerformanceObserver.supportedEntryTypes.includes("longtask");
if (longTaskApi) {
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) live?.longTasks.push(entry.duration);
  }).observe({ type: "longtask" });
}

function tick(now: number): void {
  if (live === undefined) return;
  if (live.last !== undefined) live.frames.push(now - live.last);
  live.last = now;
  requestAnimationFrame(tick);
}

async function sample(): Promise<void> {
  const reading = await memory();
  if (live !== undefined && (live.peak === undefined || reading.total > live.peak.total)) live.peak = reading;
}

const hook: PerfHook = {
  firstPaintMs: null,
  async open(name) {
    const file = await fixture(name);
    const start = performance.now();
    viewer.open(await client.open(file));
    await until(firstPainted, 60_000, `${name}: the first page didn't paint`);
    return performance.now() - start;
  },
  setZoom: (zoom) => viewer.setZoom(zoom as Zoom),
  async hoverLinks(count) {
    const links = [...viewer.element.querySelectorAll<HTMLElement>("a.lamina-link")]
      .filter((a) => a.getAttribute("aria-label")?.startsWith("Link to page") === true)
      .slice(0, count);
    const times: number[] = [];
    for (const link of links) {
      const asked = new Promise<LinkPreviewRequest>((resolve) => {
        const off = viewer.on("linkpreview", (request) => {
          off();
          resolve(request);
        });
      });
      const at = { bubbles: true, pointerType: "mouse", pointerId: 1 };
      link.dispatchEvent(new PointerEvent("pointerover", at));
      const request = await asked;
      const start = performance.now();
      if (request.shows.kind === "target") await viewer.preview(request.shows.target);
      times.push(performance.now() - start);
      link.dispatchEvent(new PointerEvent("pointerout", { ...at, relatedTarget: viewer.element }));
      viewer.dismissLinkPreview();
    }
    return times;
  },
  find(query) {
    return new Promise<FindTiming>((resolve) => {
      const start = performance.now();
      let firstResultMs: number | null = null;
      const off = viewer.find.subscribe(() => {
        const state = viewer.find.getState();
        if (state.query !== query) return;
        if (firstResultMs === null && state.total > 0) firstResultMs = performance.now() - start;
        if (!state.done) return;
        off();
        resolve({ firstResultMs, fullMs: performance.now() - start, total: state.total });
      });
      viewer.find.find(query);
    });
  },
  goToPage: (index) => viewer.goToPage(index),
  edit,
  contentEdit,
  saveCopyMs,
  redrawParts,
  pageEdit,
  hideAnnotation,
  scroll: () => ({ top: viewer.element.scrollTop, max: viewer.element.scrollHeight - viewer.element.clientHeight }),
  record() {
    live = { frames: [], longTasks: [], last: undefined, peak: undefined, sampler: setInterval(sample, 500) };
    requestAnimationFrame(tick);
  },
  async stop(): Promise<Recording> {
    const done = live;
    if (done === undefined) throw new Error("stop() without record()");
    await sample();
    clearInterval(done.sampler);
    live = undefined;
    return {
      longestFrameMs: Math.max(0, ...done.frames),
      framesOver50: done.frames.filter((ms) => ms > 50).length,
      longTasks: longTaskApi ? done.longTasks : null,
      peakMemory: done.peak ?? (await memory()),
    };
  },
  async untilSharp(limitMs = 20_000) {
    // The view has stopped once nothing moved or zoomed it for 50 ms; then wait for the pages.
    await until(() => performance.now() - lastChange >= 50, limitMs, "the view didn't stop moving");
    await until(() => sharpSince !== null, limitMs, "the visible pages weren't sharp");
    // Pages sharp before the last change (a scroll within sharp pages) took no time.
    return Math.max(0, (sharpSince ?? lastChange) - lastChange);
  },
  memory,
  counters() {
    const { drawsOnUnmounted, aborted, dropped, peakMounted, peakCanvases } = viewer.stats();
    return { drawsOnUnmounted, aborted, dropped, peakMounted, peakCanvases };
  },
};

if (autoFile !== undefined) {
  viewer.open(await client.open(await autoFile));
  await until(firstPainted, 60_000, `${auto}: the first page didn't paint`);
  hook.firstPaintMs = performance.now();
}
globalThis.__laminaPerf = hook;
