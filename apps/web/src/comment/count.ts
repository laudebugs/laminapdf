// How many comments a page holds, for Comment mode's toolbar count.

import type { PageAnnotation } from "@laminapdf/sdk";

/** The subtypes the count leaves out: pop-ups go with their note; links, widgets and redaction marks aren't comments. */
const NOT_COMMENTS = new Set(["Popup", "Link", "Widget", "Redact"]);

/**
 * How many comments a page's records hold: pop-ups, links, widgets and redaction marks aren't
 * comments, nor are the review states and replies of a mark, which Redact mode's Review tab lists.
 */
export function commentCount(records: readonly PageAnnotation[]): number {
  const marks = new Set(records.filter((a) => a.subtype === "Redact").map((a) => a.id));
  return records.filter((a) => !NOT_COMMENTS.has(a.subtype) && (a.inReplyTo === undefined || !marks.has(a.inReplyTo)))
    .length;
}
