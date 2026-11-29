// The desktop's navigation and attachment panels: the shown document's attached files and
// initial view over the engine, with the panels `@laminapdf/ui` builds for both readers. Attached
// files go in and out through the main process (`attachments.rs`): Add file… hands the engine each
// picked file's bytes and the op that attaches it names them by the ID the engine answers, and Save…
// writes the file where the person chooses; the bytes and the paths never reach the webview. The
// tab's list is read again after every edit, undo or redo, as the web's is.

import { type CommandContext, formatBytes, type ToastQueue } from "@laminapdf/ui";
import {
  type AttachmentData,
  type AttachmentsEngine,
  type AttachmentsIo,
  type AttachmentsTabState,
  attachmentName,
  type ChecksumState,
  InitialViewEditing,
  type InitialViewEngine,
  mimeOf,
  pdfDateOf,
  showInitialView,
} from "@laminapdf/ui/dialogs";
import { laterMessage } from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import type { ReactNode } from "react";
import type { DesktopEngineClient } from "./engine/desktop-engine-client.ts";

/** One op of an edit, as the viewer's edit session takes it. */
type Edit = Parameters<Viewer["edits"]["apply"]>[0][number];

/** What the panels read of the shown document. */
interface NavigationState extends AttachmentsTabState {
  readonly pages: readonly { readonly id: string; readonly label?: string }[];
}

/** No files: the Attachments tab stays away in Read. */
const NO_FILES: readonly AttachmentData[] = [];

/**
 * The shown document as the Attachments tab and the Initial view dialog read and edit it. One per
 * shown document: the window makes a new one when another document shows, so a read that comes back
 * late for the document before it is dropped.
 */
export class DesktopNavigation implements AttachmentsEngine, InitialViewEngine {
  readonly #client: DesktopEngineClient;
  readonly #viewer: Viewer;
  readonly #listeners = new Set<() => void>();
  readonly #stop: () => void;
  readonly #onReadFailed: () => void;
  #state: NavigationState;
  #live = true;
  /** The reads asked so far, and the latest of them whose answer was used: an answer older than that is stale. */
  #reads = 0;
  #applied = 0;

  /**
   * @param onReadFailed - Says the files couldn't be read; the list then stays as it was.
   */
  constructor(client: DesktopEngineClient, viewer: Viewer, onReadFailed: () => void = () => undefined) {
    this.#client = client;
    this.#viewer = viewer;
    this.#onReadFailed = onReadFailed;
    this.#state = {
      attachments: NO_FILES,
      attachmentLimit: undefined,
      collection: undefined,
      pages: this.#pages(),
      viewer,
    };
    // An edit, undo or redo may have attached, changed or deleted a file, and moved pages.
    this.#stop = client.on("edit", () => {
      this.#set({ pages: this.#pages() });
      void this.#read();
    });
    void this.#read();
  }

  /** Stops following the document: the window shows another. */
  dispose(): void {
    this.#live = false;
    this.#stop();
  }

  getState(): NavigationState {
    return this.#state;
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => void this.#listeners.delete(listener);
  }

  applyEdits(ops: object[], label: string): Promise<void> {
    // The panels build their ops as plain objects: this app doesn't know the SDK's `Op`.
    return this.#viewer.edits.apply(ops as Edit[], label).then(() => undefined);
  }

  async checksumOf(id: string): Promise<ChecksumState> {
    return this.#client.attachmentChecksum(id);
  }

  undo(): void {
    void this.#viewer.edits.undo();
  }

  initialView(): ReturnType<DesktopEngineClient["initialView"]> {
    return this.#client.initialView();
  }

  /** The files and the limit, read as the edits leave them. */
  async #read(): Promise<void> {
    const read = ++this.#reads;
    let failed = false;
    const orNothing = <T,>(answer: Promise<T>): Promise<T | undefined> =>
      answer.catch(() => {
        failed = true;
        return undefined;
      });
    const [attachments, attachmentLimit] = await Promise.all([
      orNothing(this.#client.attachments()),
      orNothing(this.#client.attachmentLimit()),
    ]);
    if (!this.#live) return;
    if (failed) this.#onReadFailed();
    // A newer read's answer was used already: this one is out of date. (An older answer that comes
    // after a newer read failed is the last good one, and is used.)
    if (read < this.#applied) return;
    if (!failed) this.#applied = read;
    this.#set({
      ...(attachments === undefined ? {} : { attachments }),
      ...(attachmentLimit === undefined ? {} : { attachmentLimit }),
    });
  }

  /** The pages as the edits leave them: an ID to name each by, and the label it shows. */
  #pages(): NavigationState["pages"] {
    return (this.#client.document?.pages ?? []).map((page) => ({
      id: page.id,
      ...(page.label === undefined ? {} : { label: page.label }),
    }));
  }

  #set(patch: Partial<NavigationState>): void {
    this.#state = { ...this.#state, ...patch };
    for (const listener of [...this.#listeners]) listener();
  }
}

/** What the Attachments tab does with the files, on the desktop: the main process holds the bytes. */
export function desktopAttachmentsIo(
  client: DesktopEngineClient,
  navigation: DesktopNavigation,
  toasts: ToastQueue,
): AttachmentsIo {
  return {
    saveLabel: laterMessage("attachments.saveToDisk"),
    save: async (file: AttachmentData) => {
      const saved = await client.saveAttachment(file.id, attachmentName(file));
      if (saved !== undefined) toasts.add({ message: laterMessage("attachments.saved", { name: saved }) });
    },
    add: async () => {
      for (const picked of await client.pickAttachments()) {
        // A file the document could never read back out isn't attached (O14's memory limit).
        if (picked.blob === undefined) {
          toasts.add({
            message: laterMessage("attachments.tooLarge.attach", {
              name: picked.name,
              limit: formatBytes(picked.limit),
            }),
          });
          continue;
        }
        const op = {
          op: "attachFile",
          args: {
            name: picked.name,
            file: picked.blob,
            mime: mimeOf(picked.name, ""),
            ...(picked.modifiedMs === undefined ? {} : { modified: pdfDateOf(new Date(picked.modifiedMs)) }),
            attachTo: "document",
            relationship: "unspecified",
          },
        } satisfies Edit;
        // The engine keeps the bytes of a file whose attach is then refused (a signed file's
        // constraint, say) until the document closes: an undo and redo reuse the ID, so none is dropped.
        await navigation.applyEdits([op], laterMessage("attachments.label.attach", { name: picked.name }));
      }
    },
  };
}

/** The commands' handlers, as the window's context holds them. */
type CommandActions = NonNullable<CommandContext["actions"]>;

/** What the window gets from `useInitialView`. */
export interface InitialViewPart {
  /** File ▸ Initial view… opens the dialog. */
  readonly actions: CommandActions;
  /** The dialog, while a document shows. */
  readonly dialog: ReactNode;
}

const OPEN_INITIAL_VIEW: CommandActions = { "organise.initial-view": () => showInitialView(true) };

/** Initial view… (O13) over the shown document: its handler and its dialog. */
export function useInitialView(navigation: DesktopNavigation | undefined, viewer: Viewer | undefined): InitialViewPart {
  return {
    actions: OPEN_INITIAL_VIEW,
    dialog:
      navigation === undefined || viewer === undefined ? null : (
        <InitialViewEditing engine={navigation} viewer={viewer} />
      ),
  };
}
