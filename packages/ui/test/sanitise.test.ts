import { describe, expect, it } from "vitest";
import {
  categoryDetail,
  chosenCategories,
  itemText,
  keptLines,
  keptText,
  leftAfter,
  presetOf,
  presetSelection,
  reportJson,
  reportText,
  rowWarning,
  type SanitiseCategoryName,
  type SanitiseReportData,
  selectedCount,
  toggled,
  totalFound,
} from "../src/security/sanitise.ts";
import { SanitiseFlow } from "../src/security/sanitise-flow.ts";

/** A preview of a file holding a little of everything. */
const PREVIEW: SanitiseReportData = {
  schema: "laminapdf.sanitise/1",
  categories: ["history", "metadata", "attachments", "active-content", "annotations", "hidden-content"],
  kept: [],
  metadata: [{ kind: "info" }, { kind: "xmp", object: 12 }, { kind: "thumbnail", object: 30, holder: 4 }],
  annotations: [
    { kind: "annotation", object: 40, index: 2, subtype: "Highlight" },
    { kind: "annotation", object: 41, index: 2, subtype: "Text" },
  ],
  attachments: [{ kind: "embedded-file", object: 21 }],
  activeContent: [{ kind: "trigger", object: 50, subtype: "JavaScript", trigger: "OpenAction" }],
  hiddenContent: [{ kind: "hidden-text", holder: 3, index: 8, subtype: "off-page" }],
  hiddenKept: [{ kind: "invisible-text", object: 3, index: 0, count: 2 }],
  history: [
    { kind: "revision", index: 0 },
    { kind: "revision", index: 1 },
    { kind: "unreferenced-object", object: 99 },
  ],
  warnings: [],
};

const set = (...c: SanitiseCategoryName[]) => new Set(c);

describe("the Sanitise dialog's presets and counts", () => {
  it("before sharing ticks every category but the comments, as G07 draws", () => {
    expect([...presetSelection("sharing", set())].sort()).toEqual(
      ["active-content", "attachments", "hidden-content", "history", "metadata"].sort(),
    );
  });

  it("everything ticks every category, and Custom keeps what is ticked, with earlier versions always on", () => {
    expect(presetSelection("everything", set()).size).toBe(6);
    expect([...presetSelection("custom", set("metadata"))].sort()).toEqual(["history", "metadata"]);
  });

  it("names the preset a selection matches, and Custom for any other", () => {
    const sharing = presetSelection("sharing", set());
    expect(presetOf(sharing)).toBe("sharing");
    expect(presetOf(toggled(sharing, "annotations", true))).toBe("everything");
    expect(presetOf(toggled(sharing, "metadata", false))).toBe("custom");
  });

  it("never unticks earlier versions", () => {
    expect(toggled(set("history"), "history", false).has("history")).toBe(true);
  });

  it("counts what was found, and what the button removes follows the selection", () => {
    expect(totalFound(PREVIEW)).toBe(11);
    const sharing = presetSelection("sharing", set());
    expect(selectedCount(PREVIEW, sharing)).toBe(9);
    expect(selectedCount(PREVIEW, toggled(sharing, "annotations", true))).toBe(11);
    expect(selectedCount(PREVIEW, toggled(sharing, "metadata", false))).toBe(6);
  });

  it("runs the chosen categories in report order, with earlier versions", () => {
    expect(chosenCategories(set("annotations", "metadata"))).toEqual(["metadata", "annotations", "history"]);
  });

  it("says what each row found in plain words", () => {
    expect(categoryDetail(PREVIEW, "annotations")).toBe("Comment (Highlight) and comment (Text)");
    expect(categoryDetail(PREVIEW, "metadata")).toBe("Document information, XMP metadata packet and page thumbnail");
    expect(categoryDetail(PREVIEW, "active-content")).toBe("Script");
    expect(categoryDetail(PREVIEW, "history")).toBe(
      "Always removed: sanitising rewrites the file without its 2 earlier versions and 1 object nothing uses",
    );
    expect(categoryDetail({ ...PREVIEW, attachments: [] }, "attachments")).toBe("None found");
  });

  it("warns on Scripts and actions when the form is built with XFA alone", () => {
    expect(rowWarning(PREVIEW, "active-content")).toBeUndefined();
    const xfa = { ...PREVIEW, warnings: [{ code: "xfa-only-content-removed" }] };
    expect(rowWarning(xfa, "active-content")).toMatch(/XFA/);
  });
});

