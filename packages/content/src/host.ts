// What Edit mode needs from the app that mounts it. The web app is the first host; the desktop
// gives the same parts over its own engine and save flow. Each member is a seam where the apps
// differ, so nothing else in this package names an app.

import type {
  AddedObject,
  AnnotFont,
  ContentTextRun,
  DocumentMetadata,
  ObjectRef,
  Op,
  PageMarkInfo,
  PageObject,
  PathDetails,
  TextEditReport,
  TextRunRef,
  Violation,
} from "@laminapdf/sdk";
import type { ExternalStore } from "@laminapdf/ui";
import type { ClaimsView } from "@laminapdf/ui/editing";
import type { OpenedDocument, PageReadOptions, RenderedBitmap } from "@laminapdf/viewer";

/** One page of the open document, as the engine lists it (its ID, size and label). */
export type ContentPage = OpenedDocument["pages"][number];

/** The open document and its worker, as Edit mode reads them. */
export interface ContentEngine {
  /** The document's pages, and its file's name, which a page mark's [File name] stands for. */
  getState(): { readonly pages: readonly ContentPage[]; readonly fileName: string };
  /** Keeps `bytes` (a picture or a font) in the document's session and answers the ID an edit names them by. */
  addBlob(bytes: Uint8Array): Promise<string>;
  /** The objects Edit mode added to page `index`, as the edits so far leave them. */
  addedObjects(index: number, options?: ContentRead): Promise<AddedObject[]>;
  /** The objects page `index` draws, the file's own and those added. */
  contentObjects(index: number, options?: ContentRead): Promise<PageObject[]>;
  /** The points and paint of the path `object` on page `index`. */
  pathDetails(index: number, object: ObjectRef, options?: ContentRead): Promise<PathDetails>;
  /** The runs of text page `index` draws, for Edit text. */
  textRuns(index: number, options?: ContentRead): Promise<ContentTextRun[]>;
  /** What an edit of `run` to `text` would do, without doing it. A person waits on it, so it never waits for the page's tiles. */
  planEditText(index: number, run: TextRunRef, text: string, fonts?: readonly AnnotFont[]): Promise<TextEditReport>;
  /** The page marks (headers, footers, watermarks, Bates numbers) on each page, page by page. */
  pageMarks(): Promise<PageMarkInfo[][]>;
  /**
   * The file of the picture the page mark `id` shows on page `index`, when the file keeps it. Absent where the
   * engine can't read it, which leaves a picture mark to ask for its picture again after a reopen.
   */
  pageMarkPicture?(index: number, id: string): Promise<Uint8Array | undefined>;
  /** The signatures `ops` would break, so a page mark on a signed file can say so before it is added. */
  wouldViolate(ops: readonly Op[]): Promise<Violation[]>;
  /** The PDF/A and PDF/UA claims of the file's metadata: a PDF/UA file wants alternative text for a picture. */
  conformance(): Promise<Conformance>;
  /** Makes later edits in a copy of the document that can lay out text, for the text tool and text boxes. */
  editInTextCopy(): Promise<void>;
  /** Page `index` drawn at `scale` (1 = 72 dpi); the caller closes the bitmap. */
  thumbnail(index: number, scale: number, signal: AbortSignal): Promise<RenderedBitmap>;
}

/**
 * How Edit mode asks for a read of a page. A read waits for the page's tiles to draw, unless it is
 * `urgent`: a person waits on it, as on a press on a page not read yet.
 */
export type ContentRead = Pick<PageReadOptions, "urgent">;

/** A read a person waits on, as on a press on a page not read yet: it runs before the page's tiles. */
export const URGENT_READ: ContentRead = Object.freeze({ urgent: true });

/** The standards a file's metadata claims. */
export type Conformance = Pick<DocumentMetadata, "pdfa" | "pdfua">;

/** Saving, as Edit mode reads it: what the file claims, and where Fix it sends a person. */
export interface ContentFlow extends ExternalStore<{ readonly claims: ClaimsView }> {
  /** Calls `listener` when a person asks to fix what the edits broke; answers the unsubscribe. */
  onFix(listener: () => void): () => void;
}
