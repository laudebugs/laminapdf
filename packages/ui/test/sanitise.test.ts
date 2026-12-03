import { describe, expect, it, vi } from "vitest";
import {
  capped,
  categoryDetail,
  chosenCategories,
  itemText,
  keptCount,
  keptLines,
  keptText,
  leftAfter,
  presetOf,
  presetSelection,
  removedSections,
  reportJson,
  reportText,
  rowWarning,
  type SanitiseCategoryName,
  type SanitiseReportData,
  selectedCount,
  toggled,
  totalFound,
} from "../src/security/sanitise.ts";
import {
  failureWords,
  foundCount,
  nothingHidden,
  removeCount,
  SanitiseFlow,
  type SanitiseState,
} from "../src/security/sanitise-flow.ts";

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
    expect(categoryDetail(PREVIEW, "annotations")).toBe("Highlight and note");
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
      "Highlight · page 3 · object 40",
    );
    expect(itemText({ kind: "revision", index: 0 })).toBe("Earlier version 1");
    expect(itemText({ kind: "trigger", object: 50, subtype: "JavaScript", trigger: "OpenAction" })).toBe(
      "Script that runs when the file opens · object 50",
    );
    expect(itemText({ kind: "trigger", subtype: "Launch", trigger: "AA/WS", holder: 4 })).toBe(
      "Launch of another app that runs before the file is saved · in object 4",
    );
    expect(itemText({ kind: "action", object: 7, subtype: "Rendition" })).toBe("Action · object 7");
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
    await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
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
    await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
    await flow.remove();
    // Before sharing kept the comments, so the scan counts the other four categories.
    expect(flow.getState().report?.left).toBe(6);
    const failing = new SanitiseFlow({ ...calls, apply: () => Promise.reject(new Error("sanitise-limit")) });
    await failing.open();
    await vi.waitFor(() => expect(failing.getState().chosen).toBeDefined());
    await failing.remove();
    expect([failing.getState().dialog.phase, failing.getState().error]).toEqual([
      "ready",
      "the file is too large or too deeply nested to sanitise.",
    ]);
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

describe("the Sanitise words after review", () => {
  const HOSTILE = "Evil‮gnp.exe#20" + "x".repeat(500);

  it("never shows or exports a subtype or trigger the file wrote that isn't a known name", () => {
    const item = { kind: "annotation", object: 9, subtype: HOSTILE, trigger: HOSTILE };
    expect(itemText(item)).toBe("Comment · object 9");
    expect(itemText({ kind: "trailer-entry", subtype: HOSTILE })).toBe("Trailer entry");
    const report = { ...PREVIEW, annotations: [item], kept: [], categories: [...PREVIEW.categories] };
    const json = reportJson(report, 0);
    expect(json).not.toContain("Evil");
    expect((JSON.parse(json) as { annotations: { subtype: string }[] }).annotations[0]?.subtype).toBe("other");
  });

  it("names known subtypes and events in words, never as PDF keys", () => {
    expect(itemText({ kind: "annotation", object: 1, subtype: "Highlight" })).toBe("Highlight · object 1");
    expect(itemText({ kind: "trigger", subtype: "JavaScript", trigger: "AA/WC" })).toBe(
      "Script that runs before the file closes",
    );
    expect(itemText({ kind: "trigger", subtype: "JavaScript", trigger: "AA/Zz" })).toBe(
      "Script that runs on another event",
    );
    expect(itemText({ kind: "layer-content", subtype: "xobject", holder: 3 })).toBe(
      "Content in a hidden layer · in object 3",
    );
    expect(itemText({ kind: "something-new", object: 2 })).toBe("Other hidden item · object 2");
  });

  it("says when earlier versions hold only objects nothing uses", () => {
    const report = {
      ...PREVIEW,
      history: [{ kind: "unreferenced-object", object: 4 }, { kind: "unreferenced-object" }],
    };
    expect(categoryDetail(report, "history")).toBe(
      "Always removed: sanitising rewrites the file without 2 objects nothing uses",
    );
  });

  it("shows at most a few hundred lines of a list, and says how many more", () => {
    const many = Array.from({ length: 100_000 }, (_, i) => i);
    expect(capped(many)).toEqual({ shown: many.slice(0, 200), more: 99_800 });
    expect(capped([1, 2])).toEqual({ shown: [1, 2], more: 0 });
  });

  it("says the signatures the rewrite removes, and lists no kept category that held nothing", () => {
    const report = {
      ...PREVIEW,
      categories: ["history"] as SanitiseCategoryName[],
      kept: ["metadata", "annotations"] as SanitiseCategoryName[],
      hiddenKept: [],
    };
    const text = reportText(report, { when: "now", left: 0, preview: { ...PREVIEW, annotations: [] }, signatures: 1 });
    expect(text).toContain("1 signature is removed when you save");
    expect(text).toContain("Document information and metadata: 3 items, not selected");
    expect(text).not.toContain("Comments and markup");
  });

  it("leaves out a ticked category that had nothing, and counts the items kept", () => {
    const report = {
      ...PREVIEW,
      categories: ["history", "metadata", "attachments"] as SanitiseCategoryName[],
      attachments: [],
      kept: ["annotations"] as SanitiseCategoryName[],
    };
    expect(removedSections(report).map((s) => s.category)).toEqual(["metadata", "history"]);
    expect(keptCount(report, PREVIEW)).toBe(3);
  });
});

