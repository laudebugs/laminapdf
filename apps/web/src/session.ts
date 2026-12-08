// The reader's engine: one document worker and the view over it (a session), the controller that
// runs the reader's lifecycle, and what the chrome shows about the open document. The backend's
// WebAssembly starts loading as soon as the app does, so a file chosen meanwhile waits only for
// what is left. Switching backend (the #debug menu) starts a new session and reopens the file.
// A remote file (`#url=`) is a PlatformFile that names its address: the document worker fetches
// it, so its bytes never reach this page.

import pdfiumWasm from "@embedpdf/pdfium/pdfium.wasm?url";
import type {
  AddedObject,
  AnnotFont,
  ArticleThread,
  AttachmentFile,
  Collection,
  ContentTextRun,
  DocumentAttachment,
  DocumentMetadata,
  InitialView,
  ObjectRef,
  Op,
  PageBoxesRead,
  PageLabelRange,
  PageMarkInfo,
  PageObject,
  PathDetails,
  ReplacementPlan,
  SaveOptions,
  SaveReport,
  TextEditReport,
  TextReplacement,
  TextRunRef,
  Violation,
  XmpText,
} from "@laminapdf/sdk";
import type {
  DebugBackend,
  ExternalStore,
  OpenedDocument,
  Platform,
  PlatformFile,
  RemoteFailureReason,
  RepairKind,
  SaveResult,
} from "@laminapdf/ui";
import {
  fromFile,
  message,
  type OutlineModel,
  outlineModel,
  pageLabel,
  quarterTurn,
  ReaderController,
} from "@laminapdf/ui";
import {
  createViewer,
  type LinkLayerOptions,
  type LinkWords,
  type OpenableLink,
  type PageReadOptions,
  type PrintedPage,
  type PrintOptions,
  type RenderedBitmap,
  type SourceInit,
  ThumbnailStrip,
  type Viewer,
  ViewerClient,
} from "@laminapdf/viewer";
import { spokenPage } from "./announce.tsx";
import { type DocumentWarning, repairsFrom } from "./document.ts";
import type { NetworkMonitor } from "./network/monitor.ts";
import { pageAddress } from "./open/history.ts";
import type { FragmentPlace } from "./open/navigation.ts";
import { remoteFile, remoteUrlOf } from "./open/remote-file.ts";
import type { PageInfo } from "./outline.ts";
import { type KeptView, keptPosition, type PositionRecorder, recordPosition } from "./reading/positions.ts";
import { readChoices } from "./storage-choices.ts";

/** A document's properties, as the document worker reads them. */
export type DocumentProperties = Awaited<ReturnType<ViewerClient["properties"]>>;

/** A document for reader mode, as the document worker reads it. */
export type DocumentReflow = Awaited<ReturnType<ViewerClient["reflow"]>>;

/** One backend's document worker and the view over it. */
interface Session {
  readonly backend: DebugBackend;
  readonly client: ViewerClient;
  readonly viewer: Viewer;
  /** The rail's Pages tab. */
  readonly strip: ThumbnailStrip;
}

/** A save that wrote the file: its name, the save's report, and whether it went as a download. */
export interface SavedFile {
  readonly name: string;
  readonly report: SaveReport;
  readonly downloaded: boolean;
}

/** Thrown inside a save's write when its dialog was cancelled, so the document stays unsaved without a failure. */
const CANCELLED = Symbol("cancelled");

/** Where an outline item goes in the viewer. */
type OutlineDestination = Parameters<Viewer["goToDestination"]>[0];

