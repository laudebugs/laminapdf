// Mark an area of a PDF for redaction, accept the mark, and see what applying it would take.
// A mark is an annotation: it holds the area and how the box will look, never the text under it,
// and nothing is removed until the marks are applied. The selection says exactly which glyphs go,
// whole words with them, so a preview and the removal can't disagree. Needs `init({ extract: true })`.
import { Document } from "@laminapdf/sdk";

/**
 * `bytes` with `area` (`[x0, y0, x1, y1]` of its first page, in points from the top left) marked
 * and accepted, saved incrementally, and what each mark would take: counts, never the words.
 */
export function markForRedaction(
  bytes: Uint8Array,
  area: readonly [number, number, number, number],
): { report: string; marked: Uint8Array<ArrayBuffer> } {
  using doc = Document.open(bytes);
  const args = doc.markRedactionArea(0, area);
  const [id] = doc.apply([{ op: "markRedaction", args }]).createdAnnotations;
  if (id === undefined) throw new Error("a mark is always created");
  doc.apply([{ op: "setReviewState", args: { target: id, state: "accepted" } }]);
  const lines = doc.redactionMarks().map((mark) => {
    const taken = doc.redactionSelection(mark.page, [mark.mark.area]);
    const state = mark.review === "accepted" ? "accepted" : "to review";
    return `page ${mark.page + 1}: ${state}; glyphs ${taken.glyphs.length}, stretches ${taken.stretches.length}, terms ${taken.terms.length}`;
  });
  // Marks are annotations, so they save as an update the file's signatures allow.
  return { report: `${lines.join("\n")}\n`, marked: doc.save({ mode: "incremental" }) };
}
