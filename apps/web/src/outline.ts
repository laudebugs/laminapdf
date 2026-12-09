// What the reader keeps of a page as the viewer opened it: its size, label and turn. The outline's
// own model, its places and its jumps live in `@laminapdf/ui`, which the desktop shares.

import type { OpenedDocument } from "@laminapdf/viewer";

/** A page's facts (size and label), as the viewer opened them. */
export type PageInfo = OpenedDocument["pages"][number];

/** Whether `a` and `b` say the same of a page. */
function samePage(a: PageInfo, b: PageInfo): boolean {
  return (
    a.id === b.id && a.width === b.width && a.height === b.height && a.rotation === b.rotation && a.label === b.label
  );
}

/**
 * `pages` with the pages an edit touched (`touched`, each at its `index`) put in. The same list
 * when the edit left every page as it was (most edits change what a page draws, not its size), so
 * whoever reads the list draws again only when a page changed.
 */
export function withTouchedPages(pages: readonly PageInfo[], touched: readonly PageInfo[]): readonly PageInfo[] {
  const changed = touched.filter((page) => {
    const before = pages[page.index];
    return before !== undefined && !samePage(before, page);
  });
  if (changed.length === 0) return pages;
  const next = [...pages];
  for (const page of changed) next[page.index] = page;
  return next;
}
