// Find over a page source that is not the document Web Worker: the search that call makes, with
// the pages' glyphs and the cache of searchable text handed in. The worker (`worker/find.ts`) and
// an app whose document model runs outside it, such as the desktop app, search the same way, so a
// match is the same quads on the same words in both. A search reads a page's glyphs again only
// where it has a match.

import type { FindPageResult } from "../protocol.js";
import type { FindOptions } from "./fold.js";
import { matchRanges, type PageGlyphs, quadsOfMatches, type SearchText, searchText, snippetOf } from "./page.js";

export type { PageGlyphs, SearchText } from "./page.js";

/** Where a search reads from: a page's glyphs, and the cache of the text it searched. */
export interface PageSource {
  /** Page `index`'s runs and glyphs. `signal` stops a read that is pending. */
  glyphs(index: number, signal: AbortSignal): Promise<PageGlyphs>;
  /** The searchable text of the pages kept, by page index. */
  readonly cache: SearchCache;
}

/** The searchable text a search keeps for the pages it read, so a longer query doesn't read them again. */
export interface SearchCache {
  /** Page `index`'s searchable text, or `undefined` when it isn't kept. */
  get(index: number): SearchText | undefined;
  /** Keeps `text` for page `index`, letting the oldest go when the cache is over its budget. */
  set(index: number, text: SearchText): void;
}

/** The bytes a page's searchable text weighs in a cache. */
export function searchTextBytes(text: SearchText): number {
  return text.text.length * 2 + text.lo.byteLength + text.hi.byteLength + text.runOf.byteLength;
}

/** Page `index`'s searchable text, from the cache or read now. */
async function searchable(source: PageSource, index: number, signal: AbortSignal): Promise<SearchText> {
  const hit = source.cache.get(index);
  if (hit !== undefined) return hit;
  const search = searchText(await source.glyphs(index, signal));
  source.cache.set(index, search);
  return search;
}

/**
 * The matches of `query` on each of `pages`, in that order, as quads in page space with a snippet
 * each. A page with no text at all says so (`noText`).
 */
export async function findPages(
  query: string,
  options: FindOptions,
  pages: readonly number[],
  signal: AbortSignal,
  source: PageSource,
): Promise<FindPageResult[]> {
  const out: FindPageResult[] = [];
  for (const page of pages) {
    signal.throwIfAborted();
    const search = await searchable(source, page, signal);
    const empty = search.text.trim() === "";
    // Most pages have no match: the glyphs are read again only for a page that has one.
    const { folded, ranges } = matchRanges(search, query, options);
    const quads = ranges.length === 0 ? [] : quadsOfMatches(await source.glyphs(page, signal), search, folded, ranges);
    out.push({
      page,
      matches: quads.map((q) => [...q]),
      snippets: ranges.map((r) => snippetOf(search, folded, r)),
      ...(empty ? { noText: true } : {}),
    });
  }
  return out;
}