describe("the Sanitise flow after review", () => {
  /** A host whose preview of `categories` comes from `answer`, recording each call. */
  function recording(answer: (categories: readonly SanitiseCategoryName[]) => SanitiseReportData) {
    const asked: string[] = [];
    return {
      asked,
      host: {
        preview: (categories: readonly SanitiseCategoryName[]) => {
          asked.push(categories.join(","));
          return Promise.resolve(answer(categories));
        },
        signatures: () => Promise.resolve(0),
        apply: (categories: readonly SanitiseCategoryName[]) =>
          Promise.resolve({ ...PREVIEW, categories: [...categories] }),
        removed: () => undefined,
      },
    };
  }

  it("counts the button from a preview of the categories ticked, not the first one's", async () => {
    // Earlier versions hold fewer unused objects when less else goes.
    const { host, asked } = recording((categories) =>
      categories.length < 6 && !categories.includes("annotations")
        ? { ...PREVIEW, history: [{ kind: "revision" }] }
        : PREVIEW,
    );
    const flow = new SanitiseFlow(host);
    await flow.open();
    flow.tick("attachments", false);
    flow.tick("active-content", false);
    expect(flow.getState().chosen).toBeUndefined();
    await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
    // Metadata (3), hidden content (1) and the one earlier version: 5, where the first preview said 7.
    expect([removeCount(flow.getState()), selectedCount(PREVIEW, flow.getState().selection)]).toEqual([5, 7]);
    // The ticks that changed twice in a row were read once.
    expect(asked.at(-1)).toBe("metadata,hidden-content,history");
    expect(asked.filter((a) => a === "metadata,hidden-content,history")).toHaveLength(1);
  });

  it("shows a category whose preview fails as unavailable, with words, and keeps the others", async () => {
    const failing = (category: SanitiseCategoryName) => (categories: readonly SanitiseCategoryName[]) => {
      if (categories.includes(category)) throw Object.assign(new Error("raw engine text"), { code: "sanitise-limit" });
      return PREVIEW;
    };
    const flow = new SanitiseFlow(recording(failing("attachments")).host);
    await flow.open();
    const { dialog, selection } = flow.getState();
    expect(dialog.phase === "ready" && [...dialog.unavailable]).toEqual([
      ["attachments", "the file is too large or too deeply nested to sanitise."],
    ]);
    expect([selection.has("attachments"), selection.has("metadata")]).toEqual([false, true]);
    const hidden = new SanitiseFlow(recording(failing("hidden-content")).host);
    await hidden.open();
    const state = hidden.getState().dialog;
    expect(state.phase === "ready" && [...state.unavailable.keys()]).toEqual(["hidden-content"]);
  });

  it("shows hidden content as unavailable where the build can't remove it", async () => {
    const flow = new SanitiseFlow(
      recording((categories) =>
        categories.includes("hidden-content")
          ? { ...PREVIEW, hiddenContent: [], warnings: [{ code: "hidden-content-kept" }] }
          : PREVIEW,
      ).host,
    );
    await flow.open();
    const { dialog } = flow.getState();
    expect(dialog.phase === "ready" && [...dialog.unavailable]).toEqual([
      ["hidden-content", "this app can’t remove hidden content yet."],
    ]);
  });

  it("fails the dialog in words when not even earlier versions can be read", async () => {
    const flow = new SanitiseFlow(
      recording(() => {
        throw new Error("an encrypted document can't be edited yet: its edits can't be saved (encrypted-base)");
      }).host,
    );
    await flow.open();
    expect(flow.getState().dialog).toEqual({
      phase: "failed",
      reason: "a password-protected file can’t be changed here.",
    });
  });
});

