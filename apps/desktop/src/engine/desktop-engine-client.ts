// The desktop app's engine client (ADR 0008): the `ViewerEngine` `@laminapdf/viewer` draws from,
// over the main process and its engine process instead of a document worker. The viewer's code
// runs unchanged; only this client differs from the web reader's `ViewerClient`.
//
// - Tiles come over the `lamina://` scheme as lossless WebP (raw RGBA as the fallback); the
//   webview fetches them, and an aborted render's ticket goes to `cancel_tiles`, so the engine
//   skips it. A tile that arrives after its render was aborted, or after its document went, is
//   closed and never painted.
// - The main process restarts a crashed engine and reopens its documents, with their kept
//   passwords: `engine://restarted` becomes the viewer's `restarted`, which redraws what is
//   on screen; `engine://failed` and a document that didn't come back become `restart-failed`.
// - Edits go to the engine, which draws the pages from the edited file from then on; the history
//   is kept here, per document, so it survives a tab switch (desktop-edits.ts). A save runs in the
//   main process, which writes the file (desktop-saves.ts), as it writes a copy with a change a
//   signature refused (`copyWithEdit`); the contents page (`createContentsPage`) isn't served yet.
// - The Properties dialog's facts, metadata and XMP packet come from the engine in one call
//   (`properties`), with the edits so far, and so do the Organise mode's reads: what an edit would
//   break before it applies (`wouldViolate`), a page's boxes and the label ranges; and so do Edit
//   mode's: the objects added to a page and those it draws, a path's details, its text runs and
//   how a text edit would go. The pictures and fonts Edit mode places are kept here too, by
//   document, since a restarted engine forgets them and the edits that place them are made again.
// - A page's text (`page_text`: its runs, every glyph's quad and text) comes from the engine, which
//   reads it as the web reader's document worker does; find searches those pages here with the
//   viewer's own matcher (`@laminapdf/viewer/find`), so a match lands on the same words in both.
//   Links, the reading order and the structure tree aren't served yet: their calls answer as for
//   a document without them.
// - Only types, and the entry points that need no worker (`edit-history`, `find`), come from
//   `@laminapdf/viewer` here, so the app's Node tests run without the viewer's build (which needs
//   the WebAssembly); the app itself imports `createViewer`.

import { DEFAULT_LIMITS, type PixelRect, planTile, type RenderRequest } from "@laminapdf/render";
import type { DocumentPropertiesData } from "@laminapdf/ui";
import type { ChecksumState, DocumentMetadataData, XmpPacketData } from "@laminapdf/ui/dialogs";
import type {
  EditedCopy,
  EditHistory,
  EditResult,
  FindOptions,
  FindPageResult,
  OpenedDocument,
  PageReadOptions,
  PageTextData,
  ReadingBlock,
  RenderedBitmap,
  SavedCopy,
  ViewerCallOptions,
  ViewerClient,
  ViewerEngine,
  ViewerEvent,
  ViewerEvents,
} from "@laminapdf/viewer";
import { DesktopEdits, type EditOutcome, type EditRequest, NO_EDITS, pagesOf } from "./desktop-edits.ts";
import { DesktopFolders } from "./desktop-folders.ts";
import {
  asked,
  type DesktopSaved,
  type PlannedSave,
  plannedSave,
  SAVE_CANCELLED,
  type SaveOptions,
  type SaveTarget,
  saveCall,
} from "./desktop-saves.ts";
import { DesktopSources } from "./desktop-sources.ts";
import { DesktopText, type PageGlyphsJson } from "./desktop-text.ts";
import { type TileTransport, tileUrl } from "./tile-url.ts";

/** An object's name for an edit, as `contentObjects` gives it. */
type ObjectRef = Parameters<ViewerClient["pathDetails"]>[1];
/** A run of text's name for an `editText` op, as `textRuns` gives it. */
type TextRunRef = Parameters<ViewerClient["planEditText"]>[1];
/** A font an op is told to set text in. */
type AnnotFont = NonNullable<Parameters<ViewerClient["planEditText"]>[3]>[number];

/** A page as the main process reports it: its stable ID, displayed size in points and `/Rotate`. */
interface DesktopPage {
  readonly id: string;
  readonly width: number;
  readonly height: number;
  readonly rotate: number;
}

/** A document the main process opened (`open_dialog`, `unlock_document`): `DocumentMeta` in Rust. */
export interface DesktopDocument {
  /** The main process's id for it. */
  readonly doc: number;
  /** The file's name, without its folder. */
  readonly name: string;
  readonly size: number;
  readonly pageCount: number;
  readonly encrypted: boolean;
  readonly needsPassword: boolean;
  /** Whether reading it needed repairs (ADR 0003). */
  readonly repaired: boolean;
  readonly pages: readonly DesktopPage[];
}

/** How a document came back after its engine restarted (`Reopened` in Rust). */
type Reopened = "open" | "locked" | "closed";

/** `engine://restarted`'s payload. */
export interface RestartedPayload {
  readonly window: string;
  readonly docs: readonly { readonly doc: number; readonly state: Reopened }[];
}

/**
 * What the Properties dialog shows of a document, as the engine reads it in one call
 * (`laminapdf-desktop-engine`'s `properties` module): `@laminapdf/ui`'s shapes.
 */
export interface DesktopProperties {
  readonly properties: DocumentPropertiesData;
  readonly metadata: DocumentMetadataData;
  readonly xmp: XmpPacketData;
  /** Each page's label, when the document labels its pages. */
  readonly labels?: readonly string[];
}