describe("the Sanitise report", () => {
  const report: SanitiseReportData = { ...PREVIEW, categories: ["history", "metadata"], kept: ["annotations"] };

  it("names each item by its kind, page and object number", () => {
    expect(itemText({ kind: "annotation", object: 40, index: 2, subtype: "Highlight" })).toBe(
      "Comment (Highlight) · page 3 · object 40",
    );
    expect(itemText({ kind: "revision", index: 0 })).toBe("Earlier version 1");
    expect(itemText({ kind: "trigger", object: 50, subtype: "JavaScript", trigger: "OpenAction" })).toBe(
      "Script that runs when the file opens · object 50",
    );
    expect(itemText({ kind: "trigger", subtype: "Launch", trigger: "AA/WC", holder: 4 })).toBe(
      "Launch of another app that runs on event AA/WC · in object 4",
    );
    expect(itemText({ kind: "action", object: 7, subtype: "Rendition" })).toBe("Action (Rendition) · object 7");
    expect(keptText({ kind: "invisible-text", object: 3, index: 0, count: 2 })).toBe(
      "Invisible text (a scan’s recognised text) (2) · page 1 · object 3",
    );
  });

  it("keeps the unticked categories with their counts and the hidden content that stayed", () => {
    expect(keptLines(report, PREVIEW)).toEqual([
      "Comments and markup: 2 items, not selected",
      "Invisible text (a scan’s recognised text) (2) · page 1 · object 3",
    ]);
  });

  it("counts what the scan after removal still finds, but the earlier versions the save drops", () => {
    expect(leftAfter(report, { ...PREVIEW, metadata: [] })).toBe(0);
    expect(leftAfter(report, PREVIEW)).toBe(3);
  });

  it("exports object numbers and counts and none of the document's text", () => {
    const json = JSON.parse(reportJson(report, 0)) as Record<string, unknown>;
    expect(json.schema).toBe("laminapdf.sanitise/1");
    expect(json.scan).toEqual({ left: 0 });
    const text = reportText(report, { when: "1 Dec 2026, 10:00", left: 0, preview: PREVIEW });
    expect(text).toContain("XMP metadata packet · object 12");
    expect(text).toContain("A scan after removal found nothing left in the removed categories.");
    expect(text).toContain("Kept");
  });
});

describe("the Sanitise flow", () => {
  /** A host whose preview is `PREVIEW` before the removal and `after` once it ran. */
  function host(after: SanitiseReportData, signatures = 0) {
    let applied: readonly SanitiseCategoryName[] | undefined;
    const removed: number[] = [];
    const calls = {
      preview: (categories: readonly SanitiseCategoryName[]) =>
        Promise.resolve(applied === undefined ? PREVIEW : { ...after, categories: [...categories] }),
      signatures: () => Promise.resolve(signatures),
      apply: (categories: readonly SanitiseCategoryName[]) => {
        applied = categories;
        return Promise.resolve({ ...PREVIEW, categories: [...categories], kept: [] });
      },
      removed: (count: number) => removed.push(count),
    };
    return { calls, removed, applied: () => applied };
  }
  const empty: SanitiseReportData = {
    ...PREVIEW,
    metadata: [],
    annotations: [],
    attachments: [],
    activeContent: [],
    hiddenContent: [],
  };

  it("looks through the file, removes what is ticked, and reports what the scan after found", async () => {
    const { calls, removed, applied } = host(empty);
    const flow = new SanitiseFlow(calls);
    const opening = flow.open();
    expect(flow.getState().dialog.phase).toBe("scanning");
    await opening;
    expect(flow.getState().dialog.phase).toBe("ready");
    flow.choosePreset("everything");
    await flow.remove();
    const state = flow.getState();
    expect([applied(), state.dialog.phase, state.reportOpen, state.report?.left, removed]).toEqual([
      ["metadata", "annotations", "attachments", "active-content", "hidden-content", "history"],
      "closed",
      true,
      0,
      [11],
    ]);
  });

  it("says what the scan still found, and keeps the dialog open with the reason when the removal fails", async () => {
    const { calls } = host(PREVIEW);
    const flow = new SanitiseFlow(calls);
    await flow.open();
    await flow.remove();
    // Before sharing kept the comments, so the scan counts the other four categories.
    expect(flow.getState().report?.left).toBe(6);
    const failing = new SanitiseFlow({ ...calls, apply: () => Promise.reject(new Error("sanitise-limit")) });
    await failing.open();
    await failing.remove();
    expect([failing.getState().dialog.phase, failing.getState().error]).toEqual(["ready", "sanitise-limit"]);
  });

  it("forgets a preview that answers after the dialog closed", async () => {
    const { calls } = host(empty);
    const flow = new SanitiseFlow(calls);
    const opening = flow.open();
    flow.close();
    await opening;
    expect(flow.getState().dialog.phase).toBe("closed");
  });
});
