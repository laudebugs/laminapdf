// Opening documents in the desktop reader: the open dialog runs in the main process, which keeps
// the path and answers with the document's id, name and pages (`open_dialog`); so do the OS's
// requests (the command line, a second launch, Finder, a drop), which arrive as events. The reader's
// controller gets a PlatformFile standing for that document, and its opener (below) shows it, or
// unlocks it first with the password the user typed (`unlock_document`). The password goes to
// the main process once and isn't kept here.

import { message, type Opener, type PlatformFile } from "@laminapdf/ui";
import type { HistorySnapshot, ThumbnailStrip, Viewer, ViewPosition } from "@laminapdf/viewer";
import {
  type DesktopDocument,
  type DesktopEngineClient,
  DesktopEngineError,
  type DesktopShell,
  engineError,
} from "./desktop-engine-client.ts";

/** The documents the main process opened, by the PlatformFile that stands for each in the reader. */
const documents = new WeakMap<PlatformFile, DesktopDocument>();

/** Why the main process couldn't open the file a PlatformFile stands for. */
const failures = new WeakMap<PlatformFile, DesktopEngineError>();

/** The last session's tabs not opened yet, by the PlatformFile that stands for each: its token. */
const restored = new WeakMap<PlatformFile, string>();

/** The PlatformFile that stands for `opened`: its name and size; its bytes stay in the main process. */
export function desktopFile(opened: DesktopDocument): PlatformFile {
  const file: PlatformFile = {
    // The document's name now: Save as gives it a new file, and `rebind` its new name.
    get name() {
      return documents.get(file)?.name ?? opened.name;
    },
    size: opened.size,
    writable: false,
    read: () => Promise.reject(new DesktopEngineError("unsupported", "the document process reads the file")),
  };
  documents.set(file, opened);
  return file;
}

/**
 * The PlatformFile for a tab of the last session that hasn't opened yet: its name, and the token
 * the main process opens it by (`session_open`) when it first shows. Its path stays there.
 */
export function restoredFile(token: string, name: string): PlatformFile {
  const file: PlatformFile = {
    name,
    size: 0,
    writable: false,
    read: () => Promise.reject(new DesktopEngineError("unsupported", "the document process reads the file")),
  };
  restored.set(file, token);
  return file;
}

/** The token of the last session's tab `file` stands for, while it hasn't opened. */
export function restoredToken(file: PlatformFile): string | undefined {
  return restored.get(file);
}

/** The document `file` stands for, when the main process opened it. */
export function documentOf(file: PlatformFile): DesktopDocument | undefined {
  return documents.get(file);
}

/** Makes `file` stand for `opened` from now on: its file changed on disk and reopened, or was located again. */
export function rebind(file: PlatformFile, opened: DesktopDocument): void {
  documents.set(file, opened);
  restored.delete(file);
}

/**
 * Lets the user pick a PDF in the main process's dialog; empty when they cancel. A file the main
 * process couldn't open (unreadable, not a PDF) still comes back, standing for its failure, so
 * the reader's opener shows it on its failure page rather than losing it.
 */
export async function pickDocument(shell: DesktopShell): Promise<PlatformFile[]> {
  try {
    const opened = await shell.invoke<DesktopDocument | null>("open_dialog");
    return opened === null ? [] : [desktopFile(opened)];
  } catch (error) {
    const failure = engineError(error);
    // The file is open already: the main process showed its tab, so nothing opens here.
    if (failure.code === "already-open") return [];
    return [failedFile("", failure)];
  }
}

/** A PlatformFile that stands for `failure`, so the reader's opener shows it on its failure page. */
export function failedFile(name: string, failure: DesktopEngineError): PlatformFile {
  const file: PlatformFile = { name, size: 0, writable: false, read: () => Promise.reject(failure) };
  failures.set(file, failure);
  return file;
}

/** The main process's open events, sent to this window only; the same names as src-tauri/src/open.rs's. */
export const OPEN_EVENT = "open://document";
export const DRAG_ENTER_EVENT = "open://drag-enter";
export const DRAG_LEAVE_EVENT = "open://drag-leave";
export const REFUSED_EVENT = "open://refused";
/** Several files came in one request: what to do with them is asked (src/several.tsx). */
export const SEVERAL_EVENT = "open://several";