/** The main process's error, `{ kind, message }` (`DesktopError` in Rust); `code` is its kind. */
export class DesktopEngineError extends Error {
  override readonly name = "DesktopEngineError";
  /** The stable name the UI matches on (`wrong-password`, `engine-restarted`, `invalid` …). */
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

/** Turns what a failed `invoke` threw into a {@link DesktopEngineError}. */
export function engineError(error: unknown): DesktopEngineError {
  if (error instanceof DesktopEngineError) return error;
  if (typeof error === "object" && error !== null && "kind" in error) {
    const { kind, message } = error as { kind: unknown; message?: unknown };
    return new DesktopEngineError(String(kind), typeof message === "string" ? message : String(kind));
  }
  return new DesktopEngineError("internal", String(error));
}

/** What the client needs of the Tauri shell; the app passes Tauri's own, tests a fake. */
export interface DesktopShell {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  /** Calls `command` with `bytes` as the raw body and `headers` beside them, not as JSON. */
  send<T>(command: string, bytes: Uint8Array, headers: Record<string, string>): Promise<T>;
  listen<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  /** The scheme's base: `convertFileSrc("", "lamina")`. */
  readonly tileBase: string;
  fetch(url: string, init: { readonly signal?: AbortSignal }): Promise<Response>;
  /** Decodes an encoded tile (`createImageBitmap(blob)` in the webview). */
  decode(blob: Blob): Promise<ImageBitmap>;
  /** Makes a bitmap from raw RGBA (`createImageBitmap(new ImageData(…))` in the webview). */
  fromPixels(pixels: Uint8ClampedArray<ArrayBuffer>, width: number, height: number): Promise<ImageBitmap>;
}

/** The engine events, sent to this window only (src-tauri/src/engine/mod.rs). */
export const RESTARTED_EVENT = "engine://restarted";
export const FAILED_EVENT = "engine://failed";

/** A copy with a change a signature refused, waiting in the edit session's queue. */
interface QueuedCopy {
  readonly doc: number;
  readonly ops: readonly object[];
  name: string | undefined;
}

/** A save waiting in the edit session's queue: its document, where it goes, and what it did once it ran. */
interface QueuedSave {
  readonly doc: number;
  readonly target: SaveTarget;
  saved: DesktopSaved | undefined;
}

/** The answer of a call the engine doesn't serve yet: rejected, naming what the reader can't do. */
function notYet<T>(what: string): Promise<T> {
  return Promise.reject(new DesktopEngineError("not-yet-supported", `the desktop reader doesn't ${what} yet`));
}

function abortError(): DOMException {
  return new DOMException("the render was cancelled", "AbortError");
}

/** One file the person picked to attach, as the main process read it. */
export interface PickedAttachment {
  readonly name: string;
  readonly size: number;
  /** When the file changed, in milliseconds since 1970, when the system says. */
  readonly modifiedMs?: number;
  /** The ID the engine keeps the file's bytes by; absent for a file too large to attach. */
  readonly blob?: string;
  readonly tooLarge: boolean;
  /** The largest file, in bytes, that applied to this pick: the document's limit or one frame's room. */
  readonly limit: number;
}

/** A named destination and where it goes, as the engine lists them. */
export interface NamedDestinationEntry {
  readonly name: string;
  /** Where it goes; absent when it names no page of this document. */
  readonly target?: NonNullable<Awaited<ReturnType<ViewerClient["namedDestination"]>>>;
}

/** The engine commands of Edit mode's reads of a page. */
type PageReadCommand = "added_objects" | "content_objects" | "path_details" | "text_runs";

/** A page read's arguments: the page, and the object for `path_details` (as JSON). */
interface PageReadArgs extends Record<string, unknown> {
  readonly index: number;
  readonly object?: string;
}

/** The client over this window's engine. Open documents with {@link show}. */
export class DesktopEngineClient implements ViewerEngine {
  readonly #shell: DesktopShell;
  readonly #transport: TileTransport;
  readonly #listeners = new Map<ViewerEvent, Set<(data: never) => void>>();
  readonly #unlisten: Promise<(() => void)[]>;
  /** The main process's document behind the viewer's, if any. */
  #current: DesktopDocument | undefined;
  #document: OpenedDocument | undefined;
  /** Counts documents shown, as the viewer's document IDs; renders name it, so a stale tile is dropped. */
  #generation = 0;
  #nextTicket = 1;
  /** Each document's reflow for reader mode, read once until an edit changes it. */
  readonly #reflows = new Map<number, ReturnType<ViewerClient["reflow"]>>();
  /** Tickets of aborted renders, sent together in one `cancel_tiles`. */
  #cancelled: number[] = [];
  /** Each open document's edit session, by the main process's id, kept while it is in another tab. */
  readonly #edits = new Map<number, DesktopEdits>();
  /** Moves on when an edit call starts and again when it ends: a page read is shared only within one epoch. */
  #editEpoch = 0;
  /** Edit mode's reads of a page in flight, by command, document, edit epoch, page and object. */
  readonly #pageReads = new Map<string, { readonly read: Promise<unknown>; readonly urgent: boolean }>();
  /** Told when a document's edits are forgotten (`whenDropped`). */
  readonly #dropped = new Set<(doc: number) => void>();
  /** Each open document's page text and searchable text, kept while it is in another tab. */
  readonly #text = new Map<number, DesktopText>();
  /** Each edited document's pages as its last edit left them. */
  readonly #pagesNow = new Map<number, readonly DesktopPage[]>();
  /**
   * The pictures and fonts given to each document's edit session, by their IDs (the hash of their
   * bytes): a restarted engine forgets them, so they are given again before its edits are made again.
   */
  readonly #blobs = new Map<number, Map<string, Uint8Array>>();
  /** Where the saves the edit session will run go, in its order. */
  readonly #saveTargets: QueuedSave[] = [];
  /** The saves written and not yet marked in their history, by token. */
  readonly #adopting = new Map<number, { readonly doc: number; readonly historyCleared: boolean }>();
  #nextSave = 1;
  /** The copies with a refused change the edit session will run, in its order. */
  readonly #copyTargets: QueuedCopy[] = [];
  /** The other files this window's edits take pages from. */
  readonly sources: DesktopSources;
  /** The folders the person chose to write parts of this window's documents into. */
  readonly folders: DesktopFolders;

