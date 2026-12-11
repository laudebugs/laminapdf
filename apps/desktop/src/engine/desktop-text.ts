// A document's page text in the webview (D9c): the glyphs the engine read for the text layer and
// for find, kept for the pages read last, and the searchable text of the pages searched. The
// engine reads a page as the web reader's worker does (`page_text`); the search is the viewer's own
// (`@laminapdf/viewer/find`), so a match lands on the same words in both. The cache is dropped when
// an edit changes the document or its process restarts.

import type { FindOptions, FindPageResult, TextRunData } from "@laminapdf/viewer";
import { findPages, type PageGlyphs, type SearchText, searchTextBytes } from "@laminapdf/viewer/find";

/** `page_text`'s answer: the engine's JSON, with the numbers as plain arrays. */
export interface PageGlyphsJson {
  readonly runs: readonly TextRunData[];
  readonly quads: readonly number[];
  readonly glyphText: string;
  readonly glyphOffsets: readonly number[];
}

/** How many pages' glyphs stay: a screenful and its margin, as the web worker keeps. */
export const KEPT_PAGES = 24;

/** The bytes of searchable text kept, as the web worker's budget. */
const SEARCH_BYTES = 32 * 1024 * 1024;

/** The engine's JSON as the typed arrays the viewer's text and find read. */
export function glyphsOf(json: PageGlyphsJson): PageGlyphs {
  return {
    runs: json.runs,
    quads: Float32Array.from(json.quads),
    glyphText: json.glyphText,
    glyphOffsets: Uint32Array.from(json.glyphOffsets),
  };
}

/** The oldest entries of `map` go first once it holds more than `fits` says. */
function trim<V>(map: Map<number, V>, fits: () => boolean): void {
  for (const oldest of map.keys()) {
    if (fits()) return;
    map.delete(oldest);
  }
}

/** One open document's page text, read from the engine through `read`. */
export class DesktopText {
  readonly #read: (index: number) => Promise<PageGlyphsJson>;
  readonly #glyphs = new Map<number, PageGlyphs>();
  readonly #search = new Map<number, SearchText>();
  #searchBytes = 0;
  /**
   * The page a search read last without keeping it: a page with a match is read again for the
   * match's quads right after, and an IPC round trip is dear.
   */
  #lastSearched: { readonly index: number; readonly page: PageGlyphs } | undefined;
  /** Counts forgettings, so a read that began before one doesn't keep what it read. */
  #turn = 0;

  constructor(read: (index: number) => Promise<PageGlyphsJson>) {
    this.#read = read;
  }

  /**
   * Page `index`'s runs and glyphs, from the cache or read now. `keep: false` (find) reads a page
   * without caching it, so a search through every page never pushes out the pages in view.
   */
  async glyphs(index: number, signal: AbortSignal | undefined, keep = true): Promise<PageGlyphs> {
    const hit = this.#glyphs.get(index);
    if (hit !== undefined) {
      this.#glyphs.delete(index);
      this.#glyphs.set(index, hit);
      return hit;
    }
    if (this.#lastSearched?.index === index) return this.#lastSearched.page;
    signal?.throwIfAborted();
    const turn = this.#turn;
    const page = glyphsOf(await this.#read(index));
    signal?.throwIfAborted();
    if (turn !== this.#turn) return page;
    if (keep) {
      this.#glyphs.set(index, page);
      trim(this.#glyphs, () => this.#glyphs.size <= KEPT_PAGES);
    } else {
      this.#lastSearched = { index, page };
    }
    return page;
  }

  /** The matches of `query` on each of `pages`, in that order. */
  find(
    query: string,
    options: FindOptions,
    pages: readonly number[],
    signal: AbortSignal | undefined,
  ): Promise<FindPageResult[]> {
    const stop = signal ?? new AbortController().signal;
    // Text searched after a forgetting began from before it, so it isn't kept.
    const turn = this.#turn;
    return findPages(query, options, pages, stop, {
      glyphs: (index, s) => this.glyphs(index, s, false),
      cache: {
        get: (index) => this.#search.get(index),
        set: (index, text) => {
          if (turn !== this.#turn) return;
          const old = this.#search.get(index);
          if (old !== undefined) this.#searchBytes -= searchTextBytes(old);
          this.#search.delete(index);
          this.#search.set(index, text);
          this.#searchBytes += searchTextBytes(text);
          for (const oldest of this.#search.keys()) {
            if (this.#searchBytes <= SEARCH_BYTES) break;
            const kept = this.#search.get(oldest);
            this.#search.delete(oldest);
            if (kept !== undefined) this.#searchBytes -= searchTextBytes(kept);
          }
        },
      },
    });
  }

  /**
   * Forgets `pages`' text, which an edit changed, or every page's when `pages` is left out (pages
   * were added, removed or moved, or the process restarted).
   */
  forget(pages?: Iterable<number>): void {
    this.#turn += 1;
    if (pages === undefined) {
      this.#glyphs.clear();
      this.#lastSearched = undefined;
      this.#search.clear();
      this.#searchBytes = 0;
      return;
    }
    for (const index of pages) {
      this.#glyphs.delete(index);
      if (this.#lastSearched?.index === index) this.#lastSearched = undefined;
      const searched = this.#search.get(index);
      if (searched === undefined) continue;
      this.#searchBytes -= searchTextBytes(searched);
      this.#search.delete(index);
    }
  }
}
