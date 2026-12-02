// Removing hidden content (`hidden-content`, `stripHiddenContent`), which edits pages' content and
// so needs the extract or text module. A test's title starts with the capability it proves (its
// tag: capability G.13, column pdf), which `cargo xtask capabilities` counts.
import { Document, init } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { sanitiseAFile } from "../examples/sanitise-a-file.js";
import { read, readText } from "./helpers.js";

beforeAll(() => init({ extract: true }));

function hidden(): Document {
  return Document.open(read("fixtures/sanitise/only-hidden.pdf"));
}

describe("sanitise hidden content", () => {
  it("[cap G.13 pdf write] removes off layers, content off the page and hidden text, and keeps the OCR layer", () => {
    using doc = hidden();
    const { sanitised } = doc.sanitise();
    expect(sanitised?.categories).toContain("hidden-content");
    expect(sanitised?.warnings).not.toContainEqual({ code: "hidden-content-kept" });
    const kinds = new Set(sanitised?.hiddenContent.map((r) => `${r.kind}:${r.subtype ?? ""}`));
    for (const kind of [
      "layer-content:text",
      "layer-content:image",
      "off-page-content:text",
      "hidden-text:low-contrast",
      "hidden-text:tiny",
      "hidden-text:covered",
      "optional-content-group:",
    ]) {
      expect(kinds).toContain(kind);
    }
    expect(sanitised?.hiddenKept).toContainEqual({ kind: "invisible-text", object: 3, index: 0, count: 1 });
    // The saved file has nothing hidden left to remove.
    using saved = Document.open(doc.save());
    expect(saved.sanitise(["hidden-content"]).sanitised?.hiddenContent).toEqual([]);
  });

  it("previews the hidden content a sanitise then removes", () => {
    using doc = hidden();
    const preview = doc.previewSanitise(["hidden-content"]);
    expect(preview.hiddenContent.length).toBeGreaterThan(0);
    expect(doc.hasUnsavedChanges).toBe(false);
    expect(doc.sanitise(["hidden-content"]).sanitised).toEqual(preview);
  });

  it("applies stripHiddenContent as an edit and undoes it in one step", () => {
    using doc = hidden();
    const edited = doc.apply([{ op: "stripHiddenContent", args: {} }]);
    expect(edited.sanitised?.hiddenContent.length).toBeGreaterThan(0);
    doc.undo();
    expect(doc.hasUnsavedChanges).toBe(false);
  });

  it("takes hidden content in a transaction too", () => {
    using doc = hidden();
    doc.transact((tx) => tx.sanitise());
    expect(doc.hasUnsavedChanges).toBe(true);
    // Nothing hidden is left for a second sanitise to take: the transaction's took it.
    expect(doc.sanitise(["hidden-content"]).sanitised?.hiddenContent).toEqual([]);
  });

  it("the example prints what it removed, as the Rust example does", () => {
    const { report, clean } = sanitiseAFile(read("fixtures/sanitise/hidden-everything.pdf"));
    expect(report).toBe(readText("fixtures/reveal/examples/sanitise_a_file.txt"));
    expect(clean.length).toBeGreaterThan(0);
  });
});