/** What the chrome shows besides the reader's lifecycle. */
export interface EngineState {
  readonly backend: DebugBackend;
  /** The view, once its backend has loaded. */
  readonly viewer: Viewer | undefined;
  /** The rail's thumbnails of the same pages. */
  readonly strip: ThumbnailStrip | undefined;
  /** The open document's pages (sizes and labels), empty while none is open. */
  readonly pages: readonly PageInfo[];
  /** The open document's outline once the Outline tab asked for it (`loadOutline`). */
  readonly outline: OutlineModel<OutlineDestination> | "loading" | "failed" | undefined;
  /** The open document's metadata title, when it has one. */
  readonly title: string | undefined;
  /** The open document's repairs, one per warning code. */
  readonly repairs: readonly RepairKind[];
  /** For #debug: the backend's name and version, and how long the open took to paint page 1. */
  readonly timing: { readonly backend: string; readonly firstPageMs: number } | undefined;
  /** Why the address's `#url=` link can't be opened, until another document opens or the reader closes. */
  readonly linkProblem: Exclude<RemoteFailureReason, "cors"> | undefined;
  /** A web or email link in the document waiting for the reader to confirm it (R07). */
  readonly externalLink: OpenableLink | undefined;
  /** The open document's fingerprint, the key of its reading position. */
  readonly fingerprint: string | undefined;
  /** The page (0-based) the open document came back at, where its reader stopped last time. */
  readonly resumedAt: number | undefined;
  /** When the open document was opened (ms since the epoch): the History tab's first row. */
  readonly openedAt: number | undefined;
  /** The document worker restarted and couldn't apply the unsaved edits again; counts each time. */
  readonly editsLost: number;
  /**
   * How the open document asked to be shown when it opened (O13), read once its first page
   * painted: the shell shows the panel it asks for. Undefined until read, and when it can't be.
   */
  readonly opening: InitialView | undefined;
  /**
   * The open document's article threads, read with `opening`; empty without any. Each document's
   * threads are a new list, which thread-parts.ts keys the part followed last by.
   */
  readonly threads: readonly ArticleThread[];
  /**
   * The files the open document carries (O14), read with `opening` and again after every edit,
   * undo or redo; empty without any.
   */
  readonly attachments: readonly DocumentAttachment[];
  /** The portfolio the open document is (`/Collection`), read with `attachments`; undefined for one that isn't. */
  readonly collection: Collection | undefined;
  /** The largest file, in bytes, the open document can read back out and so attach; undefined until read. */
  readonly attachmentLimit: number | undefined;
}

/** Reports a failed read, which the reader goes on without (the worker says why). */
function reportAndForget(error: unknown): undefined {
  reportError(error);
  return undefined;
}

/** No threads: the Threads tab stays away. */
const NO_THREADS: readonly ArticleThread[] = [];

/** No attachments: in Read, the Attachments tab stays away. */
const NO_ATTACHMENTS: readonly DocumentAttachment[] = [];

/** An edit, as the view applies it. */
type Ops = Parameters<Viewer["applyEdit"]>[0];

/** #debug's log of a link the layer never follows (R07: actions are never run). */
const logInert: NonNullable<LinkLayerOptions["onInert"]> = (link, note) =>
  console.debug("link not followed:", link.kind, note);

/** The link layer's words, from the catalogue. */
const LINK_WORDS: LinkWords = {
  page: (page) => message("link.page", { page: page + 1 }),
  nextPage: message("link.nextPage"),
  previousPage: message("link.previousPage"),
  firstPage: message("link.firstPage"),
  lastPage: message("link.lastPage"),
  otherFile: (file) => (file === undefined ? message("link.otherFile.unnamed") : message("link.otherFile", { file })),
  refused: (uri) => message("link.refused", { uri }),
  unsupported: message("link.unsupported"),
  broken: message("link.broken"),
};

/**
 * Starts `backend`'s document worker and makes a view over it, whose web links `onExternal`
 * receives for confirming; `debug` (#debug) outlines text spans and logs links never followed.
 */
async function startSession(
  backend: DebugBackend,
  debug: boolean,
  onExternal: (link: OpenableLink) => void,
  pageName: (index: number, count: number) => string,
): Promise<Session> {
  const client = await ViewerClient.create({
    backend: backend === "pdfium" ? { backend: "pdfium", wasm: pdfiumWasm } : { backend: "hayro" },
  });
  const viewer = createViewer({
    client,
    text: { outline: debug },
    // An internal link's address keeps the fragment's `url`, so a new tab opens the same document there.
    links: {
      href: (page) => pageAddress(location, page),
      onExternal,
      words: LINK_WORDS,
      ...(debug ? { onInert: logInert } : {}),
    },
    // Each page is a region named by its label and position; a jump moves focus to its page.
    pages: { name: pageName, roleDescription: message("viewer.page.role"), focusOnJump: true },
  });
  return { backend, client, viewer, strip: new ThumbnailStrip(client, viewer, { name: message("shell.rail.pages") }) };
}

/** What the document worker opens for `file`: the File itself, never a copy of its bytes; a remote file's address. */
async function sourceOf(file: PlatformFile): Promise<SourceInit> {
  const url = remoteUrlOf(file);
  if (url !== undefined) return { url };
  const { handle } = file;
  if (handle instanceof Blob) return handle;
  if (handle !== undefined) return handle.getFile();
  return file.read(0, file.size);
}