describe("the Sanitise dialog after the second review", () => {
  /** A preview that found nothing in any category. */
  const EMPTY: SanitiseReportData = {
    ...PREVIEW,
    metadata: [],
    annotations: [],
    attachments: [],
    activeContent: [],
    hiddenContent: [],
    hiddenKept: [],
    history: [],
  };

  /** A ready dialog over `preview`, with `unavailable` rows. */
  function ready(preview: SanitiseReportData, unavailable: [SanitiseCategoryName, string][] = []): SanitiseState {
    return {
      dialog: { phase: "ready", preview, signatures: 0, unavailable: new Map(unavailable) },
      selection: presetSelection("sharing", new Set()),
      preset: "sharing",
      chosen: preview,
      busy: false,
      error: undefined,
      report: undefined,
      reportOpen: false,
    };
  }

  it("says nothing is hidden only when it read every category and found nothing", () => {
    const kept: [SanitiseCategoryName, string][] = [["hidden-content", "this app can’t remove hidden content yet."]];
    expect([
      nothingHidden(ready(EMPTY)),
      nothingHidden(ready(EMPTY, kept)),
      foundCount(ready(EMPTY, kept)),
      nothingHidden(ready(PREVIEW)),
    ]).toEqual([true, false, 0, false]);
  });

  it("keeps the checklist when the only hidden things are in a category the app can't remove", async () => {
    // The desktop's engine: base categories empty, hidden content kept with its warning.
    const flow = new SanitiseFlow({
      preview: (categories) =>
        Promise.resolve(
          categories.includes("hidden-content") ? { ...EMPTY, warnings: [{ code: "hidden-content-kept" }] } : EMPTY,
        ),
      signatures: () => Promise.resolve(0),
      apply: () => Promise.resolve(EMPTY),
      removed: () => undefined,
    });
    await flow.open();
    await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
    const state = flow.getState();
    expect([nothingHidden(state), state.dialog.phase === "ready" && [...state.dialog.unavailable.keys()]]).toEqual([
      false,
      ["hidden-content"],
    ]);
  });

  it("names a failure by its code, and anything else in general words", () => {
    const coded = (code: string, message = "raw text") => Object.assign(new Error(message), { code });
    expect([
      failureWords(coded("edit-diverged")),
      // The desktop engine's refusal names the op's code as its message.
      failureWords(coded("edit-refused", "sanitise-incomplete")),
      // A worker's own error passes its code in brackets in the message.
      failureWords(coded("worker-failed", "an encrypted document can't be edited yet (encrypted-base)")),
      // The words of a code, without the code, are just words.
      failureWords(new Error("an edit failed and couldn't be undone: diverged")),
      failureWords("not an error"),
    ]).toEqual([
      "an earlier edit failed; open the file again.",
      "something stayed after the removal, so nothing was removed.",
      "a password-protected file can’t be changed here.",
      "something in the file stopped it.",
      "something in the file stopped it.",
    ]);
  });
});