/** What `SEVERAL_EVENT` carries: the request, and the files' names. */
export interface SeveralAsked {
  readonly request: number;
  readonly names: readonly string[];
}

/** What `OPEN_EVENT` carries: the document, or the file's name and why it didn't open. */
type OsOpened =
  | { readonly name: string; readonly document: DesktopDocument }
  | { readonly name: string; readonly error: { readonly kind: string; readonly message: string } };

/** What a drag over the window holds: how many files are PDFs, how many are pictures, and how many are neither. */
export interface Dragging {
  readonly pdfs: number;
  readonly pictures: number;
  readonly others: number;
}

/** The toast naming dropped or pasted files that don't open in the window. */
export function refusedMessage(names: readonly string[]): string {
  return `${message("reader.open.droppingNone")}: ${names.join(", ")}`;
}

/** What the window does with the OS's open requests. */
export interface OsOpenHandlers {
  /** Shows `file` in place of what the window shows; resolves once it has opened or failed. */
  open(file: PlatformFile): Promise<void>;
  /** The file `name` couldn't be read: missing, moved or not allowed. */
  unreadable(name: string): void;
  /** Files are dragged over the window, or no longer (`undefined`). */
  dragging(drag: Dragging | undefined): void;
  /** Dropped files that aren't PDFs, by name; none of them opens. */
  refused(names: readonly string[]): void;
  /** One request named several files, which the main process holds until it is answered. */
  several(asked: SeveralAsked): void;
}

/**
 * Opens what the OS asks this window to open: files named on the command line, a second launch's,
 * Finder's and the Dock's, and dropped ones. The main process opens each and sends its id; the
 * path stays there. The listeners come first, then `take_pending_opens` hands over the requests
 * that came before the window was ready. Requests open one at a time, in order, so a quick
 * second one can't close the first while it is still opening. Returns the unsubscribe.
 */
export async function listenForOsOpens(shell: DesktopShell, handlers: OsOpenHandlers): Promise<() => void> {
  let turn = Promise.resolve();
  const show = (opened: OsOpened) => {
    if ("error" in opened && opened.error.kind === "io") return handlers.unreadable(opened.name);
    const file = "error" in opened ? failedFile(opened.name, engineError(opened.error)) : desktopFile(opened.document);
    turn = turn.then(() => handlers.open(file)).catch((error: unknown) => console.warn("opening failed", error));
  };
  const off = await Promise.all([
    shell.listen<OsOpened>(OPEN_EVENT, show),
    shell.listen<Dragging>(DRAG_ENTER_EVENT, (drag) => handlers.dragging(drag)),
    shell.listen<null>(DRAG_LEAVE_EVENT, () => handlers.dragging(undefined)),
    shell.listen<readonly string[]>(REFUSED_EVENT, (names) => handlers.refused(names)),
    shell.listen<SeveralAsked>(SEVERAL_EVENT, (asked) => handlers.several(asked)),
  ]);
  const unsubscribe = () => {
    for (const stop of off) stop();
  };
  try {
    await shell.invoke("take_pending_opens");
  } catch (error) {
    unsubscribe();
    throw error;
  }
  return unsubscribe;
}

/**
 * `opened`, unlocked with `password` first when it needs one; `file` then stands for the unlocked
 * document. Without a password it fails with `password-required`.
 */
async function unlocked(
  shell: DesktopShell,
  file: PlatformFile,
  opened: DesktopDocument,
  password: string | undefined,
): Promise<DesktopDocument> {
  if (!opened.needsPassword) return opened;
  if (password === undefined) throw new DesktopEngineError("password-required", "this document needs its password");
  let document: DesktopDocument;
  try {
    document = await shell.invoke<DesktopDocument>("unlock_document", { doc: opened.doc, password });
  } catch (error) {
    throw engineError(error);
  }
  documents.set(file, document);
  return document;
}

/** What a tab remembers of its view and back/forward history while another tab shows. */
export interface TabPlace {
  readonly view?: ViewPosition;
  readonly history?: HistorySnapshot;
}

