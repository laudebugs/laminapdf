// Find in the document Web Worker: a call searches a few pages and returns each page's matches as
// quads in page space. The viewer's find controller asks for the next pages only once a call
// returns, at `background` priority, so renders run between calls and a new query simply stops
// asking. Each page's searchable text stays in a cache of its own (32 MB at most), so typing a
// longer query searches pages already read without reading their text again; a page's glyphs are
// read again only where it has matches.

import type { FindOptions } from "../find/fold.js";
import type { SearchText } from "../find/page.js";
import { findPages, searchTextBytes } from "../find/search.js";
import type { FindPageResult } from "../protocol.js";
import { RecentPages } from "./recent-pages.js";
import { pageGlyphs } from "./text.js";

/** The cache's budget, in bytes of UTF-16 text and glyph maps. */
const SEARCH_CACHE_BYTES = 32 * 1024 * 1024;

const cache = new RecentPages<SearchText>(SEARCH_CACHE_BYTES, searchTextBytes);

/** A search's pages: their glyphs read without keeping them, and the cache of searchable text. */
const source = { glyphs: (index: number, signal: AbortSignal) => pageGlyphs(index, signal, false), cache };

/** The matches of `query` on each of `pages`, in that order. */
export function find(
  query: string,
  options: FindOptions,
  pages: readonly number[],
  signal: AbortSignal,
): Promise<FindPageResult[]> {
  return findPages(query, options, pages, signal, source);
}

/** Forgets `pages`' searchable text (an edit changed them), or every page's (the document closed). */
export function forgetSearch(pages?: Iterable<number>): void {
  cache.forget(pages);
}
