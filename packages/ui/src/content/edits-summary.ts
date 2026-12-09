// What Edit's row says has changed so far: "No edits yet", "2 edits on page 9", "5 edits, the last
// on page 9", or "All edits undone" while every step is undone but can be redone. Pure, so it is
// tested in Node.

import { type EditSlice, sessionStarted, stepToUndo } from "../edit/edit-controls.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";

/** The edits summary: its words, and whether the history holds steps for Review edits to show. */
export interface EditsSummary {
  readonly text: string;
  readonly reviewable: boolean;
}

/** The last page a step touched, if it touched any. */
function lastPage(pages: readonly number[]): number | undefined {
  return pages[pages.length - 1];
}

/** The words: how many edits are done (the steps the depth limit dropped count too) and where the last one was. */
function summaryText(slice: EditSlice): string {
  const { steps, position, dropped } = slice.history;
  if (position === 0 && steps.length > 0) return laterMessage("content.edits.undone");
  const count = position + dropped;
  if (count === 0) return laterMessage("content.edits.none");
  const page = lastPage(stepToUndo(slice)?.pages ?? []);
  if (page === undefined) return laterCountMessage(count, { one: "content.edits.one", many: "content.edits.many" });
  // "On page 9" only when every edit is known to be there: the dropped steps' pages are gone.
  const pagesKnown = dropped === 0;
  const allOnPage = pagesKnown && steps.slice(0, position).every((s) => s.pages.length === 1 && s.pages[0] === page);
  // One edit on one page is always all on it, so "one" needs no "the last on" form.
  const many = allOnPage ? "content.edits.page.many" : "content.edits.last.many";
  return laterCountMessage(count, { one: "content.edits.page.one", many }, { page: page + 1 });
}

/** The edits summary for `slice`. */
export function editsSummary(slice: EditSlice): EditsSummary {
  return { text: summaryText(slice), reviewable: sessionStarted(slice) };
}
