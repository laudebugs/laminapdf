// What the harness page (page/main.ts) gives the runner (run.ts) through `globalThis.__laminaPerf`.

import type { FixtureName, PictureName } from "./fixtures.ts";

declare global {
  /** The harness page's hook, set once the page is ready (it exists on the harness page only). */
  var __laminaPerf: PerfHook;
}

/** One memory reading, in bytes. */
export interface MemorySample {
  /** The page's JS heap, where the browser reports it (Chromium's `performance.memory`), else null. */
  readonly heap: number | null;
  /** The document worker's WebAssembly memories: the backend's and Lamina PDF's. */
  readonly wasm: number;
  /** The viewer's bitmap cache (`renderstats`' `cacheBytes`). */
  readonly bitmaps: number;
  /** The mounted canvases' pixels, at 4 bytes each. */
  readonly canvases: number;
  /** The sum of the four. */
  readonly total: number;
}

/** What happened between `record()` and `stop()`. */
export interface Recording {
  /** The longest gap between two animation frames, in ms: every browser has it. */
  readonly longestFrameMs: number;
  /** Frames that took more than 50 ms. */
  readonly framesOver50: number;
  /** Long tasks' durations in ms (Chromium's Long Tasks API), or null where the browser has none. */
  readonly longTasks: readonly number[] | null;
  /** The reading with the largest total, taken every 500 ms. */
  readonly peakMemory: MemorySample;
}

/** The viewer's counters the harness reads (a part of `RenderStats`). */
export interface Counters {
  /** Draws onto an unmounted page, that is cancelled renders that painted: must stay 0. */
  readonly drawsOnUnmounted: number;
  readonly aborted: number;
  readonly dropped: number;
  readonly peakMounted: number;
  readonly peakCanvases: number;
}

/** One find in the open file: when its first match showed, and when every page was searched. */
export interface FindTiming {
  /** ms from the query until the first match was found, or null when there was none. */
  readonly firstResultMs: number | null;
  /** ms from the query until every page was searched. */
  readonly fullMs: number;
  readonly total: number;
}

/**
 * The edits made on a fixture before the redraw that is taken apart: `edits` small pictures in a
 * row, after the picture `picture` (a PNG the harness serves) when there is one.
 */
export interface RedrawCase {
  readonly fixture: FixtureName;
  /** At least 1: the last is the edit whose redraw is taken apart. */
  readonly edits: number;
  readonly picture?: PictureName;
}

/** A redraw case or its figures, named as the history records them (`redraw-<name>-copy`). */
export type NamedRedraw<T> = T & { readonly name: string };

/**
 * Where a redraw's time goes (`redraw` in src/worker/edit.ts): the model writes a copy of every
 * change since the file was opened, then PDFium opens the file joined with it, reading it in place.
 */
export interface RedrawParts {
  /** ms the model took to write the copy (`saveCopy`, appended revision only unless it must rewrite). */
  readonly copyMs: number;
  /** The copy's size in bytes. */
  readonly copyBytes: number;
  /** Whether the copy is the whole file rewritten (a repaired file) rather than a revision appended to it. */
  readonly fullRewrite: boolean;
  /** ms PDFium took to open the file with the copy, reading included. */
  readonly openMs: number;
  /** The part of `openMs` spent handing PDFium bytes: its reads of the joined file. */
  readonly readMs: number;
  /** The bytes PDFium read while opening. */
  readonly readBytes: number;
}

/** One edit on screen: the page in view turned a quarter, from the call to its pixels. */
export interface EditTiming {
  /** ms until the edit's call answered: the transaction, the save into memory and the reopen. */
  readonly applyMs: number;
  /** ms until the turned page's first new pixels were drawn: its quick pass, the whole page blurry. */
  readonly firstPixelsMs: number;
  /** ms until it was sharp again. */
  readonly sharpMs: number;
}

/**
 * One annotation hidden during a gesture: ms from `viewer.hideAnnotations` until the part of the
 * page in view is drawn without it (a render that never enters the cache), and until it is drawn
 * with it again (from the cache).
 */
export interface HideTiming {
  readonly hideMs: number;
  readonly showMs: number;
}

/** An edit that changes the page list (E2 plan §5): one page deleted, 200 moved, 10 blank ones inserted. */
export type PageEditKind = "delete" | "move" | "insert";

/** `globalThis.__laminaPerf`. */
export interface PerfHook {
  /** With `?open=<name>`: ms from navigation start until the first page painted (null until then). */
  firstPaintMs: number | null;
  /** Opens fixture `<name>.pdf`, read before the clock starts; ms until the first page painted. */
  open(name: string): Promise<number>;
  setZoom(zoom: string): void;
  /**
   * Hovers the first `count` internal links in view one after another, as a mouse does: for each,
   * ms from the preview being asked for (after the 300 ms dwell) until its crop is drawn.
   */
  hoverLinks(count: number): Promise<number[]>;
  /** Finds `query` in the open file from its current page; resolves once every page is searched. */
  find(query: string): Promise<FindTiming>;
  goToPage(index: number): void;
  /** Turns the page in view a quarter through the viewer (`viewer.applyEdit`) and times its redraw. */
  edit(): Promise<EditTiming>;
  /**
   * Places a picture on the page in view as page content (`addContentObject`, E6b) through the
   * viewer and times the redraw. The picture's bytes are added to the document before the clock
   * starts, as a picker has read them by then.
   */
  contentEdit(): Promise<EditTiming>;
  /** ms the SDK takes to write the content edit's appended revision on fixture `name`, apart from the viewer (E6f). */
  saveCopyMs(name: string): Promise<number>;
  /** One redraw's parts after `redraw` was made on its fixture, as the worker does them (E19f). */
  redrawParts(redraw: RedrawCase): Promise<RedrawParts>;
  /**
   * Edits the page list at the page in view (`kind`) through the viewer and times the redraw: to
   * every visible page's first new pixels, and to every one sharp.
   */
  pageEdit(kind: PageEditKind): Promise<EditTiming>;
  /** Hides the first annotation of the page in view, as a drag does, then shows it again, and times both. */
  hideAnnotation(): Promise<HideTiming>;
  /** The scroll position and its largest value, in CSS px. */
  scroll(): { readonly top: number; readonly max: number };
  record(): void;
  stop(): Promise<Recording>;
  /**
   * Waits for the view to stop scrolling and zooming, then returns ms from its last change until
   * every visible page was sharp; throws if either takes over `limitMs`.
   */
  untilSharp(limitMs?: number): Promise<number>;
  memory(): Promise<MemorySample>;
  counters(): Counters;
}