/** Resolves true on the first animation frame where `done()` holds, or false once `stale()` does. */
function whenPainted(done: () => boolean, stale: () => boolean): Promise<boolean> {
  return new Promise((resolve) => {
    const check = () => {
      if (stale()) resolve(false);
      else if (done()) resolve(true);
      else requestAnimationFrame(check);
    };
    requestAnimationFrame(check);
  });
}

/** What the document worker answers an open with: pages, title, fingerprint. */
type OpenedFile = Awaited<ReturnType<ViewerClient["open"]>>;

/** The reader's engine, as an external store for React (`useStoreState`). */
export class Engine implements ExternalStore<EngineState> {
  /** The reader's lifecycle: the chrome's controls call it, and it calls `open` below. */
  readonly reader: ReaderController;
  readonly #listeners = new Set<() => void>();
  #session: Promise<Session>;
  /** The file open now, for reopening it in another backend. */
  #file: PlatformFile | undefined;
  /** Counts opens and backend switches: an open that isn't the latest shows and closes nothing. */
  #turn = 0;
  /**
   * Warnings received since the last open answered. The worker opens one file at a time and sends
   * a file's warnings before its answer, so each answer takes exactly its own.
   */
  #incoming: DocumentWarning[] = [];
  #state: EngineState;
  /** What is read once per open document (`#turn`): its properties, its reflow. */
  readonly #once = new Map<string, { readonly turn: number; readonly read: Promise<unknown> }>();
  /** Where to go once `file` has opened (from `#page=` or `#nameddest=`): only that open uses it. */
  #place: { readonly file: PlatformFile; readonly place: FragmentPlace } | undefined;

  /** #debug outlines each text span, to check it lies over its glyphs. */
  readonly #outline: boolean;

  /** Where the document worker's requests are counted (the page's are counted by page-feed.ts). */
  readonly #network: NetworkMonitor | undefined;

  /** Where reading positions are kept. */
  readonly #platform: Platform;

  /** Records the open document's position. */
  #recording: PositionRecorder | undefined;

  constructor(
    platform: Platform,
    backend: DebugBackend,
    options: { readonly outlineText?: boolean; readonly network?: NetworkMonitor } = {},
  ) {
    this.#outline = options.outlineText === true;
    this.#network = options.network;
    this.reader = new ReaderController(platform, (file, password) => this.#open(file, password));
    this.#state = {
      backend,
      viewer: undefined,
      strip: undefined,
      pages: [],
      outline: undefined,
      title: undefined,
      repairs: [],
      timing: undefined,
      linkProblem: undefined,
      externalLink: undefined,
      fingerprint: undefined,
      resumedAt: undefined,
      openedAt: undefined,
      editsLost: 0,
      opening: undefined,
      threads: NO_THREADS,
      attachments: NO_ATTACHMENTS,
      collection: undefined,
      attachmentLimit: undefined,
    };
    this.#platform = platform;
    this.#session = this.#start(backend);
  }

  getState = (): EngineState => this.#state;

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** Opens the remote file at `url`, then goes to `place` when given. */
  openRemote(url: string, place?: FragmentPlace): Promise<void> {
    const file = remoteFile(url);
    this.#place = place === undefined ? undefined : { file, place };
    return this.reader.open(file);
  }

  /**
   * Shows why the address's link can't be opened, in place of the home screen, once the close
   * guard lets the open document go; resolves whether it did.
   */
  async showLinkProblem(problem: Exclude<RemoteFailureReason, "cors">): Promise<boolean> {
    if (!(await this.reader.requestClose())) return false;
    this.#set({ linkProblem: problem });
    return true;
  }

  /** Asks the reader to confirm the web link `link`, as the link layer read it. */
  confirmExternalLink(link: OpenableLink): void {
    this.#set({ externalLink: link });
  }

  /** The external link was opened, copied and closed, or cancelled: nothing waits any more. */
  closeExternalLink(): void {
    this.#set({ externalLink: undefined });
  }

  /** Clears a link problem: the home screen shows again. */
  dismissLinkProblem(): void {
    this.#set({ linkProblem: undefined });
  }

