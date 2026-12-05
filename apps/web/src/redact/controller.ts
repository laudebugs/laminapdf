// Redact mode's state over one open document (Paper G08): the marking tool on, the marks as the
// worker reads them, the selected mark the inspector shows, the preview and the banner on a file
// whose signature forbids marks. Marks, reviews and looks are edits through the session, one step
// each. The marks are read again after every change to the history, but only while the mode is
// on; the preview asks `redactionSelection` for each page with an accepted mark, the same function
// applying will remove from, and draws only what it returns. A page it can't answer for is covered,
// never drawn with less. No marked text goes into an edit, a label, a toast or a log: an op carries
// geometry, and the text is shown only in the list and the inspector, from the session's own read.

import { storedAuthor } from "@laminapdf/comment/author";
import { type PageText, snapLines, textLines } from "@laminapdf/comment/marks";
import { pointOn, selectedLines } from "@laminapdf/comment/page-points";
import type { MarkRedaction, Op, RedactMark, Violation } from "@laminapdf/sdk";
import type { ShellLayout, ToolModule } from "@laminapdf/ui";
import {
  blockedReason,
  forbiddenReason,
  laterMessage,
  type RedactFill,
  type RedactReview,
  type RedactTool,
  type ToolRegistry,
} from "@laminapdf/ui/editing";
import type { TextSelection, Viewer, ViewerClient } from "@laminapdf/viewer";
import type { Engine } from "../session.ts";
import { REDACT_INSPECTOR, REVIEW_TAB } from "./ids.ts";
import { RedactLayer } from "./layer.ts";
import {
  acceptedAreas,
  acceptedPages,
  appearancePlaces,
  type Box,
  dragArea,
  FILL_VALUES,
  goingPlaces,
  nextToReview,
  nudge,
  type PagePreview,
  type Point,
  previewOf,
  quadBox,
  reviewOf,
  startBox,
} from "./marks.ts";
import { layerViewOf } from "./view.ts";

declare module "@laminapdf/ui" {
  interface InteractionModes {
    redactText: true;
    redactArea: true;
  }
}

/** The banner on a file whose signature forbids marks. */
interface RedactBanner {
  readonly kind: "p1" | "p2" | "usageRights";
  readonly violations: readonly Violation[];
}

/** Redact mode's state. */
export interface RedactState {
  readonly tool: RedactTool;
  readonly preview: boolean;
  readonly marks: readonly RedactMark[];
  readonly selected: string | undefined;
  /** The preview by page while it is on: what applying draws, or "failed". */
  readonly previews: ReadonlyMap<number, PagePreview | "failed">;
  readonly banner: RedactBanner | undefined;
  /** What a marking tool is drawing; `keyed` when the arrow keys move it. */
  readonly draft: { readonly page: number; readonly boxes: readonly Box[]; readonly keyed: boolean } | undefined;
}

/** The step names, from the later catalogue: no marked text is in any of them. */
const STEP = {
  mark: () => laterMessage("redact.step.mark"),
  review: () => laterMessage("redact.step.review"),
  acceptAll: () => laterMessage("redact.step.acceptAll"),
  look: () => laterMessage("redact.step.look"),
  delete: () => laterMessage("redact.step.delete"),
};

/** The worker's state for a review: "none" takes a mark back to review. */
const REVIEW_STATE = { accepted: "accepted", rejected: "rejected", toReview: "none" } as const;

