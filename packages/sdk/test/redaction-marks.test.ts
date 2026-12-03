// Marking text and areas for redaction and reviewing the marks, which reads text and so needs the
// extract or text module. Marking removes nothing, so no test here carries a capability tag: G.06
// flips only when applying ships.
import { Document, init, isLaminaPdfError, type Op } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { markForRedaction } from "../examples/mark-for-redaction.js";
import { read, readText, thrown } from "./helpers.js";

beforeAll(() => init({ extract: true }));

function textLine(): Document {
  return Document.open(read("fixtures/redaction/text-line.pdf"));
}

describe("redaction marks", () => {
  it("marks an area, carries no text, and lists the mark to review with the text under it", () => {
    using doc = textLine();
    const args = doc.markRedactionArea(0, [120, 80, 210, 96]);
    expect(Object.keys(args).sort()).toEqual(["area", "look", "page"]);
    const [id] = doc.apply([{ op: "markRedaction", args }]).createdAnnotations;
    const [mark] = doc.redactionMarks();
    expect([mark?.id, mark?.review, mark?.text.includes("SECRET-text-1")]).toEqual([id, "toReview", true]);
    expect(doc.pageAnnotations(0)[0]?.contents).toBeUndefined();
  });

  it("accepts, rejects and deletes a mark through the review ops", () => {
    using doc = textLine();
    const [id] = doc.apply([
      { op: "markRedaction", args: doc.markRedaction(0, [[120, 80, 210, 94]]) },
    ]).createdAnnotations;
    if (id === undefined) throw new Error("no mark");
    const review = (state: "accepted" | "rejected") => {
      doc.apply([{ op: "setReviewState", args: { target: id, state } }]);
      return doc.redactionMarks()[0]?.review;
    };
    expect([review("accepted"), review("rejected")]).toEqual(["accepted", "rejected"]);
    doc.apply([{ op: "deleteAnnot", args: { id } }]);
    expect(doc.redactionMarks()).toEqual([]);
  });

  it("changes a mark's look with a redact spec patch", () => {
    using doc = textLine();
    const [id] = doc.apply([
      { op: "markRedaction", args: doc.markRedactionArea(0, [100, 100, 200, 140]) },
    ]).createdAnnotations;
    if (id === undefined) throw new Error("no mark");
    doc.apply([
      { op: "updateAnnot", args: { id, spec: { type: "redact", fill: "#ffffff", overlayText: "Redacted" } } },
    ]);
    expect(doc.redactionMarks()[0]?.mark.look).toEqual({ fill: "#ffffff", overlayText: "Redacted", repeat: false });
  });

  it("refuses contents on a mark, so the marked text can't be copied into it", () => {
    using doc = textLine();
    const [id] = doc.apply([
      { op: "markRedaction", args: doc.markRedactionArea(0, [100, 100, 200, 140]) },
    ]).createdAnnotations;
    const e = thrown(() => doc.apply([{ op: "updateAnnot", args: { id: id ?? "", contents: "SECRET-text-1" } }]));
    expect(isLaminaPdfError(e, "invalid-op")).toBe(true);
  });

  it("selects whole tokens and gives each stretch its fixed box and its terms", () => {
    using doc = textLine();
    // Part of "SECRET-text-2" on the second line only: the whole token goes.
    const selection = doc.redactionSelection(0, [{ type: "area", rect: { x0: 150, y0: 680, x1: 156, y1: 690 } }]);
    expect(selection.stretches.map((s) => s.text)).toEqual(["SECRET-text-2"]);
    expect(selection.stretches[0]?.snapped).toHaveLength(8);
    // The stretch, ticked, and its words of four letters or more, offered unticked.
    expect(selection.terms.map((t) => [t.text, t.kind, t.ticked])).toEqual([
      ["SECRET-text-2", "stretch", true],
      ["SECRET", "word", false],
      ["text", "word", false],
    ]);
  });

  it("applies the frozen markRedaction sample", () => {
    using doc = Document.open(read("fixtures/golden/examples/links_and_outlines.pdf"));
    const sample = JSON.parse(readText("fixtures/ops/v1/mark-redaction.json")) as Op & { args: { page: string } };
    const op = { ...sample, args: { ...sample.args, page: doc.page(0).id } } as Op;
    expect(doc.apply([op]).createdAnnotations).toHaveLength(1);
  });

  it("gives each mark its own stretches, and warns when a page shows text it can't place", () => {
    using doc = textLine();
    doc.apply([{ op: "markRedaction", args: doc.markRedactionArea(0, [120, 80, 210, 96]) }]);
    const [mark] = doc.redactionMarks();
    expect([mark?.stretches.map((s) => s.text), mark?.warnings]).toEqual([["lead: SECRET-text-1"], []]);
  });

  it("runs the example, whose report matches the Rust example's", () => {
    const file = read("fixtures/redaction/text-line.pdf");
    const { report, marked } = markForRedaction(file, [120, 80, 210, 96]);
    expect(report).toBe(readText("fixtures/reveal/examples/mark_for_redaction.txt"));
    expect(marked.subarray(0, file.length)).toEqual(file);
  });
});
