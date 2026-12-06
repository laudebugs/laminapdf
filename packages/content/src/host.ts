// What Edit mode needs from the app that mounts it. The web app is the first host; the desktop
// gives the same parts over its own engine and save flow. Each member is a seam where the apps
// differ, so nothing else in this package names an app.

import type {
  AddedObject,
  AnnotFont,
  ContentTextRun,
  ObjectRef,
  PageMarkInfo,
  PageObject,
  PathDetails,
  TextEditReport,
  TextRunRef,
} from "@laminapdf/sdk";
import type { ExternalStore } from "@laminapdf/ui";
import type { ClaimsView } from "@laminapdf/ui/editing";
import type { OpenedDocument, RenderedBitmap, Viewer, ViewerClient } from "@laminapdf/viewer";

/** One page of the open document, as the engine lists it (its ID, size and label). */
export type ContentPage = OpenedDocument["pages"][number];

/** The open document and its worker, as Edit mode reads them. */
export interface ContentEngine {
  /** The open document's view and its worker client, once both are ready. */
  view(): Promise<{ readonly viewer: Viewer; readonly client: ViewerClient }>;
  /** The document's pages and its metadata title. */
  getState(): { readonly pages: readonly ContentPage[]; readonly title: string | undefined };
  /** Keeps `bytes` (a picture or a font) in the document's session and answers the ID an edit names them by. */
  addBlob(bytes: Uint8Array): Promise<string>;
  /** The objects Edit mode added to page `index`, as the edits so far leave them. */
  addedObjects(index: number): Promise<AddedObject[]>;
  /** The objects page `index` draws, the file's own and those added. */
  contentObjects(index: number): Promise<PageObject[]>;
  /** The points and paint of the path `object` on page `index`. */
  pathDetails(index: number, object: ObjectRef): Promise<PathDetails>;
  /** The runs of text page `index` draws, for Edit text. */
  textRuns(index: number): Promise<ContentTextRun[]>;
  /** What an edit of `run` to `text` would do, without doing it. */
  planEditText(index: number, run: TextRunRef, text: string, fonts?: readonly AnnotFont[]): Promise<TextEditReport>;
  /** The page marks (headers, footers, watermarks, Bates numbers) on each page, page by page. */
  pageMarks(): Promise<PageMarkInfo[][]>;
  /** Page `index` drawn at `scale` (1 = 72 dpi); the caller closes the bitmap. */
  thumbnail(index: number, scale: number, signal: AbortSignal): Promise<RenderedBitmap>;
}

/** Saving, as Edit mode reads it: what the file claims, and where Fix it sends a person. */
export interface ContentFlow extends ExternalStore<{ readonly claims: ClaimsView }> {
  /** Calls `listener` when a person asks to fix what the edits broke; answers the unsubscribe. */
  onFix(listener: () => void): () => void;
}