/** Redact mode's state and actions over one open document. */
export class RedactController {
  readonly #engine: Engine;
  readonly #viewer: Viewer;
  readonly #tools: ToolRegistry;
  readonly #layout: ShellLayout;
  #client: ViewerClient | undefined;
  #state: RedactState = {
    tool: "select",
    preview: false,
    marks: [],
    selected: undefined,
    previews: new Map(),
    banner: undefined,
    draft: undefined,
  };
  readonly #listeners = new Set<() => void>();
  #stops: (() => void)[] = [];
  #current = false;
  /** The text selection, as the viewer last reported it, even while another mode is on. */
  #selection: TextSelection | undefined;
  readonly #stopSelection: () => void;
  /** Each page's text once read, until an edit redraws the page. */
  readonly #texts = new Map<number, Promise<PageText | undefined>>();
  /** The newest read, so an older one finishing late is dropped. */
  #reading = 0;
  /** The history as last read. */
  #seen: unknown;
  /** The pages drawn now without their redaction marks' own appearance. */
  readonly #plain = new Set<number>();
  /** Runs once the mode has its client: a mark asked for from another mode. */
  #pending: (() => void) | undefined;

  constructor(engine: Engine, viewer: Viewer, tools: ToolRegistry, layout: ShellLayout) {
    this.#engine = engine;
    this.#viewer = viewer;
    this.#tools = tools;
    this.#layout = layout;
    this.#stopSelection = viewer.on("selectionchange", ({ selection }) => {
      this.#selection = selection;
    });
  }

  getState(): RedactState {
    return this.#state;
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Stops following the viewer for good. */
  dispose(): void {
    this.leave();
    this.#stopSelection();
  }

  /** Redact became the mode: the tools, the keys, the Review tab, the marks and the banner. */
  enter(): void {
    if (this.#current) return;
    this.#current = true;
    this.#layout.setRailTab(REVIEW_TAB);
    this.#layout.setRailOpen(true);
    void this.#engine.view().then(({ client }) => {
      if (!this.#current || this.#client !== undefined) return;
      this.#client = client;
      this.#attach();
    }, reportError);
  }

  #attach(): void {
    const key = (event: KeyboardEvent) => this.#key(event);
    const element = this.#viewer.element;
    element.addEventListener("keydown", key);
    this.#seen = this.#viewer.edits.getState().history;
    const layer = new RedactLayer({
      pageSize: (page) => this.#engine.getState().pages[page],
      rotation: () => this.#viewer.getState().rotation,
      onSelect: (id) => this.select(id),
    });
    const draw = () => layer.show(layerViewOf(this.#state));
    this.#stops = [
      this.#viewer.addLayer(layer),
      this.subscribe(draw),
      ...[this.#textTool(), this.#areaTool()].map((tool) => this.#tools.register(tool)),
      () => element.removeEventListener("keydown", key),
      this.#viewer.edits.subscribe(() => this.#historyChanged()),
      this.#viewer.on("invalidate", ({ pages }) => {
        for (const { index } of pages) this.#texts.delete(index);
      }),
    ];
    draw();
    void this.#read();
    void this.#checkBanner();
    const pending = this.#pending;
    this.#pending = undefined;
    pending?.();
  }

  /** Another mode took over: the tools go, the preview ends, the inspector closes. */
  leave(): void {
    if (!this.#current) return;
    this.#current = false;
    this.#tools.use("select");
    for (const stop of this.#stops.splice(0)) stop();
    this.#client = undefined;
    this.#pending = undefined;
    // The marks' own appearance shows again in every other mode.
    for (const page of this.#plain) void this.#viewer.hideAnnotations(page, []);
    this.#plain.clear();
    this.#texts.clear();
    if (this.#layout.getState().inspector?.id === REDACT_INSPECTOR) this.#layout.closeInspector();
    this.#set({ tool: "select", preview: false, previews: new Map(), selected: undefined, draft: undefined });
  }

  /** Why the marks can't change now, or undefined when they can: the file, the session, the preview. */
  locked(): string | undefined {
    return lockedReason(this.#state.preview, this.#viewer.edits.getState());
  }

  /** Turns `tool` on; the tool on again goes back to choosing marks. Marking ends the preview. */
  use(tool: RedactTool): void {
    const next = this.#state.tool === tool ? "select" : tool;
    if (next !== "select" && this.#state.preview) this.#setPreview(false);
    this.#tools.use(next === "text" ? "redactText" : next === "area" ? "redactArea" : "select");
    this.#set({ tool: next, draft: undefined });
    if (next === "text") void this.#textOf(this.#viewer.getState().currentPage);
    if (next === "text" && this.#selection !== undefined) void this.markSelection();
    // Mark area's keys (Enter, the arrows) belong to the page: a keyboard user who turned the tool
    // on from its button would otherwise turn it off again with the next Enter.
    if (next === "area") this.#viewer.element.focus({ preventScroll: true });
  }

  /** Preview result on or off. */
  togglePreview(): void {
    this.#setPreview(!this.#state.preview);
  }

  #setPreview(on: boolean): void {
    if (on) this.#tools.use("select");
    this.#set({ preview: on, previews: new Map(), ...(on ? { tool: "select" as const, draft: undefined } : {}) });
    if (on) void this.#readPreviews(this.#reading);
    if (this.#client !== undefined) void this.#hideAppearances(this.#client, this.#reading);
  }

  /** Selects mark `id` and shows its page; undefined clears the selection. */
  select(id: string | undefined, show = false): void {
    const mark = this.#state.marks.find((m) => m.id === id);
    this.#set({ selected: mark?.id });
    if (mark !== undefined && show) this.#viewer.goToPage(mark.page);
    if (mark !== undefined) this.#layout.openInspector({ id: REDACT_INSPECTOR, selection: true });
    else if (this.#layout.getState().inspector?.id === REDACT_INSPECTOR) this.#layout.closeInspector();
  }

  /** Selects the next mark to review after the selected one. */
  next(): void {
    const mark = nextToReview(this.#state.marks, this.#state.selected);
    if (mark !== undefined) this.select(mark.id, true);
  }

  /** Sets mark `id`'s review state, as one step. */
  async review(id: string, state: RedactReview): Promise<void> {
    if (this.locked() !== undefined) return;
    await this.#apply([reviewOp(id, state)], STEP.review());
  }

  /** Accepts every mark to review, as one step. */
  async acceptAll(): Promise<void> {
    const ops = this.#state.marks.filter((m) => reviewOf(m) === "toReview").map((m) => reviewOp(m.id, "accepted"));
    if (ops.length === 0 || this.locked() !== undefined) return;
    await this.#apply(ops, STEP.acceptAll());
  }

  /** Sets the text mark `id`'s box shows once applied; empty removes it. */
  async setOverlay(id: string, text: string): Promise<void> {
    if (this.locked() !== undefined) return;
    const spec = { type: "redact" as const, overlayText: text === "" ? null : text };
    await this.#apply([{ op: "updateAnnot", args: { id, spec } } as Op], STEP.look());
  }

  /** Sets mark `id`'s box colour. */
  async setFill(id: string, fill: RedactFill): Promise<void> {
    if (this.locked() !== undefined) return;
    const spec = { type: "redact" as const, fill: FILL_VALUES[fill] };
    await this.#apply([{ op: "updateAnnot", args: { id, spec } } as Op], STEP.look());
  }

  /** Deletes mark `id`. */
  async remove(id: string): Promise<void> {
    if (this.locked() !== undefined) return;
    if (this.#state.selected === id) this.select(undefined);
    await this.#apply([{ op: "deleteAnnot", args: { id } } as Op], STEP.delete());
  }

  /**
   * The selected text's lines in page space, read now from the page as laid out now (a mode's
   * toolbar or the rail opening moves the page afterwards), and the selection cleared.
   */
  takeSelection(): { readonly page: number; readonly lines: readonly Box[] } | undefined {
    const live = window.getSelection();
    const range = live !== null && live.rangeCount > 0 && !live.isCollapsed ? live.getRangeAt(0) : undefined;
    const rects = range === undefined ? this.#selection?.rects : [...range.getClientRects()];
    const on = rects === undefined ? undefined : selectedLines(this.#viewer, this.#engine, rects);
    live?.removeAllRanges();
    this.#selection = undefined;
    return on === undefined ? undefined : { page: on.page, lines: on.lines };
  }

  /** Marks the text selection (Mark for redaction, or Mark text turned on with text selected): its lines snapped to the glyphs. */
  async markSelection(taken = this.takeSelection()): Promise<void> {
    if (taken === undefined) return;
    const text = await this.#textOf(taken.page);
    await this.#markText(taken.page, text === undefined ? taken.lines : snapLines(text, taken.lines));
  }

  /** Marks `box` of page `page` as an area: Comment mode's covered-text notice asks for it. */
  async markArea(page: number, box: Box): Promise<void> {
    await this.#mark(page, (client) =>
      client.call("markRedactionArea", [page, [...box] as [number, number, number, number]]),
    );
  }

  /** Runs `run` once the mode has its client: a mark asked for as the mode opens. */
  whenReady(run: () => void): void {
    if (this.#client !== undefined) run();
    else this.#pending = run;
  }

  async #markText(page: number, lines: readonly Box[]): Promise<void> {
    if (lines.length === 0) return;
    const boxes = lines.map((l) => [...l] as [number, number, number, number]);
    await this.#mark(page, (client) => client.call("markRedaction", [page, boxes]));
  }

  /** Makes the mark `make` builds on page `page`, as one step, and selects it. */
  async #mark(page: number, make: (client: ViewerClient) => Promise<MarkRedaction>): Promise<void> {
    const client = this.#client;
    // Marking is a choice to change the page: it ends the preview, as the marking tools do.
    if (this.#state.preview) this.#setPreview(false);
    if (client === undefined || this.locked() !== undefined) return;
    try {
      const args = await make(client);
      const author = storedAuthor();
      const op = { op: "markRedaction", args: author === undefined || author === "" ? args : { ...args, author } };
      const result = await this.#viewer.edits.apply([op as Op], STEP.mark());
      const id = result.createdAnnotations?.[0];
      await this.#read();
      if (id !== undefined) this.select(id);
    } catch {
      // A failed edit is said by the session's failure toast; a mark that couldn't be built made none.
    } finally {
      if (this.#state.draft?.page === page) this.#set({ draft: undefined });
    }
  }

  /** Applies `ops` as one step; a failure is the session's failure toast to say. */
  async #apply(ops: Op[], label: string): Promise<void> {
    try {
      await this.#viewer.edits.apply(ops, label);
    } catch {
      // Said by the session's failure toast.
    }
  }

  /** The history changed: an edit, an undo or a redo may have changed the marks. */
  #historyChanged(): void {
    const history = this.#viewer.edits.getState().history;
    if (history === this.#seen) return;
    this.#seen = history;
    void this.#read();
  }

  /** Reads the marks, each area's boxes over text and, while it is on, the preview. */
  async #read(): Promise<void> {
    const client = this.#client;
    if (client === undefined) return;
    const reading = ++this.#reading;
    let marks: readonly RedactMark[];
    try {
      marks = await client.call("redactionMarks", []);
    } catch (error) {
      reportError(error);
      return;
    }
    if (reading !== this.#reading) return;
    const selected = marks.some((m) => m.id === this.#state.selected) ? this.#state.selected : undefined;
    this.#set({ marks, selected });
    if (selected === undefined && this.#layout.getState().inspector?.id === REDACT_INSPECTOR) this.select(undefined);
    void this.#hideAppearances(client, reading);
    if (this.#state.preview) await this.#readPreviews(reading);
  }

  /**
   * Draws each page with marks without the marks' own appearance, the file's red outline, which
   * would show under the layer's outline and hide whether a mark is accepted. While previewing, the
   * annotations an accepted mark meets go from the page too, as applying removes them whole. An
   * edit shows the page whole again, so this follows every read and every turn of the preview.
   */
  async #hideAppearances(client: ViewerClient, reading: number): Promise<void> {
    const { marks, preview } = this.#state;
    const pages = new Set(marks.map((m) => m.page));
    for (const page of this.#plain) if (!pages.has(page)) void this.#viewer.hideAnnotations(page, []);
    this.#plain.clear();
    for (const page of pages) {
      const accepted = preview
        ? marks.filter((m) => m.page === page && reviewOf(m) === "accepted").flatMap(boxesOf)
        : [];
      try {
        const records = await client.pageAnnotations(page);
        if (reading !== this.#reading || !this.#current) return;
        this.#plain.add(page);
        void this.#viewer.hideAnnotations(page, [...appearancePlaces(records), ...goingPlaces(records, accepted)]);
      } catch {
        // The page's records can't be read: it keeps the marks' own outline.
      }
    }
  }

  /** The preview of every page with an accepted mark; a page the worker can't answer for is "failed". */
  async #readPreviews(reading: number): Promise<void> {
    const client = this.#client;
    if (client === undefined || !this.#state.preview) return;
    const previews = new Map<number, PagePreview | "failed">();
    for (const page of acceptedPages(this.#state.marks)) {
      try {
        const selections = [];
        for (const [colour, areas] of acceptedAreas(this.#state.marks, page)) {
          selections.push({ colour, selection: await client.call("redactionSelection", [page, areas]) });
        }
        previews.set(page, previewOf(selections));
      } catch {
        // Fail closed: the page is covered and says it can't be previewed, rather than drawn with less.
        previews.set(page, "failed");
      }
    }
    if (reading === this.#reading && this.#state.preview) this.#set({ previews });
  }

  /** Page `page`'s text, read once until an edit redraws the page. */
  #textOf(page: number): Promise<PageText | undefined> {
    const known = this.#texts.get(page);
    if (known !== undefined) return known;
    const read = this.#engine
      .view()
      .then(({ client }) => client.pageText(page))
      .catch(() => {
        this.#texts.delete(page);
        return undefined;
      });
    this.#texts.set(page, read);
    return read;
  }

  /** The page-space point under the pointer, with its page. */
  #at(event: PointerEvent): { page: number; point: Point } | undefined {
    const at = pointOn(this.#viewer, this.#engine, event);
    return at === undefined ? undefined : { page: at.page, point: [at.x, at.y] };
  }

  /** Mark text as a drag tool: the glyphs between the press and the release, line by line. */
  #textTool(): ToolModule {
    let press: { page: number; from: Point; to: Point; text: PageText | undefined } | undefined;
    const linesOf = (text: PageText | undefined, from: Point, to: Point) =>
      text === undefined ? [] : textLines(text, from, to);
    const lines = () => (press === undefined ? [] : linesOf(press.text, press.from, press.to));
    return {
      name: "redactText",
      cursor: "text",
      selectsText: false,
      pointerDown: (event) => {
        const at = this.#at(event);
        if (at === undefined || event.button !== 0) return false;
        press = { page: at.page, from: at.point, to: at.point, text: undefined };
        const started = press;
        void this.#textOf(at.page).then((text) => {
          started.text = text;
        });
        return true;
      },
      pointerMove: (event) => {
        const at = this.#at(event);
        if (press === undefined || at === undefined || at.page !== press.page) return;
        press.to = at.point;
        this.#set({ draft: { page: press.page, boxes: lines(), keyed: false } });
      },
      pointerUp: (event) => {
        const done = press;
        const at = this.#at(event);
        press = undefined;
        this.#set({ draft: undefined });
        if (done === undefined) return;
        const to = at !== undefined && at.page === done.page ? at.point : done.to;
        // Released before the page's text was read: marked once it is.
        void this.#textOf(done.page).then((text) => this.#markText(done.page, linesOf(text, done.from, to)));
      },
      pointerCancel: () => {
        press = undefined;
        this.#set({ draft: undefined });
      },
    };
  }

  /** Mark area: a drag draws the rectangle to mark. */
  #areaTool(): ToolModule {
    let press: { page: number; from: Point; box: Box | undefined } | undefined;
    return {
      name: "redactArea",
      cursor: "crosshair",
      selectsText: false,
      pointerDown: (event) => {
        const at = this.#at(event);
        if (at === undefined || event.button !== 0) return false;
        press = { page: at.page, from: at.point, box: undefined };
        // The page takes the keys next: Enter starts a box there, as a click elsewhere on it would leave it.
        this.#viewer.element.focus({ preventScroll: true });
        return true;
      },
      pointerMove: (event) => {
        const at = this.#at(event);
        if (press === undefined || at === undefined || at.page !== press.page) return;
        press.box = dragArea(press.from, at.point);
        this.#set({
          draft: press.box === undefined ? undefined : { page: press.page, boxes: [press.box], keyed: false },
        });
      },
      pointerUp: () => {
        const done = press;
        press = undefined;
        if (done?.box === undefined) this.#set({ draft: undefined });
        else void this.markArea(done.page, done.box);
      },
      pointerCancel: () => {
        press = undefined;
        this.#set({ draft: undefined });
      },
    };
  }

  /** The keys on the page: Mark area's (Enter, arrows), Escape stops a tool, Delete removes the selected mark. */
  #key(event: KeyboardEvent): void {
    const target = event.target as HTMLElement | null;
    if (target?.closest("input, textarea, select, [contenteditable]") != null || event.metaKey || event.ctrlKey) return;
    if (this.#areaKey(event)) {
      event.preventDefault();
      return;
    }
    const { tool, selected } = this.#state;
    if (event.key === "Escape" && tool !== "select") {
      event.preventDefault();
      this.use(tool);
    } else if ((event.key === "Delete" || event.key === "Backspace") && selected !== undefined && tool === "select") {
      event.preventDefault();
      void this.remove(selected);
    }
  }

  /** Mark area's keys: Enter starts a box in the middle of the page or marks it, arrows move it, Alt+arrows size it. */
  #areaKey(event: KeyboardEvent): boolean {
    if (this.#state.tool !== "area") return false;
    const draft = this.#state.draft;
    if (event.key === "Escape" && draft?.keyed === true) {
      this.#set({ draft: undefined });
      return true;
    }
    if (event.key === "Enter") {
      const box = draft?.keyed === true ? draft.boxes[0] : undefined;
      if (box !== undefined && draft !== undefined) void this.markArea(draft.page, box);
      else this.#startKeyBox();
      return true;
    }
    const box = draft?.keyed === true ? draft.boxes[0] : undefined;
    const size = draft === undefined ? undefined : this.#engine.getState().pages[draft.page];
    if (box === undefined || draft === undefined || size === undefined) return false;
    const moved = nudge(box, event.key, { shift: event.shiftKey, resize: event.altKey, ...size });
    if (moved === undefined) return false;
    this.#set({ draft: { ...draft, boxes: [moved] } });
    return true;
  }

  /** The keyboard's box, in the middle of the page in view. */
  #startKeyBox(): void {
    const page = this.#viewer.getState().currentPage;
    const info = this.#engine.getState().pages[page];
    if (info === undefined) return;
    this.#set({ draft: { page, boxes: [startBox(info.width, info.height)], keyed: true } });
  }

  /** Whether a mark would break the file's signature: the banner from the moment the mode opens. */
  async #checkBanner(): Promise<void> {
    const id = this.#engine.getState().pages[0]?.id;
    if (id === undefined) return;
    const probe = {
      op: "markRedaction",
      args: { page: id, area: { type: "area", rect: { x0: 10, y0: 10, x1: 20, y1: 20 } } },
    } as Op;
    let violations: Violation[];
    try {
      violations = await this.#engine.wouldViolate([probe]);
    } catch {
      return;
    }
    const docMdp = violations.find((v) => v.restriction === "docMdp");
    const banner: RedactBanner | undefined =
      docMdp !== undefined
        ? { kind: docMdp.permission === 1 ? "p1" : "p2", violations }
        : violations.some((v) => v.restriction === "usageRights")
          ? { kind: "usageRights", violations }
          : undefined;
    if (this.#current) this.#set({ banner });
  }

  #set(change: Partial<RedactState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of [...this.#listeners]) listener();
  }
}

/** The edit that sets mark `id`'s review state. */
function reviewOp(id: string, state: RedactReview): Op {
  return { op: "setReviewState", args: { target: id, state: REVIEW_STATE[state] } } as Op;
}

/** Each mark's boxes in page space. */
function boxesOf(mark: RedactMark): Box[] {
  return mark.quads.map(quadBox);
}

/** Why the marks can't change: the session is blocked, the file's limits forbid comments, or the preview is on. */
export function lockedReason(
  preview: boolean,
  edits: {
    readonly blocked: Parameters<typeof blockedReason>[0];
    readonly forbidden: Parameters<typeof forbiddenReason>[0];
  },
): string | undefined {
  const reason = blockedReason(edits.blocked) ?? forbiddenReason(edits.forbidden, "comment");
  return reason ?? (preview ? laterMessage("redact.hint.preview") : undefined);
}
