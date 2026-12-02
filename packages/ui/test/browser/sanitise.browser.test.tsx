import { afterEach, describe, expect, it } from "vitest";
import { SanitiseDialog, type SanitiseReportData, SanitiseReportPanel, type SanitiseState } from "../../src/editing.ts";
import { SanitiseOfferNotice } from "../../src/security/sanitise-offer.tsx";
import { cleanup, renderIn, settled } from "./render.tsx";

afterEach(cleanup);

const noop = () => {};

describe("the Sanitise report", () => {
  it("draws the first few hundred of a hundred thousand items and says how many more", async () => {
    const metadata = Array.from({ length: 100_000 }, (_, i) => ({ kind: "metadata-stream", object: i + 1 }));
    const report: SanitiseReportData = {
      schema: "laminapdf.sanitise/1",
      categories: ["history", "metadata"],
      kept: [],
      metadata,
      annotations: [],
      attachments: [],
      activeContent: [],
      hiddenContent: [],
      hiddenKept: [],
      history: [],
      warnings: [],
    };
    const started = performance.now();
    const host = renderIn(
      <SanitiseReportPanel
        state={{ report, preview: report, left: 0, at: new Date(0), signatures: 0 }}
        isOpen
        when="1 Jan 1970"
        unsaved={false}
        keys="mac"
        onExport={noop}
        onCopy={noop}
        onClose={noop}
      />,
    );
    await settled();
    expect(host.querySelectorAll(".paper-sanitise-report-items li")).toHaveLength(201);
    expect(host.textContent).toContain("and 99,800 more");
    expect(performance.now() - started).toBeLessThan(5000);
  });
});

/** A preview that found nothing, with `metadata` in Document information. */
function preview(metadata: SanitiseReportData["metadata"] = []): SanitiseReportData {
  return {
    schema: "laminapdf.sanitise/1",
    categories: ["history", "metadata", "attachments", "active-content", "annotations", "hidden-content"],
    kept: [],
    metadata,
    annotations: [],
    attachments: [],
    activeContent: [],
    hiddenContent: [],
    hiddenKept: [],
    history: [],
    warnings: [],
  };
}

/** The dialog, ready, over `found`, with `unavailable` rows. */
function ready(found: SanitiseReportData, unavailable: [string, string][] = []): SanitiseState {
  return {
    dialog: { phase: "ready", preview: found, signatures: 0, unavailable: new Map(unavailable) as never },
    selection: new Set(["metadata", "attachments", "active-content", "hidden-content", "history"]),
    preset: "sharing",
    chosen: found,
    busy: false,
    error: undefined,
    report: undefined,
    reportOpen: false,
  };
}

const dialogOf = (state: SanitiseState) => (
  <SanitiseDialog state={state} fileName="file.pdf" onPreset={noop} onTick={noop} onRemove={noop} onClose={noop} />
);

describe("the Sanitise dialog", () => {
  it("never says nothing is hidden when a category couldn't be read: its row says why", async () => {
    renderIn(dialogOf(ready(preview(), [["hidden-content", "this app can’t remove hidden content yet."]])));
    await settled();
    const dialog = document.querySelector('[role="dialog"]') as HTMLElement;
    const buttons = [...dialog.querySelectorAll("button")].map((b) => [b.textContent, b.disabled]);
    expect(dialog.textContent).not.toContain("Nothing hidden to remove");
    expect(dialog.textContent).toContain("Can’t be removed: this app can’t remove hidden content yet.");
    expect(dialog.querySelector('[role="status"]')?.textContent).toBe(
      "Found nothing that can be removed. Not checked: Hidden layers and off-page content.",
    );
    expect(buttons.filter(([text]) => text === "Cancel" || text === "Remove")).toEqual([
      ["Cancel", false],
      ["Remove", true],
    ]);
  });

  it("says nothing is hidden when it read every category and found nothing", async () => {
    renderIn(dialogOf(ready(preview())));
    await settled();
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain("Nothing hidden to remove");
  });

  it("puts only the first few hundred of a hundred thousand items in words, and says how many more", async () => {
    const metadata = Array.from({ length: 100_000 }, (_, i) => ({ kind: "metadata-stream", object: i + 1 }));
    const started = performance.now();
    renderIn(dialogOf(ready(preview(metadata))));
    await settled();
    const list = document.querySelector('[role="dialog"] ul[aria-label="Document information and metadata"]');
    expect([list?.querySelectorAll("li").length, list?.lastElementChild?.textContent]).toEqual([
      201,
      "and 99,800 more",
    ]);
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain("100,000 items");
    expect(performance.now() - started).toBeLessThan(5000);
  });
});

describe("Export…'s offer to sanitise first", () => {
  const offer = (activeContent: { kind: string; subtype?: string }[]) => (
    <SanitiseOfferNotice offer={{ found: { attachments: [], activeContent }, onSanitise: noop }} />
  );

  it("counts the triggers that run JavaScript as scripts, and a link to the web as none", async () => {
    const link = renderIn(offer([{ kind: "trigger", subtype: "URI" }]));
    const script = renderIn(
      offer([
        { kind: "trigger", subtype: "URI" },
        { kind: "trigger", subtype: "JavaScript" },
        { kind: "action", subtype: "JavaScript" },
      ]),
    );
    await settled();
    expect([link.textContent, script.querySelector(".paper-notice")?.textContent?.trim()]).toEqual([
      "",
      "This file contains 1 script. Sanitise first?",
    ]);
  });
});