/** What the opener tells the window's tabs (`tabs/window-tabs.ts`). */
export interface OpenerTabs {
  /** `file` is about to show: its tab becomes the shown one. Returns the view and history to put back. */
  showing(file: PlatformFile): TabPlace | undefined;
  /**
   * Whether the reader still waits for `file`. An open it gave up on while the engine worked (a
   * cancel, another open) shows nothing, and its document closes unless a tab holds it.
   */
  stillWanted(file: PlatformFile): boolean;
  /** The reader lets go of the shown document (before it shows another): its tab keeps the view. */
  setAside(): void;
  /** The last session's tab `file` stands for found its file gone: the tab is marked missing. */
  missingFile(file: PlatformFile): void;
}

/**
 * Opens the last session's tab `file` stands for, the first time it shows; `undefined` for any
 * other file. Its tab shows before the file opens, so a file that is gone fails on its own tab,
 * which offers Locate….
 */
async function openRestored(
  shell: DesktopShell,
  file: PlatformFile,
  tabs: OpenerTabs | undefined,
): Promise<DesktopDocument | undefined> {
  const token = restored.get(file);
  if (token === undefined) return undefined;
  tabs?.showing(file);
  let opened: DesktopDocument;
  try {
    opened = await shell.invoke<DesktopDocument>("session_open", { token });
  } catch (error) {
    const failed = engineError(error);
    if (failed.code === "io") tabs?.missingFile(file);
    throw failed;
  }
  rebind(file, opened);
  return opened;
}

/**
 * Shows the page the document asks to open at (its initial view's open action), when the reader
 * is still at the top of the first page: a view kept from an earlier showing, or one the reader
 * has since moved, wins. The web's reader does the same.
 */
export async function applyInitialView(
  client: Pick<DesktopEngineClient, "initialView" | "current">,
  viewer: Pick<Viewer, "getState" | "goToDestination">,
): Promise<void> {
  const shown = client.current?.doc;
  const opening = await client.initialView().catch(() => undefined);
  // The person may have switched documents while the file answered: its view isn't this one's.
  if (opening?.open.kind !== "page" || client.current?.doc !== shown) return;
  const state = viewer.getState();
  if (state.currentPage === 0 && state.scrollTop === 0) viewer.goToDestination(opening.open.target);
}

/**
 * The reader's opener: shows the document `file` stands for in `viewer`, unlocking it first with
 * `password`. A locked document without one fails with `password-required` and a refused one with
 * `wrong-password`, which the reader's controller turns into its password prompt. With `tabs`, the
 * shown document becomes a tab, comes back at the view it had, and is set aside rather than
 * closed when another one shows: it closes with its tab.
 */
export function desktopOpener(
  shell: DesktopShell,
  client: DesktopEngineClient,
  viewer: Viewer,
  tabs?: OpenerTabs,
  strip?: ThumbnailStrip,
): Opener {
  return async (file, password) => {
    const failed = failures.get(file);
    if (failed !== undefined) throw failed;
    const known = documentOf(file) ?? (await openRestored(shell, file, tabs));
    if (known === undefined) {
      // A pasted file: the webview has its bytes but no path, and only the main process opens files.
      throw new DesktopEngineError("not-yet-supported", "open documents with the Open button or by dropping them");
    }
    const opened = await unlocked(shell, file, known, password);
    if (tabs !== undefined && !tabs.stillWanted(file)) return { pageCount: opened.pageCount };
    const saved = tabs?.showing(file);
    const shown = client.show(opened);
    viewer.open(shown);
    strip?.open(shown);
    if (saved?.view !== undefined) viewer.restore(saved.view, { recordHistory: false });
    if (saved?.history !== undefined) viewer.history.restore(saved.history);
    // A file opened for the first time shows where it asks to; one shown again keeps its view.
    if (saved?.view === undefined) void applyInitialView(client, viewer);
    return {
      pageCount: opened.pageCount,
      close: () => {
        if (tabs !== undefined) {
          tabs.setAside();
          client.forget();
          return;
        }
        void client.close().catch((error: unknown) => console.warn("closing the document failed", error));
      },
    };
  };
}
