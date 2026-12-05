// The web's side of the Attachments tab (O14), loaded with later.ts once a document is open (#380):
// the panel is `@laminapdf/ui`'s, shared with the desktop; this file gives it what the web does with
// bytes. A file saves out as a download (or a save dialog where the browser has one), and in Organise
// Add file… and a drop read the files themselves and attach them, one step of the edit session each.

import { pickedFile } from "@laminapdf/comment/picked-file";
import type { Op } from "@laminapdf/sdk";
import { formatBytes, message, type Platform, type ToastQueue } from "@laminapdf/ui";
import {
  type AttachmentData,
  type AttachmentsEngine,
  type AttachmentsTabProps,
  attachmentName,
  fileTooLarge,
  mimeOf,
  pdfDateOf,
  AttachmentsTab as SharedAttachmentsTab,
} from "@laminapdf/ui/dialogs";
import { laterMessage } from "@laminapdf/ui/editing";
import { type ReactNode, useMemo } from "react";
import type { Engine } from "./session.ts";

/** Props of `AttachmentsTab`. */
export interface WebAttachmentsTabProps extends Omit<AttachmentsTabProps, "engine" | "io"> {
  readonly engine: Engine;
  readonly platform: Platform;
}

/** `bytes` as a Blob of their own, to save out exactly as attached. */
function blobOf(bytes: Uint8Array, mime: string | undefined): Blob {
  return new Blob([new Uint8Array(bytes)], mime === undefined ? {} : { type: mime });
}

/** Saves attachment `file`'s bytes out, exactly as attached: a save dialog where there is one, else a download. */
async function saveOut(engine: Engine, platform: Platform, toasts: ToastQueue, file: AttachmentData): Promise<void> {
  const read = await engine.attachmentBytes(file.id);
  const saveExport = platform.saveExport;
  if (saveExport === undefined) return;
  const result = await saveExport.call(platform, blobOf(read.bytes, file.mime), attachmentName(file));
  if (result.saved) toasts.add({ message: message("download.done", { name: result.name }) });
}

/**
 * Attaches `files`, one step of the edit session each, named by the file: associated with the
 * document, with the file's own date and type, which PDF/A-3 asks of every attached file.
 */
async function attach(engine: Engine, toasts: ToastQueue, files: readonly File[]): Promise<void> {
  const limit = engine.getState().attachmentLimit;
  for (const file of files) {
    // A file the document could never read back out isn't attached (O14's memory limit).
    if (fileTooLarge(file, limit)) {
      toasts.add({
        message: laterMessage("attachments.tooLarge.attach", { name: file.name, limit: formatBytes(limit ?? 0) }),
      });
      continue;
    }
    const blob = await engine.addBlob(new Uint8Array(await file.arrayBuffer()));
    const op = {
      op: "attachFile",
      args: {
        name: file.name,
        file: blob,
        mime: mimeOf(file.name, file.type),
        modified: pdfDateOf(new Date(file.lastModified)),
        attachTo: "document",
        relationship: "unspecified",
      },
    } satisfies Op;
    await engine.applyEdits([op], laterMessage("attachments.label.attach", { name: file.name }));
  }
}

/** The files the picker gives, read whole: an attached file goes into the document. */
async function pick(platform: Platform): Promise<File[]> {
  const picked = await platform.openFiles({ multiple: true, accept: "any" });
  return Promise.all(picked.map(pickedFile));
}

/** The files the open document carries, and what can be done with them. */
export function AttachmentsTab(props: WebAttachmentsTabProps): ReactNode {
  const { engine, platform, toasts, ...rest } = props;
  const host = useMemo<AttachmentsEngine>(
    () => ({
      subscribe: (listener) => engine.subscribe(listener),
      getState: () => engine.getState(),
      // The tab builds its ops as plain objects: this package doesn't know the SDK's `Op`.
      applyEdits: (ops, label) => engine.applyEdits(ops as Op[], label),
      checksumOf: async (id) => (await engine.attachmentBytes(id)).checksum,
      undo: () => void engine.getState().viewer?.edits.undo(),
    }),
    [engine],
  );
  const io = useMemo(
    () => ({
      save: (file: AttachmentData) => saveOut(engine, platform, toasts, file),
      add: async () => attach(engine, toasts, await pick(platform)),
      drop: (dropped: readonly File[]) => attach(engine, toasts, dropped),
    }),
    [engine, platform, toasts],
  );
  return <SharedAttachmentsTab {...rest} engine={host} io={io} toasts={toasts} />;
}