  /**
   * Reads the open document's outline, once: the Outline tab shows it. `again` reads it after an
   * edit, undo or redo that may have changed it, keeping the last one shown while it reads (and
   * doing nothing before the tab read one); a read that fails says so either way.
   */
  async loadOutline(again = false): Promise<void> {
    const { outline } = this.#state;
    if ((again ? typeof outline !== "object" : outline !== undefined) || this.reader.getState().phase !== "open")
      return;
    const turn = this.#turn;
    if (!again) this.#set({ outline: "loading" });
    const session = await this.#session;
    try {
      const nodes = await session.client.outline();
      // Another document opened meanwhile: its own tab asks again.
      if (turn === this.#turn) this.#set({ outline: outlineModel(nodes, this.#state.pages) });
    } catch (error) {
      // The tab says the outline couldn't be read, rather than that there is none (after an edit
      // too: the outline it shows would be out of date).
      if (turn === this.#turn) this.#set({ outline: "failed" });
      reportError(error);
    }
  }

  /** The open document's view and its worker client, for the parts that load later (bookmarks.tsx). */
  view(): Promise<{ readonly viewer: Viewer; readonly client: ViewerClient }> {
    return this.#session;
  }

  /** `read` once per open document under `key`; a failed read isn't kept, so the next caller asks again. */
  #readOnce<T>(key: string, read: (client: ViewerClient) => Promise<T>): Promise<T> {
    const turn = this.#turn;
    const kept = this.#once.get(key);
    if (kept?.turn === turn) return kept.read as Promise<T>;
    const reading = this.#session.then((session) => read(session.client));
    reading.catch(() => {
      if (this.#once.get(key)?.read === reading) this.#once.delete(key);
    });
    this.#once.set(key, { turn, read: reading });
    return reading;
  }

  /**
   * The open document's properties, read once per document: the properties dialog and the print
   * dialog (for the author's permissions) share them.
   */
  properties(): Promise<DocumentProperties> {
    return this.#readOnce("properties", (client) => client.properties());
  }

  /** The open document for reader mode, read once per document. */
  reflow(): Promise<DocumentReflow> {
    return this.#readOnce("reflow", (client) => client.reflow());
  }

  /** Part of a page drawn by the document worker: a reader-mode crop. */
  async renderPart(request: Parameters<ViewerClient["render"]>[0], signal: AbortSignal): Promise<RenderedBitmap> {
    return (await this.#session).client.render(request, { signal, priority: "visible" });
  }

  /**
   * The open file's bytes exactly as opened, for Download a copy: a local file's own bytes, read
   * here; a remote file's from the document worker, which has them cached or fetches them again
   * from its host. An encrypted file stays encrypted.
   */
  async originalBytes(): Promise<{ readonly name: string; readonly bytes: Uint8Array }> {
    const file = this.#file;
    if (file === undefined) throw new Error("no document is open");
    const bytes =
      remoteUrlOf(file) !== undefined ? await (await this.#session).client.fileBytes() : await file.read(0, file.size);
    return { name: file.name, bytes };
  }

  /**
   * Saves the open document's edits (E1 plan §7): the document worker writes a copy with
   * `options`, the platform writes it where the file lives (in place where it can, else through
   * the save dialog, else as a download; `pick` always asks where), and only then does the
   * document take the copy as saved, so a failed write leaves every edit unsaved. The file read
   * from then on is the one saved. Resolves undefined when the save dialog was cancelled.
   */
  async saveEdits(options: SaveOptions, where: "auto" | "pick"): Promise<SavedFile | undefined> {
    const file = this.#file;
    if (file === undefined) throw new Error("no document is open");
    const { viewer } = await this.#session;
    let written: SaveResult | undefined;
    const copy = await viewer.edits
      .save(options, async (copy) => {
        written =
          where === "auto" && file.writable
            ? await this.#platform.saveInPlace(file, copy.bytes)
            : await this.#platform.saveAs(copy.bytes, file.name);
        if (!written.saved) throw CANCELLED;
      })
      .catch((error: unknown) => {
        if (error === CANCELLED) return undefined;
        throw error;
      });
    if (copy === undefined || written === undefined || !written.saved) return undefined;
    // After a download the file is the bytes downloaded: the next save is again against them.
    this.#file =
      written.file ?? fromFile(new File([copy.bytes as BlobPart], written.name, { type: "application/pdf" }));
    return { name: written.name, report: copy.report, downloaded: written.file === undefined };
  }

  /** The open document with its edits, as a save with `options` writes it, which leaves it unsaved (Download a copy). */
  async copyEdits(options: SaveOptions): Promise<{ readonly name: string; readonly bytes: Uint8Array }> {
    const file = this.#file;
    if (file === undefined) throw new Error("no document is open");
    const { viewer } = await this.#session;
    const copy = await viewer.edits.copy(options);
    return { name: file.name, bytes: copy.bytes };
  }

  /**
   * The open document as a save with `options` writes it with `ops` applied, which the document
   * never takes (Save a copy of a change a signature refused): it stays as it was.
   */
  async copyWithEdit(
    ops: readonly Op[],
    options: SaveOptions,
  ): Promise<{ readonly name: string; readonly bytes: Uint8Array }> {
    const file = this.#file;
    if (file === undefined) throw new Error("no document is open");
    const { viewer } = await this.#session;
    const copy = await viewer.edits.copyWith(ops, options);
    return { name: file.name, bytes: copy.bytes };
  }

  /** Page `index` of the open document drawn for printing, by the document worker. */
  async printPage(index: number, options: PrintOptions, signal: AbortSignal): Promise<PrintedPage> {
    return (await this.#session).client.printPage(index, options, { signal });
  }

  /** Goes to outline item `id` of the open document. */
  async goToOutlineItem(id: string): Promise<void> {
    const outline = this.#state.outline;
    const target = typeof outline === "object" ? outline.targets.get(id) : undefined;
    if (target !== undefined) (await this.#session).viewer.jumpToDestination(target);
  }

  /** Goes to `place` in the open document, or in the one opening once it opens. */
  goTo(place: FragmentPlace): void {
    const state = this.reader.getState();
    if (state.phase === "open") void this.#goTo(place);
    else if (state.phase !== "empty" && state.phase !== "error") this.#place = { file: state.file, place };
  }

  /**
   * Goes to `place` in the open document: a page, or a named destination it has. A name the
   * document lacks moves nothing, as in pdf.js; a destination that can't be read is reported.
   */
  async #goTo(place: FragmentPlace): Promise<void> {
    const session = await this.#session;
    if ("page" in place) {
      session.viewer.goToPage(place.page - 1);
      return;
    }
    try {
      const target = await session.client.namedDestination(place.dest);
      if (target !== undefined) session.viewer.goToDestination(target);
    } catch (error) {
      reportError(error);
    }
  }

  /**
   * What saving the open document with `ops` applied would break, before they apply (E2 plan §6):
   * each signature restriction they violate. Empty without a document.
   */
  async wouldViolate(ops: readonly Op[]): Promise<Violation[]> {
    const session = await this.#session;
    return session.client.wouldViolate(ops);
  }

  /** Page `index`'s boxes in user space, as the open document's edits leave them, for Page boxes…. */
  async pageBoxes(index: number): Promise<PageBoxesRead> {
    const session = await this.#session;
    return session.client.pageBoxes(index);
  }

  /** The objects Lamina PDF added to page `index` as page content, as the open document's edits leave them (Edit mode's handles). */
  async addedObjects(index: number, read?: PageReadOptions): Promise<AddedObject[]> {
    const session = await this.#session;
    return session.client.addedObjects(index, read);
  }

  /** The objects page `index` draws, in painting order, as the open document's edits leave them (what Select picks that the file already had). */
  async contentObjects(index: number, read?: PageReadOptions): Promise<PageObject[]> {
    const session = await this.#session;
    return session.client.contentObjects(index, read);
  }

  /** The points and the paint of the path `object` on page `index`, as the open document's edits leave them (the Edit points inspector). */
  async pathDetails(index: number, object: ObjectRef, read?: PageReadOptions): Promise<PathDetails> {
    const session = await this.#session;
    return session.client.pathDetails(index, object, read);
  }

  /** Every page's page marks as the open document's edits leave them (Manage page marks). */
  async pageMarks(): Promise<PageMarkInfo[][]> {
    const session = await this.#session;
    return session.client.pageMarks();
  }

  /** The file of the picture the page mark `id` on page `index` shows, as the open document keeps it. */
  async pageMarkPicture(index: number, id: string): Promise<Uint8Array | undefined> {
    const session = await this.#session;
    return session.client.pageMarkPicture(index, id);
  }

  /** The runs of text page `index` shows as the open document's edits leave them, for the page marks dialog's overlap notice. */
  async textRuns(index: number, read?: PageReadOptions): Promise<ContentTextRun[]> {
    const session = await this.#session;
    return session.client.textRuns(index, read);
  }

  /**
   * What `editText` would do on page `index`, without doing it: the characters the run's font can't
   * draw, the font that would draw each and how much wider the line would grow (Edit text's notice).
   */
  async planEditText(
    index: number,
    run: TextRunRef,
    text: string,
    fonts?: readonly AnnotFont[],
  ): Promise<TextEditReport> {
    const session = await this.#session;
    return session.client.planEditText(index, run, text, fonts);
  }

  /** What each match of a `replaceText` op would do, without doing it (the find bar's Replace). */
  async planReplaceText(edits: readonly TextReplacement[]): Promise<ReplacementPlan[]> {
    const session = await this.#session;
    return session.client.planReplaceText(edits);
  }

  /** The open document's page label ranges as its edits leave them, for Page labels…. */
  async labelRanges(): Promise<PageLabelRange[]> {
    const session = await this.#session;
    return session.client.labelRanges();
  }

  /**
   * Page `index` of the open document drawn at `scale` (1 = 72 dpi) for the page grid, behind the
   * pages in view; the caller closes the bitmap.
   */
  async thumbnail(index: number, scale: number, signal: AbortSignal): Promise<RenderedBitmap> {
    const session = await this.#session;
    return session.client.render({ page: index, scale }, { priority: "background", signal });
  }

  /**
   * Turns page `index` of the open document a quarter (`delta` 90 clockwise, -90 the other way),
   * as one step of the edit session, named by the page's label. The op sets the rotation, so the
   * new one is worked out from the page's own.
   */
  async rotatePage(index: number, delta: 90 | -90): Promise<void> {
    const session = await this.#session;
    const page = session.client.document?.pages[index];
    if (page === undefined) return;
    const ops = [quarterTurn(page, delta)] as unknown as Ops;
    const label = message("edit.rotate.label", { page: pageLabel(this.#state.pages, index) });
    await session.viewer.edits.apply(ops, label);
  }

  /**
   * What the properties dialog edits (O04): the open document's metadata as its edits leave it.
   * Undefined when the document can't be edited (encrypted, or its edits diverged). A removal the
   * dialog applies makes the next save rewrite the whole file (the edit session sees to it), so no
   * earlier version keeps the removed value.
   */
  async editableMetadata(): Promise<{ metadata: DocumentMetadata; xmp: XmpText } | undefined> {
    const { client, viewer } = await this.#session;
    const { blocked, forbidden } = viewer.edits.getState();
    // The file's limits forbid changing its content (bit 4): its properties show, read-only.
    if (blocked !== undefined || forbidden.includes("edit")) return undefined;
    const [metadata, xmp] = await Promise.all([client.metadata(), client.xmpPacket()]);
    return { metadata, xmp };
  }

  /**
   * Applies `ops` to the open document as one step of the edit session, named `label`, as the
   * properties dialog's Apply does (O04). Nothing reaches the file until a save.
   */
  async applyEdits(ops: Op[], label: string): Promise<void> {
    const session = await this.#session;
    await session.viewer.edits.apply(ops, label);
  }

  /**
   * Reads how the open document asks to be shown and its article threads, once its first page
   * painted (O13, E3 plan §5), and goes to its opening page and zoom when `go`: no address
   * fragment named a place and no kept position wins, and the reader hasn't moved since.
   */
  async #readOpening(session: Session, latest: () => boolean, go: boolean): Promise<void> {
    // Apart, so a file whose threads can't be read still opens as it asks, and the reverse.
    const [opening, threads, attachments, collection, attachmentLimit] = await Promise.all([
      session.client.initialView().catch(reportAndForget),
      session.client.threads().catch(reportAndForget),
      session.client.attachments().catch(reportAndForget),
      session.client.collection().catch(reportAndForget),
      session.client.attachmentLimit().catch(reportAndForget),
    ]);
    if (!latest()) return;
    this.#set({
      ...(opening === undefined ? {} : { opening }),
      ...(threads === undefined ? {} : { threads }),
      ...(attachments === undefined ? {} : { attachments }),
      collection,
      attachmentLimit,
    });
    const state = session.viewer.getState();
    if (go && opening?.open.kind === "page" && state.currentPage === 0 && state.scrollTop === 0) {
      session.viewer.goToDestination(opening.open.target);
    }
  }

  /** The bytes of the open document's attachment `id`, exactly as attached, and its checksum's verdict. */
  async attachmentBytes(id: string): Promise<AttachmentFile> {
    const session = await this.#session;
    return session.client.attachmentBytes(id);
  }

  /**
   * Keeps `bytes` in the open document's session and answers their ID, which an `attachFile` edit
   * names them by (O14's Add file…); a restarted worker gets them again with the edits.
   */
  async addBlob(bytes: Uint8Array): Promise<string> {
    const session = await this.#session;
    return session.client.addBlob(bytes);
  }

  /** Reads the open document's attachments again, as its edits leave them. */
  async #readAttachments(session: Promise<Session>, client: ViewerClient): Promise<void> {
    const attachments = await client.attachments().catch(reportAndForget);
    if (this.#session === session && attachments !== undefined) this.#set({ attachments });
  }

  /** The open document's initial view as its edits leave it, for the dialog. */
  async initialView(): Promise<InitialView> {
    const session = await this.#session;
    return session.client.initialView();
  }

  /** Moves to `backend`: a new document worker, and the open file reopened in it. */
  async switchBackend(backend: DebugBackend): Promise<void> {
    if (backend === this.#state.backend) return;
    const old = this.#session;
    const file = this.#file;
    // The old view is about to go: its position is saved and recording stops with it (the close
    // below is no longer the latest open, so it leaves the recorder alone).
    this.#stopRecording();
    this.reader.close();
    this.#turn += 1;
    this.#set({ backend, viewer: undefined, strip: undefined });
    this.#session = this.#start(backend);
    void old.then(({ client, viewer, strip }) => {
      strip.destroy();
      viewer.destroy();
      client.terminate();
    });
    if (file !== undefined) await this.reader.open(file, { discard: true });
  }

  #start(backend: DebugBackend): Promise<Session> {
    const session = startSession(
      backend,
      this.#outline,
      (link) => this.confirmExternalLink(link),
      (index) => spokenPage(this.#state.pages, index),
    );
    session.then(
      (started) => {
        if (this.#session !== session) return;
        started.client.on("warning", (warning) => {
          this.#incoming.push(warning as DocumentWarning);
        });
        // A restarted worker can't reopen an encrypted file: the password lived only in the old
        // one, and this page never kept it. Opening the file again asks for it.
        started.client.on("password-required", () => {
          const file = this.#file;
          if (this.#session === session && file !== undefined) void this.reader.open(file, { discard: true });
        });
        this.#watchWorkerNetwork(started.client);
        this.#followEdits(session, started.client);
        this.#set({ viewer: started.viewer, strip: started.strip });
      },
      // A backend that can't load fails the next open, which the reader reports.
      () => undefined,
    );
    return session;
  }

  /**
   * Keeps the pages' sizes, rotations and order as edits change them (the outline, the labels and
   * the page grid read them), and counts the times a restarted worker lost the unsaved edits.
   */
  #followEdits(session: Promise<Session>, client: ViewerClient): void {
    client.on("edit", ({ pages, order, relabelled }) => {
      if (this.#session !== session) return;
      // An edit, undo or redo may have attached, changed or deleted a file, and the result doesn't
      // say which ops it made: the tab's list is read again after each.
      void this.#readAttachments(session, client);
      // An edit that inserted, deleted or moved pages gives the whole list in its new order, and
      // one that changed the labels gives every page with its new label.
      const list = order ?? relabelled;
      if (list !== undefined) {
        this.#set({ pages: [...list] });
        return;
      }
      if (pages.length === 0) return;
      const next = [...this.#state.pages];
      for (const page of pages) if (page.index < next.length) next[page.index] = page;
      this.#set({ pages: next });
    });
    client.on("restarted", ({ edits }) => {
      if (this.#session !== session) return;
      if (edits === "lost") this.#set({ editsLost: this.#state.editsLost + 1, pages: client.document?.pages ?? [] });
    });
  }

  /**
   * Counts the document worker's requests: its events from now on, and its whole log, which
   * holds what it requested before anyone listened (loading the backend). A restarted worker is a
   * new worker, with a log of its own.
   */
  #watchWorkerNetwork(client: ViewerClient): void {
    const network = this.#network;
    if (network === undefined) return;
    client.on("network", ({ worker, index, record }) => network.workerRequest(worker, index, record));
    client.on("csp-violation", ({ worker, index, violation }) => network.workerViolation(worker, index, violation));
    const readLog = () =>
      void client.networkLog().then(
        (log) => network.workerLog(log),
        () => undefined,
      );
    client.on("restarted", readLog);
    readLog();
  }

  async #open(file: PlatformFile, password: string | undefined): Promise<OpenedDocument> {
    // Opening anything leaves an unusable link's page behind.
    if (this.#state.linkProblem !== undefined) this.#set({ linkProblem: undefined });
    // The network panel counts document traffic from this moment.
    this.#network?.documentOpening(Date.now(), remoteUrlOf(file));
    this.#turn += 1;
    const turn = this.#turn;
    const latest = () => turn === this.#turn;
    // The open document's place is saved now: the same file opened again reads it back.
    this.#recording?.flush();
    const session = await this.#session;
    const started = performance.now();
    let opened: OpenedFile;
    let warnings: DocumentWarning[];
    try {
      // A large file's disk copy outlives the document only while the user lets recent files be kept.
      const keepCopy = readChoices().rememberLocal;
      opened = await session.client.open(
        await sourceOf(file),
        password === undefined ? { keepCopy } : { password, keepCopy },
      );
    } finally {
      warnings = this.#incoming.splice(0);
    }
    // A link that names a page or destination wins over where the reader stopped.
    const place = this.#place?.file === file ? this.#place.place : undefined;
    const resume = place === undefined && latest() ? await this.#kept(opened) : undefined;
    // A later open or a backend switch came first: its own open replaces this one in the worker,
    // so nothing here is shown, and closing it must not close the document the worker holds now.
    if (!latest()) return { pageCount: opened.pageCount };
    const shownFirst = this.#show(session, opened, resume);
    this.#file = file;
    this.#place = undefined;
    this.#set({
      title: opened.title,
      pages: opened.pages,
      outline: undefined,
      repairs: repairsFrom(warnings),
      timing: undefined,
      linkProblem: undefined,
      externalLink: undefined,
      fingerprint: opened.fingerprint,
      resumedAt: resume === undefined ? undefined : shownFirst,
      openedAt: Date.now(),
      opening: undefined,
      threads: NO_THREADS,
      attachments: NO_ATTACHMENTS,
      collection: undefined,
      attachmentLimit: undefined,
    });
    const firstPage = () => {
      const state = session.viewer.stats().pages[shownFirst];
      return state === "low" || state === "sharp" || state === "error";
    };
    // The view shows once the reader is open, so the page asked for is scrolled to after the first paint.
    void whenPainted(firstPage, () => !latest()).then((painted) => {
      if (!painted) return;
      if (place !== undefined) void this.#goTo(place);
      void this.#readOpening(session, latest, place === undefined && resume === undefined);
      const backend = `${opened.backend.name} ${opened.backend.version}`;
      this.#set({ timing: { backend, firstPageMs: Math.round(performance.now() - started) } });
    });
    return { pageCount: opened.pageCount, close: () => this.#close(session, opened, latest) };
  }

  /**
   * Shows `opened` in the view and the strip, at `resume` when its reader stopped somewhere, and
   * starts recording its position; returns the page shown at the top (0-based).
   */
  #show(session: Session, opened: OpenedFile, resume: KeptView | undefined): number {
    this.#stopRecording();
    session.viewer.open(opened);
    // In the task that opened it: the first frame paints the kept page, never page 1 first.
    if (resume !== undefined) session.viewer.restore(resume);
    session.strip.open(opened);
    this.#recording = recordPosition(session.viewer, (view) => this.#keep(opened, view));
    // Read from the layout: the view's state only follows at the next frame.
    return resume === undefined ? 0 : (session.viewer.viewPosition()?.point.page ?? 0);
  }

  /** Closes `opened`, when it is still the latest open: its position is saved a last time. */
  #close(session: Session, opened: OpenedFile, latest: () => boolean): void {
    if (!latest()) return;
    this.#stopRecording();
    this.#file = undefined;
    this.#network?.documentClosed();
    this.#set({
      title: undefined,
      pages: [],
      outline: undefined,
      repairs: [],
      timing: undefined,
      fingerprint: undefined,
      resumedAt: undefined,
      openedAt: undefined,
      opening: undefined,
      threads: NO_THREADS,
      attachments: NO_ATTACHMENTS,
      collection: undefined,
      attachmentLimit: undefined,
    });
    if (session.client.document?.id === opened.id) void session.client.close().catch(() => undefined);
  }

  /** The position kept for `opened`, while the reader keeps positions. */
  async #kept(opened: OpenedFile): Promise<KeptView | undefined> {
    if (!readChoices().rememberPositions || opened.fingerprint === undefined) return undefined;
    return keptPosition(this.#platform, opened.fingerprint);
  }

  /** Keeps `view` as where the reader stopped in `opened`, while the reader keeps positions. */
  #keep(opened: OpenedFile, view: KeptView): void {
    if (!readChoices().rememberPositions || opened.fingerprint === undefined) return;
    const entry = { view, pageCount: opened.pageCount, readAt: Date.now() };
    void this.#platform.positions.set(opened.fingerprint, entry).catch(reportError);
  }

  #stopRecording(): void {
    this.#recording?.stop();
    this.#recording = undefined;
  }

  #set(next: Partial<EngineState>): void {
    this.#state = { ...this.#state, ...next };
    for (const listener of this.#listeners) listener();
  }
}
