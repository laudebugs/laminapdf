// What Comment mode needs from the app that mounts it. The web app is the first host; the desktop
// gives the same parts over its own engine, save flow and platform. Each member is a seam where
// the apps differ, so nothing else in this package names an app.

import type { AttachmentFile, Op, PageBoxesRead, Violation } from "@laminapdf/sdk";
import type { Viewer, ViewerClient } from "@laminapdf/viewer";
import type { FileServices } from "./stamps-and-files.ts";

/** One page of the open document, as the engine lists it (its ID and size in points). */
export type CommentPage = Awaited<ReturnType<ViewerClient["open"]>>["pages"][number];

/** The open document and its worker, as Comment mode reads them. */
export interface CommentEngine {
  /** The open document's view and its worker client, once both are ready. */
  view(): Promise<{ readonly viewer: Viewer; readonly client: ViewerClient }>;
  /** The document's pages and the largest attachment the file takes (undefined until known). */
  getState(): { readonly pages: readonly CommentPage[]; readonly attachmentLimit: number | undefined };
  /** The signatures `ops` would break, so a mark on a signed file can ask first. */
  wouldViolate(ops: readonly Op[]): Promise<Violation[]>;
  /** Keeps `bytes` in the document's session and answers the ID an edit names them by. */
  addBlob(bytes: Uint8Array): Promise<string>;
  /** The boxes of page `index`, for placing a mark on the page as shown. */
  pageBoxes(index: number): Promise<PageBoxesRead>;
  /** The bytes of the attachment `id`, as attached, and its checksum's verdict. */
  attachmentBytes(id: string): Promise<AttachmentFile>;
}

/** The fonts Comment mode embeds in what it writes. */
export interface CommentFonts {
  /** A face with Arabic letters, for a text box whose text Lamina Sans can't draw. */
  arabic(): Promise<Uint8Array>;
  /** The fonts the comment summary is set in, in the order they are tried. */
  summary(): Promise<Uint8Array[]>;
}

/** What Comment mode reads from the app besides the engine. */
export interface CommentServices extends FileServices {
  readonly fonts: CommentFonts;
}

/** A signature a copy of the file leaves unsigned: its kind and, for a field, which one. */
export interface CopySignature {
  readonly kind: string;
  readonly field?: string;
}

/** Saving, as Comment mode asks for it: a copy of a certified file, and a rewrite at the next save. */
export interface CopyFlow {
  /** Asks that the next save rewrites the whole file. */
  rewriteNextSave(on: boolean): void;
  /** Writes a copy with `ops` made, signed as `signatures` say; true once the copy is written. */
  copyWith(ops: readonly Op[], signatures: readonly CopySignature[]): Promise<boolean>;
  /** The words of the button that writes a copy. */
  copyTitle(): string;
  /** Writes a copy of the file as it is; true once it is written. */
  copy(): Promise<boolean>;
}

/** A new tab waiting for the file the comment summary is making. */
export interface SummaryTab {
  /** Gives the file to the tab. */
  deliver(name: string, bytes: Uint8Array): void;
  /** Tells the tab there will be no file; it closes. */
  cancel(): void;
}

/** Opens the tab the summary arrives in, while the press that asked is still a gesture. */
export type OpenSummaryTab = () => { readonly offer: SummaryTab; readonly opened: boolean };
