import { useSyncExternalStore } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import {
  SanitiseDialog,
  SanitiseFlow,
  type SanitiseReportData,
  SanitiseReportPanel,
  type SanitiseState,
} from "../../src/editing.ts";
import { Button, Dialog, ToastQueue, ToastRegion } from "../../src/index.ts";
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

/** A flow over a stand-in host that finds a little in every category. */
function flowWithEverything(): SanitiseFlow {
  const some = preview([{ kind: "info" }]);
  const found: SanitiseReportData = {
    ...some,
    annotations: [{ kind: "annotation", object: 10, index: 0, subtype: "Text" }],
    attachments: [{ kind: "embedded-file", object: 21 }],
    activeContent: [{ kind: "trigger", object: 30, subtype: "JavaScript", trigger: "OpenAction" }],
    hiddenContent: [{ kind: "optional-content-group", object: 70 }],
    history: [{ kind: "revision", index: 0 }],
  };
  return new SanitiseFlow({
    preview: () => Promise.resolve(found),
    signatures: () => Promise.resolve(0),
    apply: () => Promise.resolve(found),
    removed: noop,
  });
}

/** The dialog over `flow`, redrawn as it changes. */
function Connected({ flow }: { readonly flow: SanitiseFlow }) {
  const state = useSyncExternalStore(flow.subscribe.bind(flow), () => flow.getState());
  return (
    <SanitiseDialog
      state={state}
      fileName="file.pdf"
      onPreset={(preset) => flow.choosePreset(preset)}
      onTick={(category, on) => flow.tick(category, on)}
      onRemove={noop}
      onClose={noop}
    />
  );
}

describe("the Sanitise dialog's checkboxes", () => {
  const NAMES = [
    "Document information and metadata",
    "Comments and markup",
    "Attachments",
    "Scripts and actions",
    "Hidden layers and off-page content",
  ];

  /** The checkbox named `name` in the open dialog. */
  const box = (name: string) => page.getByRole("dialog").getByRole("checkbox", { name, exact: true });

  /** Clicks category `name` as a person does: on its words, which its label holds. */
  const press = (name: string) => page.getByRole("dialog").getByText(name, { exact: true }).click();

  it("toggles each category with a real click, and the preset follows", async () => {
    const flow = flowWithEverything();
    renderIn(<Connected flow={flow} />);
    await flow.open();
    await settled();
    for (const name of NAMES) {
      const before = (box(name).element() as HTMLInputElement).checked;
      await press(name);
      await expect.poll(() => (box(name).element() as HTMLInputElement).checked).toBe(!before);
      // Ticking the comments makes Everything; any other change, Custom.
      expect(flow.getState().preset).toBe(name === "Comments and markup" ? "everything" : "custom");
      await press(name);
      await expect.poll(() => (box(name).element() as HTMLInputElement).checked).toBe(before);
      expect(flow.getState().preset).toBe("sharing");
    }
    // Every category ticked is the Everything preset.
    for (const name of NAMES) if (!(box(name).element() as HTMLInputElement).checked) await press(name);
    expect(flow.getState().preset).toBe("everything");
  });

  it("brings each category into view from the keyboard as the dialog scrolls, and Space toggles it", async () => {
    // A short window, so the dialog's content scrolls.
    await page.viewport(1280, 420);
    const flow = flowWithEverything();
    renderIn(<Connected flow={flow} />);
    await flow.open();
    await settled();
    for (const name of NAMES) {
      const input = box(name).element() as HTMLInputElement;
      // Tab until the category has focus, as a person does.
      for (let i = 0; i < 20 && document.activeElement !== input; i++) await userEvent.tab();
      const row = input.closest("label")?.getBoundingClientRect();
      const before = input.checked;
      await userEvent.keyboard(" ");
      await expect.poll(() => input.checked).toBe(!before);
      expect([name, row !== undefined && row.top >= 0 && row.bottom <= window.innerHeight]).toEqual([name, true]);
    }
    await page.viewport(1280, 800);
  });

  it("toggles a category from the keyboard with Space", async () => {
    const flow = flowWithEverything();
    renderIn(<Connected flow={flow} />);
    await flow.open();
    await settled();
    const input = box("Attachments").element() as HTMLInputElement;
    input.focus();
    await userEvent.keyboard(" ");
    await expect.poll(() => input.checked).toBe(false);
    expect([flow.getState().selection.has("attachments"), flow.getState().preset]).toEqual([false, "custom"]);
  });
});

describe("a toast over an open dialog", () => {
  for (const [layout, width, height] of [
    ["a desktop window", 1280, 800],
    ["a phone's sheet", 390, 844],
  ] as const) {
    it(`leaves the dialog's buttons clickable, however tall the dialog, in ${layout}`, async () => {
      await page.viewport(width, height);
      const queue = new ToastQueue();
      const pressed = vi.fn();
      renderIn(
        <>
          <Dialog
            isOpen
            onOpenChange={noop}
            title="Export"
            closeLabel="Close"
            actions={
              <>
                <Button onPress={noop}>Cancel</Button>
                <Button variant="primary" onPress={pressed}>
                  Export text
                </Button>
              </>
            }
          >
            <div style={{ blockSize: "3000px" }}>A form taller than the window</div>
          </Dialog>
          <ToastRegion queue={queue} aria-label="Notifications" />
        </>,
      );
      queue.add({
        message: "An update is ready",
        action: { label: "Reload", onPress: noop },
        timeout: Number.POSITIVE_INFINITY,
      });
      await settled();
      const go = page.getByRole("button", { name: "Export text" }).element() as HTMLElement;
      const rect = go.getBoundingClientRect();
      const hit = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
      // The button ends above the toasts, wherever the toast is across the window.
      const toasts = document.querySelector(".paper-toast-list")?.getBoundingClientRect();
      expect([go.contains(hit), rect.bottom <= (toasts?.top ?? 0)]).toEqual([true, true]);
      await page.getByRole("button", { name: "Export text" }).click();
      expect(pressed).toHaveBeenCalledOnce();
      await page.viewport(1280, 800);
    });
  }
});
