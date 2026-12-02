// Sanitise document… in the desktop app (Paper G07): File ▸ Sanitise document… opens the dialog over
// what the engine's preview finds in hidden-everything.pdf; Everything removes it all as one step
// but the hidden content, which the engine can't remove (it has no content editing),
// and the report docks beside the page with what the scan after the removal found. Saved in place
// and opened again, the file holds only the hidden content, whose row says it can't be removed. The test edits a copy of the
// fixture, which the test process reads as it is on disk.
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { closeAll, fixture, focusWindow, menuClick, openAndWait } from "../app.ts";
import { workingCopies } from "../paths.ts";

const dir = join(workingCopies, "sanitise");

/** Opens Sanitise document… from the File menu and waits for what the file holds. */
async function openDialog(): Promise<ReturnType<typeof $>> {
  await focusWindow();
  await menuClick("cmd:security.sanitise");
  const dialog = $('[role="dialog"]');
  await dialog.waitForDisplayed({ timeoutMsg: "Sanitise document… didn't open" });
  await browser.waitUntil(async () => !(await dialog.getText()).includes("Looking through the file"), {
    timeout: 20_000,
    timeoutMsg: "the preview didn't answer",
  });
  return dialog;
}

describe("sanitise", () => {
  before(() => {
    mkdirSync(dir, { recursive: true });
  });

  beforeEach(async () => {
    await closeAll();
  });

  it("[cap G.08 desktop round-trip] [cap G.09 desktop round-trip] [cap G.10 desktop round-trip] removes what hidden-everything.pdf hides but its hidden content, reports it, saves in place, and once reopened says the hidden content left can't be removed", async () => {
    const path = join(dir, "hidden-everything.pdf");
    copyFileSync(fixture("fixtures", "sanitise", "hidden-everything.pdf"), path);
    await openAndWait(path);
    const dialog = await openDialog();
    await dialog.$("select").selectByAttribute("value", "everything");
    const remove = dialog.$("button*=Remove");
    // The button counts once the ticks' preview answers (150 ms after they rest, then the engine).
    await browser.waitUntil(
      async () => /^Remove \d+ items$/.test(await remove.getText()) && (await remove.isEnabled()),
      {
        timeout: 20_000,
        timeoutMsg: "the Remove button never counted the items",
      },
    );
    await remove.click();
    await dialog.waitForDisplayed({ reverse: true, timeout: 30_000 });
    const report = $("aside[aria-labelledby]");
    await report.waitForDisplayed({ timeoutMsg: "the report didn't dock" });
    const text = await report.getText();
    expect(text).toContain("Sanitise report");
    expect(text).toContain("A scan after removal found nothing left in the removed categories.");
    await focusWindow();
    await menuClick("cmd:file.save");
    await browser.waitUntil(async () => (await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)) === 0, {
      timeout: 20_000,
      timeoutMsg: "the sanitised file wasn't saved",
    });
    // The engine keeps hidden content (it has no content editing, for its installer's size).
    expect(readFileSync(path).toString("latin1")).not.toMatch(/SENTINEL-(?!HIDDEN)[A-Z]+-7f3a/);
    await closeAll();
    await openAndWait(path);
    const again = await openDialog();
    // The hidden content is still there: the dialog says it can't be removed, never that nothing is hidden.
    expect(readFileSync(path).toString("latin1")).toContain("SENTINEL-HIDDEN-7f3a");
    const words = await again.getText();
    expect(words).toContain("Hidden layers and off-page content");
    expect(words).toContain("Can’t be removed: this app can’t remove hidden content yet.");
    expect(words).not.toContain("Nothing hidden to remove");
  });
});
