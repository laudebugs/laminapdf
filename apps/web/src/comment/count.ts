// How many comments a page holds, for Comment mode's toolbar count: its records, less those of
// comments that don't show on screen.

import type { PageAnnotation } from "@laminapdf/sdk";
import type { ViewerClient } from "@laminapdf/viewer";
import { hiddenAnnotations, threadViews } from "./threads.ts";

/** The subtypes the count leaves out: pop-ups go with their note; links, widgets and redaction marks aren't comments. */
const NOT_COMMENTS = new Set(["Popup", "Link", "Widget", "Redact"]);

/**
 * How many comments a page's records hold: pop-ups, links, widgets and redaction marks aren't
 * comments, nor are the review states and replies of a mark, which Redact mode's Review tab lists.
 * Those in `hidden`, the annotations of comments that don't show on screen, are left out too.
 */
export function commentCount(records: readonly PageAnnotation[], hidden: ReadonlySet<string> = new Set()): number {
  const marks = new Set(records.filter((a) => a.subtype === "Redact").map((a) => a.id));
  return records.filter(
    (a) => !NOT_COMMENTS.has(a.subtype) && !hidden.has(a.id) && (a.inReplyTo === undefined || !marks.has(a.inReplyTo)),
  ).length;
}

/**
 * How many comments on screen page `page` holds, read through `client`. Only a comment's thread says
 * whether it is hidden, so a page with comments reads its threads too. A reply to a comment on
 * another page, which ISO 32000-2 (Table 172) forbids and the library still threads, needs every
 * page's. When the threads don't read, the page's records are all counted.
 */
export async function pageCommentCount(
  client: Pick<ViewerClient, "pageAnnotations" | "commentThreads">,
  page: number,
  signal: AbortSignal,
): Promise<number> {
  const records = await client.pageAnnotations(page, { signal });
  const all = commentCount(records);
  if (all === 0) return 0;
  const here = new Set(records.map((a) => a.id));
  const elsewhere = records.some((a) => a.inReplyTo !== undefined && !here.has(a.inReplyTo));
  try {
    const threads = await client.commentThreads(elsewhere ? { signal } : { pages: [page], signal });
    return commentCount(records, hiddenAnnotations(threadViews(threads)));
  } catch {
    return all;
  }
}