  constructor(shell: DesktopShell, options: { readonly transport?: TileTransport } = {}) {
    this.#shell = shell;
    this.#transport = options.transport ?? "webp";
    const call = <T>(command: string, args?: Record<string, unknown>) =>
      shell.invoke<T>(command, args).catch((e: unknown) => {
        throw engineError(e);
      });
    this.sources = new DesktopSources(call);
    this.folders = new DesktopFolders(call);
    this.#unlisten = Promise.all([
      shell.listen<RestartedPayload>(RESTARTED_EVENT, (payload) => this.#restarted(payload)),
      shell.listen<unknown>(FAILED_EVENT, () => {
        this.#emit("restart-failed", {
          reason: "error",
          error: new DesktopEngineError("engine-failed", "the document process failed repeatedly"),
        });
      }),
    ]);
  }

  /** The document the viewer shows, if any. */
  get document(): OpenedDocument | undefined {
    return this.#document;
  }

  /** The main process's document behind it, if any. */
  get current(): DesktopDocument | undefined {
    return this.#current;
  }

  /**
   * Shows `opened`: the viewer's document for it, with an ID of its own, its pages as its edits
   * left them. A document with edits tells the viewer its history once the viewer shows it.
   */
  show(opened: DesktopDocument): OpenedDocument {
    this.#generation += 1;
    const pages = this.#pagesNow.get(opened.doc) ?? opened.pages;
    this.#current = { ...opened, pages, pageCount: pages.length };
    this.#document = {
      id: this.#generation,
      pageCount: pages.length,
      pages: pagesOf({ pages }),
      needsPassword: opened.needsPassword,
      backend: { name: "pdfium", version: "desktop" },
      encrypted: opened.encrypted,
    };
    const edits = this.#edits.get(opened.doc);
    if (edits !== undefined) {
      const generation = this.#generation;
      // After the caller's `viewer.open`, which starts the viewer's session empty.
      queueMicrotask(() => {
        if (this.#generation === generation) this.#emit("edit", { pages: [], history: edits.history() });
      });
    }
    return this.#document;
  }

  /** Lets go of the shown document without closing it (its tiles in flight are dropped): it is in
      another tab now, or moved to another window. */
  forget(): void {
    this.#current = undefined;
    this.#document = undefined;
    this.#generation += 1;
  }

  /** Forgets the shown document (its tiles in flight are dropped) and closes it in the main process. */
  async close(): Promise<void> {
    const doc = this.#current?.doc;
    this.#current = undefined;
    this.#document = undefined;
    this.#generation += 1;
    if (doc !== undefined) this.dropEdits(doc);
    if (doc !== undefined)
      await this.#shell.invoke("close_document", { doc }).catch((e: unknown) => {
        throw engineError(e);
      });
  }

  /** Stops listening to the engine's events. */
  async dispose(): Promise<void> {
    for (const unlisten of await this.#unlisten) unlisten();
  }

  on<E extends ViewerEvent>(event: E, listener: (data: ViewerEvents[E]) => void): () => void {
    let set = this.#listeners.get(event);
    if (set === undefined) {
      set = new Set();
      this.#listeners.set(event, set);
    }
    set.add(listener as (data: never) => void);
    return () => set.delete(listener as (data: never) => void);
  }

  #emit<E extends ViewerEvent>(event: E, data: ViewerEvents[E]): void {
    for (const listener of this.#listeners.get(event) ?? []) (listener as (data: ViewerEvents[E]) => void)(data);
  }

  /**
   * The engine came back: the viewer redraws the document if it reopened, else the UI is told.
   * Each reopened document's edits are made again in it first, since it opened the file as it is
   * on disk, so the shown one is never drawn without them. A document that came back locked or
   * closed had none: an encrypted document takes no edits.
   */
  #restarted(payload: RestartedPayload): void {
    const doc = this.#current?.doc;
    const state = payload.docs.find((entry) => entry.doc === doc)?.state;
    for (const text of this.#text.values()) text.forget();
    for (const entry of payload.docs) {
      if (entry.state !== "open") this.dropEdits(entry.doc);
      else if (entry.doc !== doc) void this.#replay(entry.doc);
    }
    if (state === "open" && doc !== undefined) {
      void this.#replay(doc).then((result) => {
        if (this.#current?.doc !== doc) return;
        this.#emit("restarted", { reason: "error", reopened: true });
        if (result !== undefined) this.#emit("edit", result);
      });
    } else if (state === undefined && doc === undefined) {
      this.#emit("restarted", { reason: "error", reopened: false });
    } else if (state === "locked") {
      this.#emit("password-required", {});
    } else {
      const error = new DesktopEngineError("closed", "the document didn't reopen after its process restarted");
      this.#emit("restart-failed", { reason: "error", error });
    }
  }

  /**
   * Makes document `doc`'s edits again, and keeps its pages as they leave it. Resolves to what the
   * viewer redraws, or undefined with none; a replay that failed resolves to the history, which
   * says the document diverged.
   */
  async #replay(doc: number): Promise<EditResult | undefined> {
    const edits = this.#edits.get(doc);
    if (edits === undefined) return undefined;
    // A replay that fails leaves the document as far as it got: read its reflow again.
    this.#reflows.delete(doc);
    try {
      // A blob the engine won't take fails the step that names it, which marks the document diverged.
      for (const bytes of this.#blobs.get(doc)?.values() ?? []) await this.#addBlob(doc, bytes).catch(() => undefined);
      const result = await edits.replay();
      this.#keepPages(doc);
      return result;
    } catch {
      return { pages: [], history: edits.history() };
    }
  }

  /**
   * Renders `request` as an ImageBitmap (close it when done). An aborted render rejects with
   * `AbortError`, tells the engine to skip it, and never paints.
   */
  async render(request: RenderRequest, options: ViewerCallOptions = {}): Promise<RenderedBitmap> {
    if (options.signal?.aborted === true) throw abortError();
    const current = this.#current;
    const page = current?.pages[request.page];
    if (current === undefined || page === undefined) throw new DesktopEngineError("disposed", "no document is open");
    if (current.needsPassword) throw new DesktopEngineError("password-required", "this document needs its password");
    const generation = this.#generation;
    // A document replaced while its tile travelled: whatever came back is stale, failures too.
    return this.#tile(current.doc, page, request, options, () => this.#generation !== generation);
  }

  /**
   * Renders a page of `source`, a document that only an edit reads pages from (Insert pages from a
   * file's preview): as {@link render} does, for a document that isn't the shown one.
   */
  async renderSource(
    source: DesktopDocument,
    request: RenderRequest,
    options: ViewerCallOptions = {},
  ): Promise<RenderedBitmap> {
    if (options.signal?.aborted === true) throw abortError();
    const page = source.pages[request.page];
    if (page === undefined) throw new DesktopEngineError("page-out-of-range", "the source has no such page");
    if (source.needsPassword) throw new DesktopEngineError("password-required", "this file needs its password");
    return this.#tile(source.doc, page, request, options, () => false);
  }

  /** One tile of `page` of document `doc`; `stale` says whether its document went meanwhile. */
  async #tile(
    doc: number,
    page: DesktopPage,
    request: RenderRequest,
    options: ViewerCallOptions,
    stale: () => boolean,
  ): Promise<RenderedBitmap> {
    const { signal } = options;
    // A function, so the check after each await reads the signal again.
    const aborted = () => signal?.aborted === true;
    const clip: PixelRect = request.clip ?? planTile(page, request, DEFAULT_LIMITS).tile;
    const ticket = this.#nextTicket++;
    const url = tileUrl(this.#shell.tileBase, {
      doc,
      page: request.page,
      scale: request.scale,
      rotation: request.rotation ?? 0,
      appearance: request.appearance,
      clip,
      visible: (options.priority ?? "visible") === "visible",
      ticket,
      transport: this.#transport,
    });
    const onAbort = () => this.#cancel(ticket);
    signal?.addEventListener("abort", onAbort, { once: true });
    try {
      const response = await this.#shell.fetch(url, signal === undefined ? {} : { signal });
      if (stale()) {
        void response.body?.cancel();
        throw abortError();
      }
      if (!response.ok) throw await this.#failure(response);
      const bitmap = await this.#bitmap(response, clip);
      // Aborted while it travelled, or the document went: dropped, never painted.
      if (aborted() || stale()) {
        bitmap.close();
        throw abortError();
      }
      return { bitmap, width: bitmap.width, height: bitmap.height };
    } finally {
      signal?.removeEventListener("abort", onAbort);
    }
  }

  async #bitmap(response: Response, clip: PixelRect): Promise<ImageBitmap> {
    if (this.#transport === "webp") return this.#shell.decode(await response.blob());
    const width = Number(response.headers.get("x-tile-width") ?? clip.width);
    const height = Number(response.headers.get("x-tile-height") ?? clip.height);
    const pixels = new Uint8ClampedArray(await response.arrayBuffer());
    if (pixels.length !== width * height * 4)
      throw new DesktopEngineError("protocol", "a tile came back the wrong size");
    return this.#shell.fromPixels(pixels, width, height);
  }

  /** A failed tile's error: `AbortError` for a cancelled one, else the main process's kind. */
  async #failure(response: Response): Promise<unknown> {
    const body: unknown = await response.json().catch(() => undefined);
    const error = engineError(body ?? { kind: `http-${response.status}`, message: response.statusText });
    return error.code === "cancelled" ? abortError() : error;
  }

  /** Queues `ticket` for one `cancel_tiles` with the others aborted in the same turn. */
  #cancel(ticket: number): void {
    this.#cancelled.push(ticket);
    if (this.#cancelled.length > 1) return;
    queueMicrotask(() => {
      const tickets = this.#cancelled;
      this.#cancelled = [];
      // Best effort: a tile already drawn is simply dropped on arrival.
      this.#shell.invoke("cancel_tiles", { tickets }).catch(() => undefined);
    });
  }

  /** Page `index`'s text runs and glyph quads, read by the engine (a page without text has no runs). */
  async pageText(index: number, options?: ViewerCallOptions): Promise<PageTextData> {
    const { runs, quads } = await this.#textOf(this.#shownDoc()).glyphs(index, options?.signal);
    // Each caller gets its own copy: the cached one stays whole.
    return { runs, quads: quads.slice() };
  }

  /** Shown document `doc`'s page text, made when first asked for. */
  #textOf(doc: number): DesktopText {
    let text = this.#text.get(doc);
    if (text === undefined) {
      text = new DesktopText(async (index) => {
        const json = await this.#shell.invoke<string>("page_text", { doc, index }).catch((e: unknown) => {
          throw engineError(e);
        });
        return JSON.parse(json) as PageGlyphsJson;
      });
      this.#text.set(doc, text);
    }
    return text;
  }

  readingOrder(_index: number, _options?: ViewerCallOptions): Promise<ReadingBlock[]> {
    return Promise.resolve([]);
  }

  structure(_options?: ViewerCallOptions): ReturnType<ViewerEngine["structure"]> {
    return Promise.resolve({ tagged: false });
  }

  pageLinks(_index: number, _options?: ViewerCallOptions): ReturnType<ViewerEngine["pageLinks"]> {
    return Promise.resolve([]);
  }

  pageAnnotations(_index: number, _options?: ViewerCallOptions): ReturnType<ViewerEngine["pageAnnotations"]> {
    return Promise.resolve([]);
  }

  /** The matches of `query` on each of `pages`, from the pages' text as the engine reads it. */
  find(
    query: string,
    find: FindOptions,
    pages: readonly number[],
    options?: ViewerCallOptions,
  ): Promise<FindPageResult[]> {
    return this.#textOf(this.#shownDoc()).find(query, find, pages, options?.signal);
  }

  /** Calls `listener` with each document whose edits are forgotten; returns the function that stops it. */
  whenDropped(listener: (doc: number) => void): () => void {
    this.#dropped.add(listener);
    return () => {
      this.#dropped.delete(listener);
    };
  }

  /** Forgets document `doc`'s edits: it closed, or reloaded as another document. */
  dropEdits(doc: number): void {
    for (const listener of [...this.#dropped]) listener(doc);
    this.#text.delete(doc);
    this.#reflows.delete(doc);
    this.#edits.delete(doc);
    this.#pagesNow.delete(doc);
    this.#blobs.delete(doc);
    void this.sources.closeAll(doc);
  }

  /** Whether any open document holds edits not yet saved. */
  get unsaved(): boolean {
    return this.unsavedSteps > 0;
  }

  /** The edits not yet saved, over every open document. */
  get unsavedSteps(): number {
    return [...this.#edits.values()].reduce((sum, edits) => sum + edits.history().unsaved, 0);
  }

  /** The open documents that hold edits not yet saved, by the main process's id. */
  get unsavedDocs(): number[] {
    return [...this.#edits].filter(([, edits]) => edits.history().unsaved > 0).map(([doc]) => doc);
  }

  /** Whether document `doc` holds edits not yet saved. */
  hasUnsaved(doc: number): boolean {
    return (this.#edits.get(doc)?.history().unsaved ?? 0) > 0;
  }

  /**
   * Applies `ops` to the shown document as one transaction, recorded as a step named `label`; the
   * engine draws the pages it touched from the edited file from then on.
   */
  applyEdit(ops: Parameters<ViewerEngine["applyEdit"]>[0], options?: { readonly label?: string }): Promise<EditResult> {
    const doc = this.#current?.doc;
    const sources = doc === undefined ? [] : this.sources.needed(doc, ops);
    return this.#edit((edits) => edits.apply(ops, options?.label ?? ops.map((op) => op.op).join(", "), sources));
  }

  undoEdit(): Promise<EditResult> {
    return this.#edit((edits) => edits.step(-1));
  }

  redoEdit(): Promise<EditResult> {
    return this.#edit((edits) => edits.step(1));
  }

  goToStep(position: number): Promise<EditResult> {
    return this.#edit((edits) => edits.goTo(position));
  }

  editHistory(): Promise<EditHistory> {
    const doc = this.#current?.doc;
    const edits = doc === undefined ? undefined : this.#edits.get(doc);
    return Promise.resolve(edits?.history() ?? NO_EDITS);
  }

  /**
   * Runs one edit session call on the shown document, then keeps its pages as the call left them
   * and tells the viewer (`edit`).
   */
  async #edit(call: (edits: DesktopEdits) => Promise<EditResult>): Promise<EditResult> {
    const { doc, edits } = this.#session();
    // Reads sent from here on read the page as the edit leaves it, not with those in flight.
    this.#editEpoch += 1;
    const result = await call(edits).finally(() => {
      this.#editEpoch += 1;
    });
    // Another document shows now: its pages and events are its own.
    if (this.#current?.doc !== doc) return result;
    this.#keepPages(doc);
    // Pages added, removed or moved shift every index after them; otherwise only the touched pages changed.
    this.#text.get(doc)?.forget(result.order === undefined ? result.pages.map((page) => page.index) : undefined);
    this.#reflows.delete(doc);
    this.#emit("edit", result);
    return result;
  }

  /**
   * What a sanitise of the shown document of `categories` would remove, with nothing removed: no
   * step, no change, so nothing is drawn again.
   */
  previewSanitise(categories: readonly string[]): Promise<NonNullable<EditResult["sanitised"]>> {
    return this.#session().edits.previewSanitise(categories);
  }

  /**
   * How the shown document is protected now (the engine's security JSON: its encryption, never a
   * key; what its limits forbid; a change waiting for the save; whether it asks for a password).
   */
  documentSecurity(): Promise<unknown> {
    return this.#session().edits.security();
  }

  /**
   * Gives the shown document's permissions password, which lifts its limits; rejects with
   * `wrong-password` when it doesn't match. The password goes to the engine with this call and is
   * kept only there.
   */
  authenticateOwner(password: string): Promise<unknown> {
    return this.#session().edits.authenticateOwner(password);
  }

  /** The shown document's edit session, made on its first call. */
  #session(): { readonly doc: number; readonly edits: DesktopEdits } {
    const current = this.#current;
    if (current === undefined) throw new DesktopEngineError("disposed", "no document is open");
    if (current.needsPassword) throw new DesktopEngineError("password-required", "this document needs its password");
    const { doc } = current;
    let edits = this.#edits.get(doc);
    if (edits === undefined) {
      const run = (request: EditRequest) =>
        this.#shell.invoke<EditOutcome>("edit_document", { doc, request }).then(
          (outcome) => {
            this.#pagesNow.set(doc, outcome.pages);
            return outcome;
          },
          (e: unknown) => {
            throw engineError(e);
          },
        );
      edits = new DesktopEdits(run, pagesOf(current), (sources) => this.sources.restore(doc, sources));
      this.#edits.set(doc, edits);
    }
    return { doc, edits };
  }

  /** The shown document `doc`'s pages as its last edit left them, in `current` and `document`. */
  #keepPages(doc: number): void {
    const current = this.#current;
    const pages = this.#pagesNow.get(doc);
    if (current?.doc !== doc || pages === undefined) return;
    this.#current = { ...current, pages, pageCount: pages.length };
    if (this.#document !== undefined)
      this.#document = { ...this.#document, pageCount: pages.length, pages: pagesOf({ pages }) };
  }

  /** How a save of the shown document with `options` would go. */
  async planSave(options: SaveOptions): Promise<PlannedSave> {
    const doc = this.#shownDoc();
    const plan = await this.#shell
      .invoke<Parameters<typeof plannedSave>[0]>("plan_save", { doc, options: asked(options) })
      .catch((e: unknown) => {
        throw engineError(e);
      });
    return plannedSave(plan);
  }

  /** What the Properties dialog shows of the shown document, with its edits so far. */
  properties(): Promise<DesktopProperties> {
    return this.#read("document_properties", {});
  }

  /**
   * What saving the shown document would break once `ops` are applied, before they are: each
   * signature restriction they violate, as the web reader's worker answers.
   */
  wouldViolate(ops: Parameters<ViewerEngine["wouldViolate"]>[0]): ReturnType<ViewerEngine["wouldViolate"]> {
    return this.#read("would_violate", { log: JSON.stringify({ v: 1, ops }) });
  }

  /** Page `index`'s boxes in user space as the edits leave them, for Page boxes…. */
  pageBoxes(index: number): ReturnType<ViewerClient["pageBoxes"]> {
    return this.#read("page_boxes", { index });
  }

  /** The label ranges as the edits leave them, for Page labels…. */
  labelRanges(): ReturnType<ViewerClient["labelRanges"]> {
    return this.#read("label_ranges", {});
  }

  /** The outline (bookmarks) as the edits leave it, top-level items with their children. */
  outline(): ReturnType<ViewerClient["outline"]> {
    return this.#read("outline", {});
  }

  /** Where the named destination `name` goes, or undefined when there is none by that name. */
  async namedDestination(name: string): ReturnType<ViewerClient["namedDestination"]> {
    return (
      (await this.#read<Awaited<ReturnType<ViewerClient["namedDestination"]>> | null>("named_destination", { name })) ??
      undefined
    );
  }

  /** Every named destination, sorted by name. */
  namedDestinations(): Promise<NamedDestinationEntry[]> {
    return this.#read("named_destinations", {});
  }

  /** How the document asks to be shown when it opens, as the edits leave it. */
  initialView(): ReturnType<ViewerClient["initialView"]> {
    return this.#read("initial_view", {});
  }

  /** The files the document carries, each once with what holds it. */
  attachments(): ReturnType<ViewerClient["attachments"]> {
    return this.#read("attachments", {});
  }

  /** The largest file, in bytes, the document can read back out and so attach. */
  attachmentLimit(): Promise<number> {
    return this.#read("attachment_limit", {});
  }

  /** How the embedded attachment `id`'s bytes compare with the checksum it states. */
  attachmentChecksum(id: string): Promise<ChecksumState> {
    return this.#read("attachment_checksum", { id });
  }

  /**
   * Asks for files to attach in the native dialog and has the engine keep each one's bytes for the
   * edit session: what comes back is each file's name, size, date and the ID an `attachFile` op names
   * it by. A file too large for the document comes back without one. The bytes never reach the
   * webview. Empty when the person cancels.
   */
  async pickAttachments(): Promise<PickedAttachment[]> {
    return this.#shell.invoke<PickedAttachment[]>("pick_attachments", { doc: this.#shownDoc() }).catch((e: unknown) => {
      throw engineError(e);
    });
  }

  /**
   * Saves the attached file `id`, exactly as attached, where the person chooses, suggested the name
   * `suggested`. Resolves to the file's name, or undefined when they cancel.
   */
  async saveAttachment(id: string, suggested: string): Promise<string | undefined> {
    const name = await this.#shell
      .invoke<string | null>("save_attachment", { doc: this.#shownDoc(), id, suggested })
      .catch((e: unknown) => {
        throw engineError(e);
      });
    return name ?? undefined;
  }

  /** The XMP packet as text, with the edits so far. */
  xmpPacket(): ReturnType<ViewerClient["xmpPacket"]> {
    return this.#read("xmp_packet", {});
  }

  /** The objects Lamina PDF added to page `index` as page content, in painting order, as the edits leave them. */
  addedObjects(index: number, options?: PageReadOptions): ReturnType<ViewerClient["addedObjects"]> {
    return this.#readPage("added_objects", { index }, options);
  }

  /** The objects page `index` draws, in painting order, as the edits leave them, with their boxes in page space. */
  contentObjects(index: number, options?: PageReadOptions): ReturnType<ViewerClient["contentObjects"]> {
    return this.#readPage("content_objects", { index }, options);
  }

  /** The points and the paint of the path `object` on page `index`, as the edits leave them. */
  pathDetails(index: number, object: ObjectRef, options?: PageReadOptions): ReturnType<ViewerClient["pathDetails"]> {
    return this.#readPage("path_details", { index, object: JSON.stringify(object) }, options);
  }

  /** The page marks on every page, page by page and backgrounds first, as the edits leave them. */
  pageMarks(): ReturnType<ViewerClient["pageMarks"]> {
    return this.#read("page_marks", {});
  }

  /** The document's metadata, Info and XMP read together, with the edits so far; unlike `properties`, it reads no other object. */
  metadata(): ReturnType<ViewerClient["metadata"]> {
    return this.#read("document_metadata", {});
  }

  /**
   * The document for reader mode as the edits leave it: its blocks in reading order, or why it
   * can't be read as a column. The engine reads a whole document for it, so the client keeps the
   * answer until an edit changes the document, and tries a failed read again next time.
   */
  reflow(): ReturnType<ViewerClient["reflow"]> {
    const doc = this.#current?.doc;
    // With no document, the read rejects as every other one does.
    if (doc === undefined) return this.#read("reflow", {});
    const kept = this.#reflows.get(doc);
    if (kept !== undefined) return kept;
    const read = this.#read<Awaited<ReturnType<ViewerClient["reflow"]>>>("reflow", {});
    this.#reflows.set(doc, read);
    read.catch(() => {
      if (this.#reflows.get(doc) === read) this.#reflows.delete(doc);
    });
    return read;
  }

  /** The runs of text page `index` shows, as the edits leave them, with their boxes in page space. */
  textRuns(index: number, options?: PageReadOptions): ReturnType<ViewerClient["textRuns"]> {
    return this.#readPage("text_runs", { index }, options);
  }

  /**
   * What an `editText` of `run` on page `index` to `text` would do, without doing it: the
   * characters the run's font can't draw, the font that would draw each, and how much wider the
   * line would grow.
   */
  planEditText(
    index: number,
    run: TextRunRef,
    text: string,
    fonts?: readonly AnnotFont[],
  ): ReturnType<ViewerClient["planEditText"]> {
    const page = this.#current?.pages[index];
    if (page === undefined) return Promise.reject(new DesktopEngineError("page-index-out-of-range", "no such page"));
    const op = { page: page.id, run, text, ...(fonts !== undefined && fonts.length > 0 ? { fonts: [...fonts] } : {}) };
    return this.#read("plan_edit_text", { op: JSON.stringify(op) });
  }

  /**
   * Keeps `bytes` (a picture or a font to place) in the shown document's edit session: the ID its
   * ops name them by. The client keeps the bytes too, to give a restarted engine again.
   */
  async addBlob(bytes: Uint8Array): Promise<string> {
    const doc = this.#shownDoc();
    const id = await this.#addBlob(doc, bytes);
    let kept = this.#blobs.get(doc);
    if (kept === undefined) {
      kept = new Map();
      this.#blobs.set(doc, kept);
    }
    kept.set(id, bytes);
    return id;
  }

  /**
   * Edit mode moves the web reader's document into a copy that lays out text; the engine lays it
   * out already, so there is nothing to do.
   */
  editInTextCopy(): Promise<void> {
    return Promise.resolve();
  }

  /** A contents page made from the bookmarks: the engine doesn't make one yet. */
  createContentsPage(): ReturnType<ViewerEngine["createContentsPage"]> {
    return notYet("make a contents page");
  }

  /** Importing comments: the engine doesn't read XFDF or FDF yet. */
  importComments(): ReturnType<ViewerEngine["importComments"]> {
    return notYet("import comments");
  }

  /**
   * Saves a copy of the shown document with `ops` applied, which a signature refused, to a new file
   * the person chooses in the native dialog, through `edits`, the viewer's session for it (the
   * copy runs after the edits before it). The document never takes the change. Resolves to the
   * copy's file name, or undefined when the person cancelled the dialog.
   */
  async copyWithTo(
    edits: { copyWith(ops: Parameters<ViewerEngine["applyEdit"]>[0], options: SaveOptions): Promise<unknown> },
    ops: readonly object[],
    options: SaveOptions,
  ): Promise<string | undefined> {
    const queued: QueuedCopy = { doc: this.#shownDoc(), ops, name: undefined };
    this.#copyTargets.push(queued);
    try {
      await edits.copyWith(ops as Parameters<ViewerEngine["applyEdit"]>[0], options);
      return queued.name;
    } catch (error) {
      if (error === SAVE_CANCELLED) return undefined;
      throw error;
    } finally {
      const left = this.#copyTargets.indexOf(queued);
      if (left >= 0) this.#copyTargets.splice(left, 1);
    }
  }

  /**
   * The edit session's copy-with-a-change step, which on the desktop is the whole copy: the main
   * process asks where it goes and writes it ({@link copyWithTo} says what for). The copy holds no
   * bytes, since they never reach the webview; the session's undone steps are gone, as the change
   * cleared them in the engine.
   */
  async copyWithEdit(_ops: unknown, options: SaveOptions): Promise<EditedCopy> {
    const queued = this.#copyTargets.shift();
    if (queued === undefined) throw new DesktopEngineError("unsupported", "the desktop copies through copyWithTo");
    const { doc } = queued;
    const name = await this.#shell
      .invoke<string | null>("save_copy_with", {
        doc,
        log: JSON.stringify({ v: 1, ops: queued.ops }),
        options: asked(options),
      })
      .catch(async (e: unknown) => {
        const error = engineError(e);
        // A failure after the engine applied the change: it cleared the engine's redo stack too.
        if (error.code === "edit-diverged" || (error.code === "save-refused" && error.message !== "no-change"))
          await this.#edits.get(doc)?.undoneCleared();
        throw error;
      });
    if (name === null) throw SAVE_CANCELLED;
    queued.name = name;
    const history = (await this.#edits.get(doc)?.undoneCleared()) ?? NO_EDITS;
    return { bytes: new Uint8Array(0), report: {} as EditedCopy["report"], history };
  }

  /** Gives document `doc`'s edit session `bytes`; the ID they go by. */
  #addBlob(doc: number, bytes: Uint8Array): Promise<string> {
    return this.#shell.send<string>("add_blob", bytes, { doc: String(doc) }).catch((e: unknown) => {
      throw engineError(e);
    });
  }

  /**
   * One of Edit mode's reads of a page: after the tiles on screen unless `urgent`, and one engine
   * call for the same read sent again while it is in flight, until the next edit changes the page.
   * With no document shown it fails as `#read` does, by rejecting.
   */
  #readPage<T>(command: PageReadCommand, args: PageReadArgs, options: PageReadOptions = {}): Promise<T> {
    if (this.current === undefined) return this.#read<T>(command, args);
    const key = JSON.stringify([command, this.#shownDoc(), this.#editEpoch, args.index, args.object ?? null]);
    const urgent = options.urgent === true;
    const inFlight = this.#pageReads.get(key);
    // A read a person waits on joins one already in flight only if that one is urgent too.
    const joins = inFlight !== undefined && (inFlight.urgent || !urgent);
    if (joins) return inFlight.read as Promise<T>;
    const read = this.#read<T>(command, urgent ? { ...args, urgent } : args);
    this.#pageReads.set(key, { read, urgent });
    const settled = () => {
      if (this.#pageReads.get(key)?.read === read) this.#pageReads.delete(key);
    };
    read.then(settled, settled);
    return read;
  }

  /** The engine's JSON answer to `command` about the shown document, parsed. */
  async #read<T>(command: string, args: Record<string, unknown>): Promise<T> {
    const doc = this.#shownDoc();
    const json = await this.#shell.invoke<string>(command, { doc, ...args }).catch((e: unknown) => {
      throw engineError(e);
    });
    return JSON.parse(json) as T;
  }

  /**
   * Saves the shown document to `target` through `edits`, the viewer's session for it, which runs
   * the save after the edits before it and marks its history saved. Undefined when the user
   * cancelled Save as's dialog.
   */
  async saveTo(
    edits: { save(options: SaveOptions, write: () => Promise<void>): Promise<unknown> },
    target: SaveTarget,
    options: SaveOptions,
  ): Promise<DesktopSaved | undefined> {
    const queued: QueuedSave = { doc: this.#shownDoc(), target, saved: undefined };
    this.#saveTargets.push(queued);
    try {
      await edits.save(options, () => Promise.resolve());
      return queued.saved;
    } catch (error) {
      if (error === SAVE_CANCELLED) return undefined;
      throw error;
    } finally {
      // A save the session refused before it ran never took its target.
      const left = this.#saveTargets.indexOf(queued);
      if (left >= 0) this.#saveTargets.splice(left, 1);
    }
  }

  /**
   * The edit session's copy step, which on the desktop is the whole save: the main process writes
   * the file and the engine adopts it ({@link saveTo} says where). The copy holds no bytes, since
   * they never reach the webview, and {@link adoptEdits} marks the history saved.
   */
  async copyEdits(options: SaveOptions): Promise<SavedCopy> {
    const queued = this.#saveTargets.shift();
    if (queued === undefined) throw new DesktopEngineError("unsupported", "the desktop saves through saveTo");
    // The document the save was asked for, whichever tab shows now.
    const { doc } = queued;
    const { command, args } = saveCall(doc, queued.target, options);
    const saved = await this.#shell.invoke<DesktopSaved | null>(command, args).catch((e: unknown) => {
      throw engineError(e);
    });
    if (saved === null) throw SAVE_CANCELLED;
    queued.saved = saved;
    if (this.#current?.doc === doc && saved.name !== this.#current.name)
      this.#current = { ...this.#current, name: saved.name };
    const token = this.#nextSave++;
    this.#adopting.set(token, { doc, historyCleared: saved.historyCleared });
    const report = { metadataNotUpdated: saved.metadataNotUpdated, historyCleared: saved.historyCleared };
    return { token, bytes: new Uint8Array(0), report: report as unknown as SavedCopy["report"] };
  }

  /** The history once the save `token` names is in place: saved at the point it wrote. */
  async adoptEdits(token: number): Promise<EditHistory> {
    const adopting = this.#adopting.get(token);
    this.#adopting.delete(token);
    if (adopting === undefined) throw new DesktopEngineError("unsupported", "no such save");
    return (await this.#edits.get(adopting.doc)?.saved(adopting.historyCleared)) ?? NO_EDITS;
  }

  /** The shown document's id. @throws DesktopEngineError when none is shown. */
  #shownDoc(): number {
    const doc = this.#current?.doc;
    if (doc === undefined) throw new DesktopEngineError("disposed", "no document is open");
    return doc;
  }
}
