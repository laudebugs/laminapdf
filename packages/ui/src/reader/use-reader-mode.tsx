// Reader mode (R14) in a reader, the web's or the desktop's. The Reader toggle swaps the page view
// for a reading column of the open document's reflow, which the host reads.
// The mode keeps the place both ways, draws figures, formulas and tables as crops of their page,
// and keeps the reader's settings (text size, line spacing, line length) in platform storage, for
// every document. What differs between the readers (the reflow, the crops' pixels, loading the
// column's code) is the host's.

import { type ReactNode, type RefObject, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { StatusBarItem } from "../components/status-bar.js";
import { message } from "../messages.js";
import type { Platform } from "../platform/types.js";
import { Inspector } from "../shell/inspector.js";
import type { ShellLayout } from "../shell/layout.js";
import { useLatest, useStoreState } from "../state/hooks.js";
import { switchView } from "../view-switch.js";
import { pageLabel } from "./outline-model.js";
import { cropClip, cropScale } from "./reader-crop.js";
import { type OriginBox, type OriginViewer, outlineOrigin } from "./reader-origin.js";
import { DEFAULT_READER_SETTINGS, type ReaderSettings, readerTextSize } from "./reader-settings.js";
import { blockAt, type ReaderReflowBlock } from "./reader-start.js";
import type { ReaderBlock, ReaderSettingsPanel, ReaderView, ReaderViewContent } from "./reader-view.js";

/**
 * The column and its settings panel, which a reader loads when reader mode first turns on, so they
 * aren't in its startup script (#380): `@laminapdf/ui/reader-mode` fits it. They are loaded before
 * the view switches, not by `lazy`, so the view transition never captures an empty fallback.
 */
export interface ReaderModeParts {
  /** The reading column. */
  readonly ReaderView: typeof ReaderView;
  /** The settings panel: text size, line spacing and line length. */
  readonly ReaderSettingsPanel: typeof ReaderSettingsPanel;
}

/**
 * A document's reflow as reader mode reads it: the SDK's `Reflow` fits it. `available` false
 * means the document can't be read as a column; `source` `approximate` means the column is the
 * extractor's guess rather than the document's tags, and `reason` says why.
 */
export interface ReaderReflow {
  readonly available: boolean;
  readonly source: string;
  readonly reason?: string;
  readonly lang?: string;
  readonly blocks: readonly ReaderReflowBlock[];
}

/** A page as reader mode names and crops it: its size in points and its label, if any. */
export interface ReaderPage {
  readonly width: number;
  readonly height: number;
  readonly label?: string;
}

/** What reader mode needs of the page view: `Viewer` from `@laminapdf/viewer` fits it. */
export interface ReaderModeViewer extends OriginViewer {
  /** The point of the page under (`x`, `y`) CSS px from the viewport's top-left, `y` in shares of the page's height. */
  pointAt(x: number, y: number): { readonly page: number; readonly y: number } | undefined;
  /** Scrolls `page`'s point `y` (points from its top) to the viewport's top. */
  goToDestination(target: { page: number; view: { kind: "at"; y: number } }): void;
}

/** What reader mode reads through the reader's engine. */
export interface ReaderModeHost {
  /** The open document's reflow, rejected when it can't be read; the host may keep it for the document. */
  reflow(): Promise<ReaderReflow>;
  /** Draws `clip` (pixels at `scale`) of `page`; the caller closes the bitmap. */
  renderPart(
    request: {
      page: number;
      scale: number;
      clip: { x: number; y: number; width: number; height: number };
    },
    signal: AbortSignal,
  ): Promise<{ readonly bitmap: ImageBitmap }>;
  /** Loads the column and its settings panel. */
  loadParts(): Promise<ReaderModeParts>;
}

type Parts = ReaderModeParts;

/** The inspector content id of the reader settings panel. */
const READER_SETTINGS_PANEL = "reader-settings";

/** Where the settings are kept. */
const SETTINGS_KEY = "reader-settings";

/** One block of the open document's reflow. */
type Block = ReaderReflowBlock;

/** The settings stored under `SETTINGS_KEY`, or the defaults where they are missing or wrong. */
function settingsFrom(value: unknown): ReaderSettings {
  const v = (typeof value === "object" && value !== null ? value : {}) as Partial<
    Record<keyof ReaderSettings, unknown>
  >;
  return {
    textSize: typeof v.textSize === "number" ? readerTextSize(v.textSize) : DEFAULT_READER_SETTINGS.textSize,
    lineSpacing:
      v.lineSpacing === "tight" || v.lineSpacing === "loose" || v.lineSpacing === "normal"
        ? v.lineSpacing
        : DEFAULT_READER_SETTINGS.lineSpacing,
    lineLength:
      v.lineLength === "narrow" || v.lineLength === "wide" || v.lineLength === "medium"
        ? v.lineLength
        : DEFAULT_READER_SETTINGS.lineLength,
  };
}

/** The reader's settings, loaded from and saved to platform storage. */
function useReaderSettings(platform: Platform): [ReaderSettings, (next: ReaderSettings) => void] {
  const [settings, setSettings] = useState(DEFAULT_READER_SETTINGS);
  // A change made before the stored settings arrive wins over them.
  const changed = useRef(false);
  useEffect(() => {
    let live = true;
    void platform.storage.get(SETTINGS_KEY).then(
      (value) => {
        if (live && !changed.current) setSettings(settingsFrom(value));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [platform]);
  const change = useCallback(
    (next: ReaderSettings) => {
      changed.current = true;
      setSettings(next);
      void platform.storage.set(SETTINGS_KEY, next).catch(() => undefined);
    },
    [platform],
  );
  return [settings, change];
}

/** How far outside the column's visible part a crop is drawn ahead of being scrolled to. */
const CROP_MARGIN = "100% 0px";

/**
 * Whether `target` is in, or within {@link CROP_MARGIN} of, the reading column's visible part: a
 * crop is drawn only then and its pixels let go once it is far away, so a long scan, all page
 * images, doesn't draw every page up front or keep every page in memory.
 */
function useNearView(target: RefObject<HTMLElement | null>): boolean {
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = target.current;
    if (element === null || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver((entries) => setNear(entries.some((e) => e.isIntersecting)), {
      root: element.closest(".paper-reader-mode"),
      rootMargin: CROP_MARGIN,
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [target]);
  return near;
}

/**
 * A crop: the block's part of its page, drawn through the host's `renderPart` at twice the device's pixels
 * per point (less for a crop too big for the renderer's limits), while it is near the view.
 */
function Crop({
  host,
  pages,
  block,
}: {
  host: ReaderModeHost;
  pages: { readonly current: readonly ReaderPage[] };
  block: Block;
}): ReactNode {
  const canvas = useRef<HTMLCanvasElement>(null);
  const near = useNearView(canvas);
  const bbox = block.bbox;
  useEffect(() => {
    const target = canvas.current;
    if (bbox === null || target === null) return;
    if (!near) {
      // Far away: give the pixels back. The canvas keeps its size by its aspect ratio.
      target.width = 0;
      target.height = 0;
      return;
    }
    const controller = new AbortController();
    const scale = cropScale(bbox, 2 * Math.min(2, Math.max(1, window.devicePixelRatio || 1)));
    const clip = cropClip(bbox, scale, pages.current[block.page]);
    void host.renderPart({ page: block.page, scale, clip }, controller.signal).then(
      ({ bitmap }) => {
        if (!controller.signal.aborted) {
          target.width = bitmap.width;
          target.height = bitmap.height;
          target.getContext("2d")?.drawImage(bitmap, 0, 0);
        }
        bitmap.close();
      },
      () => undefined,
    );
    return () => controller.abort();
  }, [host, pages, block.page, bbox, near]);
  if (bbox === null) return null;
  // Shown at the page's own size (96 CSS px per 72 pt), never wider than the column.
  return (
    <canvas ref={canvas} style={{ inlineSize: `${(bbox[2] * 4) / 3}px`, aspectRatio: `${bbox[2]} / ${bbox[3]}` }} />
  );
}

/** What reader mode adds to the reader. */
export interface ReaderMode {
  /** Whether the reading column replaces the page view. */
  readonly on: boolean;
  /** The column, while on. */
  readonly view: ReactNode;
  /** The settings panel, while it is the inspector's content. */
  readonly inspector: ReactNode;
  /** The status bar's "Reader mode · from tags", while on. */
  readonly status: ReactNode;
  /** The top bar's state. */
  readonly topBar: { readonly readerMode: boolean; readonly readerSettingsOpen: boolean };
  /** The handlers of reader mode's commands. */
  readonly actions: Readonly<Record<string, (args: unknown) => void>>;
}

/** The column's state: on or off, its parts, its content, and the block at its top. */
interface ReaderContent {
  readonly on: boolean;
  /** The column's components while it shows: set exactly while `on`. */
  readonly parts: Parts | undefined;
  readonly content: { view: ReaderViewContent; blocks: readonly Block[]; startAt: number } | undefined;
  readonly topPage: number;
  leave(): void;
  /** The Reader toggle: enters, leaves, or calls off an entry whose column is still loading. */
  toggle(): void;
  /** Leaves at `block`'s place on its page and outlines it there: "View original page". */
  leaveAt(block: Block): void;
  /** Leaves at the top of `page`: a page image's "Open page n". */
  openPage(page: number): void;
  onTopBlock(index: number): void;
}

/** Where the page view goes once reader mode is off, and what it outlines there. */
interface JumpTarget {
  readonly page: number;
  readonly y: number;
  readonly outline?: OriginBox;
}

/**
 * Where the page view goes once reader mode is off: the column's top block's place on its page.
 * The page view stayed laid out under the column; once it is uncovered, it jumps there (a scroll
 * while it was hidden isn't reported in every browser, so its page would be wrong), and the
 * canvas takes the focus the column took with it.
 */
function useJumpBack(on: boolean, viewer: ReaderModeViewer | undefined): (to: JumpTarget | undefined) => void {
  const jump = useRef<JumpTarget>(undefined);
  useEffect(() => {
    const to = jump.current;
    if (on || to === undefined || viewer === undefined) return;
    jump.current = undefined;
    viewer.goToDestination({ page: to.page, view: { kind: "at", y: to.y } });
    if (to.outline !== undefined) outlineOrigin(viewer, to.outline);
    if (document.activeElement === null || document.activeElement === document.body) {
      document.querySelector<HTMLElement>(".paper-reader-canvas")?.focus();
    }
  }, [on, viewer]);
  return useCallback((to) => {
    jump.current = to;
  }, []);
}

/** Calls `leave` when another document, or none, takes `document`'s place, and closes the settings panel. */
function useLeaveOnNewDocument(document: unknown, layout: ShellLayout, leave: () => void): void {
  const shownFor = useRef(document);
  const latest = useLatest(leave);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `latest` is a ref (useLatest), read when the effect runs
  useEffect(() => {
    if (shownFor.current === document) return;
    shownFor.current = document;
    latest.current();
    if (layout.getState().inspector?.id === READER_SETTINGS_PANEL) layout.closeInspector();
  }, [document, layout]);
}

/** How long entering waits for the column's text before switching to its loading lines. */
const TEXT_WAIT_MS = 150;

/** The column for one reflow: its content, and the page of the block it starts at. */
interface Column {
  readonly content: NonNullable<ReaderContent["content"]>;
  readonly topPage: number;
}

/** The column for `reflow`, starting at the block at `point` (the view's top-left, in points). */
function columnOf(reflow: ReaderReflow, point: { page: number; y: number } | undefined): Column {
  const blocks = reflow.available ? reflow.blocks : [];
  const startAt = blockAt(blocks, point);
  return {
    content: { view: viewOf(reflow, blocks), blocks, startAt },
    topPage: blocks[startAt]?.page ?? point?.page ?? 0,
  };
}

const UNAVAILABLE: Column = { content: { view: { status: "unavailable" }, blocks: [], startAt: 0 }, topPage: 0 };

/** The column of the open document's reflow, as the host reads it, or why there is none. */
function readColumn(host: ReaderModeHost, point: { page: number; y: number } | undefined): Promise<Column> {
  return host.reflow().then(
    (reflow) => columnOf(reflow, point),
    () => UNAVAILABLE,
  );
}

/**
 * Switches to the column once its code has loaded and its text is read, or `TEXT_WAIT_MS` has
 * passed (a large document then shows its loading lines first): the view transition captures the
 * column as it is, never an empty frame. `show` gets the parts and the column if it is ready;
 * text read later is the caller's to show.
 * Nothing switches if `current` says a later entry or exit has taken over. Rejects when the code
 * can't be loaded.
 */
function showColumn(
  host: ReaderModeHost,
  current: () => boolean,
  reading: Promise<Column>,
  show: (parts: Parts, column: Column | undefined) => void,
): Promise<void> {
  const waited = new Promise<undefined>((done) => setTimeout(done, TEXT_WAIT_MS));
  return Promise.all([host.loadParts(), Promise.race([reading, waited])]).then(([parts, column]) => {
    if (current()) switchView(() => show(parts, column), "reader");
  });
}

/** The view's top-left as a point on its page, in points from the page's top. */
function viewTop(
  viewer: ReaderModeViewer | undefined,
  pages: readonly ReaderPage[],
): { page: number; y: number } | undefined {
  const at = viewer?.pointAt(16, 16);
  const height = at === undefined ? undefined : pages[at.page]?.height;
  return at === undefined || height === undefined ? undefined : { page: at.page, y: at.y * height };
}

/**
 * The ways to leave at a place: "View original page" leaves at `block`'s place on its page and
 * outlines it there; a page image's "Open page n" leaves at the top of `page`.
 */
function useLeavingAt(
  pages: { readonly current: readonly ReaderPage[] },
  leaveTo: (to: JumpTarget | undefined) => void,
): Pick<ReaderContent, "leaveAt" | "openPage"> {
  const leaveAt = useCallback(
    (block: Block) => {
      const size = pages.current[block.page];
      if (block.bbox === null) return leaveTo({ page: block.page, y: 0 });
      const outline = size === undefined ? {} : { outline: { page: block.page, bbox: block.bbox, size } };
      leaveTo({ page: block.page, y: block.bbox[1], ...outline });
    },
    [pages, leaveTo],
  );
  const openPage = useCallback((page: number) => leaveTo({ page, y: 0 }), [leaveTo]);
  return { leaveAt, openPage };
}

/**
 * Entering reads the open document's reflow and starts the column at the block at the view's
 * top; leaving brings that block's place on its page back to the view's top. A new document
 * (`document`), or none, leaves reader mode.
 */
function useReaderContent(
  host: ReaderModeHost,
  pages: { readonly current: readonly ReaderPage[] },
  layout: ShellLayout,
  viewer: ReaderModeViewer | undefined,
  document: unknown,
): ReaderContent {
  const [parts, setParts] = useState<Parts>();
  const on = parts !== undefined;
  const [content, setContent] = useState<ReaderContent["content"]>();
  const top = useRef(0);
  const [topPage, setTopPage] = useState(0);
  // Counts entries and documents: a reflow that arrives for an older one is dropped.
  const turn = useRef(0);
  // An entry whose column hasn't shown yet: the toggle pressed again calls it off.
  const entering = useRef(false);
  useLeaveOnNewDocument(document, layout, () => {
    turn.current += 1;
    entering.current = false;
    setParts(undefined);
    setContent(undefined);
  });
  const enter = useCallback(() => {
    turn.current += 1;
    entering.current = true;
    const mine = turn.current;
    const current = () => mine === turn.current;
    const point = viewTop(viewer, pages.current);
    setContent(undefined);
    const show = (column: Column) => {
      top.current = column.content.startAt;
      setTopPage(column.topPage);
      setContent(column.content);
    };
    const reading = readColumn(host, point);
    void reading.then((column) => current() && show(column));
    showColumn(host, current, reading, (loaded, column) => {
      setParts(loaded);
      if (column !== undefined) show(column);
    })
      .catch(reportError)
      .finally(() => {
        if (current()) entering.current = false;
      });
  }, [host, pages, viewer]);
  const jump = useJumpBack(on, viewer);
  const leaveTo = useCallback(
    (to: JumpTarget | undefined) => {
      turn.current += 1;
      entering.current = false;
      switchView(() => {
        setParts(undefined);
        if (layout.getState().inspector?.id === READER_SETTINGS_PANEL) layout.closeInspector();
        jump(to);
      }, "reader");
    },
    [layout, jump],
  );
  const leave = useCallback(() => {
    const block = content?.blocks[top.current];
    leaveTo(block?.bbox ? { page: block.page, y: block.bbox[1] } : undefined);
  }, [content, leaveTo]);
  const { leaveAt, openPage } = useLeavingAt(pages, leaveTo);
  const onTopBlock = useCallback(
    (index: number) => {
      top.current = index;
      setTopPage(content?.blocks[index]?.page ?? 0);
    },
    [content],
  );
  const toggle = () => {
    if (on) leave();
    else if (entering.current) {
      turn.current += 1;
      entering.current = false;
    } else enter();
  };
  return { on, parts, content, topPage, leave, toggle, leaveAt, openPage, onTopBlock };
}

/** The view's content for `reflow`: its blocks, and why it is approximate when it is. */
function viewOf(reflow: ReaderReflow, blocks: readonly Block[]): ReaderViewContent {
  if (!reflow.available) return { status: "unavailable" };
  const approximate =
    reflow.source === "approximate" ? (reflow.reason === "untagged" ? "untagged" : "tree") : undefined;
  return {
    status: "ready",
    blocks,
    ...(reflow.lang === undefined ? {} : { lang: reflow.lang }),
    ...(approximate === undefined ? {} : { approximate }),
  };
}

/** The handlers of reader mode's commands. */
function readerActions(
  toggleNow: { readonly current: () => void },
  on: boolean,
  layout: ShellLayout,
  settings: ReaderSettings,
  setSettings: (next: ReaderSettings) => void,
): ReaderMode["actions"] {
  const set = (patch: Partial<ReaderSettings>) => setSettings({ ...settings, ...patch });
  const toggle = { "view.reader-mode": () => toggleNow.current() };
  // The settings' commands have handlers, so the palette offers them, only while reader mode is on.
  if (!on) return toggle;
  return {
    ...toggle,
    "view.reader-settings": () =>
      layout.getState().inspector?.id === READER_SETTINGS_PANEL
        ? layout.closeInspector()
        : layout.openInspector({ id: READER_SETTINGS_PANEL, selection: false }),
    "view.reader-text-smaller": () => set({ textSize: readerTextSize(settings.textSize - 1) }),
    "view.reader-text-larger": () => set({ textSize: readerTextSize(settings.textSize + 1) }),
    "view.reader-line-spacing": (value) => set({ lineSpacing: value as ReaderSettings["lineSpacing"] }),
    "view.reader-line-length": (value) => set({ lineLength: value as ReaderSettings["lineLength"] }),
    "view.reader-reset": () => setSettings(DEFAULT_READER_SETTINGS),
  };
}

/**
 * Reader mode over the open `document`, read through `host`, with `pages` its pages and `viewer`
 * the page view it replaces while on. `document` is anything that changes when another document
 * shows (or none): reader mode leaves.
 */
export function useReaderMode(
  host: ReaderModeHost,
  pages: readonly ReaderPage[],
  layout: ShellLayout,
  platform: Platform,
  viewer: ReaderModeViewer | undefined,
  document: unknown,
): ReaderMode {
  // The latest pages, for what runs later (a crop's clip, the place to leave at).
  const pagesNow = useLatest(pages);
  const reader = useReaderContent(host, pagesNow, layout, viewer, document);
  const [settings, setSettings] = useReaderSettings(platform);
  const settingsOpen = useStoreState(layout, (s) => s.inspector?.id === READER_SETTINGS_PANEL);
  const { on, parts, content, leave } = reader;
  // The handlers stay the same object until what they act on changes: a reader's commands and
  // menus are rebuilt when they change.
  const toggleNow = useLatest(reader.toggle);
  const actions = useMemo(
    () => readerActions(toggleNow, on, layout, settings, setSettings),
    [toggleNow, on, layout, settings, setSettings],
  );
  const view =
    on && parts !== undefined ? (
      <parts.ReaderView
        content={content?.view ?? { status: "loading" }}
        settings={settings}
        pageName={pageLabel(pages, reader.topPage)}
        onBack={leave}
        renderCrop={(block: ReaderBlock) => <Crop host={host} pages={pagesNow} block={block as Block} />}
        {...(content === undefined ? {} : { startAt: content.startAt })}
        onTopBlock={reader.onTopBlock}
        onViewOriginal={(block: ReaderBlock) => reader.leaveAt(block as Block)}
        onOpenPage={reader.openPage}
        nameOfPage={(page: number) => pageLabel(pages, page)}
      />
    ) : undefined;
  const inspector =
    settingsOpen && parts !== undefined ? (
      <Inspector layout={layout}>
        <parts.ReaderSettingsPanel settings={settings} onChange={setSettings} onClose={() => layout.closeInspector()} />
      </Inspector>
    ) : undefined;
  const status = on ? (
    <StatusBarItem key="reader-mode" onPress={leave}>
      {message(
        content?.view.status === "ready" && content.view.approximate !== undefined
          ? "reader.mode.status.approximate"
          : "reader.mode.status",
      )}
    </StatusBarItem>
  ) : undefined;
  return {
    on,
    view,
    inspector,
    status,
    topBar: { readerMode: on, readerSettingsOpen: settingsOpen },
    actions,
  };
}
