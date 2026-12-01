// Sanitising: doc.sanitise and the strip ops through doc.apply, the report each returns, and what
// the saved file still holds. A test's title starts with the capability it proves (its tag:
// capability G.08, column pdf), which `cargo xtask capabilities` counts.
import { Document, init, isLaminaPdfError } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { sanitiseAFile } from "../examples/sanitise-a-file.js";
import { read, readText, thrown } from "./helpers.js";

beforeAll(() => init());

function hidden(): Document {
  return Document.open(read("fixtures/sanitise/hidden-everything.pdf"));
}

describe("sanitise", () => {
  it("[cap G.08 pdf round-trip] [cap G.09 pdf round-trip] [cap G.10 pdf round-trip] removes every category, reports each item, and saves one clean revision", () => {
    using doc = hidden();
    const { sanitised } = doc.sanitise();
    expect(sanitised?.schema).toBe("laminapdf.sanitise/1");
    // Every category it takes ran; hidden content, which it can't take yet, is reported as kept.
    expect(sanitised?.kept).toEqual([]);
    expect(sanitised?.warnings).toContainEqual({ code: "hidden-content-kept" });
    expect(sanitised?.metadata.some((r) => r.kind === "info")).toBe(true);
    expect(sanitised?.attachments.filter((r) => r.kind === "embedded-file").map((r) => r.object)).toEqual([21, 22]);
    expect(sanitised?.activeContent.some((r) => r.kind === "xfa")).toBe(true);
    expect(sanitised?.history.filter((r) => r.kind === "revision").length).toBe(2);
    const bytes = doc.save();
    using saved = Document.open(bytes);
    const text = new TextDecoder("latin1").decode(bytes);
    expect([text.split("startxref").length - 1, saved.attachments().length, saved.info.title]).toEqual([
      1,
      0,
      undefined,
    ]);
  });

  it("keeps the categories it isn't given and says so", () => {
    using doc = hidden();
    const { sanitised } = doc.sanitise(["metadata"]);
    expect(sanitised?.kept).toEqual(["attachments", "active-content", "annotations"]);
    expect(sanitised?.annotations).toEqual([]);
  });

  it("applies the strip ops as edits and undoes them in one step", () => {
    using doc = hidden();
    const edited = doc.apply([{ op: "stripActiveContent", args: {} }]);
    expect(edited.sanitised?.warnings).toContainEqual({ code: "field-formatting-removed", fields: [41] });
    doc.undo();
    expect(doc.hasUnsavedChanges).toBe(false);
  });

  it("refuses a category it doesn't know", () => {
    using doc = hidden();
    const op = { op: "sanitise", args: { categories: ["hidden-content"] } } as unknown as Parameters<
      Document["apply"]
    >[0][0];
    expect(
      isLaminaPdfError(
        thrown(() => doc.apply([op])),
        "invalid-argument",
      ),
    ).toBe(true);
  });

  it("leaves no step to undo on a file with nothing to remove, and the rewrite it asks for can be cancelled", () => {
    using doc = Document.open(read("fixtures/sanitise/sanitise-clean.pdf"));
    doc.sanitise();
    expect([doc.rewriteRequested(), doc.hasUnsavedChanges]).toEqual([true, true]);
    doc.cancelRewrite();
    expect([doc.rewriteRequested(), doc.hasUnsavedChanges]).toEqual([false, false]);
  });

  it("the example prints what it removed, as the Rust example does", () => {
    const { report, clean } = sanitiseAFile(read("fixtures/sanitise/hidden-everything.pdf"));
    expect(report).toBe(readText("fixtures/reveal/examples/sanitise_a_file.txt"));
    expect(clean.length).toBeGreaterThan(0);
  });
});
