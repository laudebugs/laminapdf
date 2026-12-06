// View ▸ Page layout in the desktop window: Two pages puts pages side by side, Single page shows one
// at a time and turns with Page Down, Continuous brings the column back. The menu ticks the choice,
// and preferences.json keeps it for the next start.

import { $, browser, expect } from "@wdio/globals";
import {
  closeEveryTab,
  fixture,
  focusWindow,
  invoke,
  menuClick,
  open,
  waitForMenus,
  waitForSharp,
  waitForSharpSince,
} from "../app.ts";

/** Five pages, so pairs and turns have somewhere to go. Its open action shows page 3 to fit. */
const FIVE_PAGES = fixture("fixtures", "golden", "examples", "organise_pages.pdf");

/** Page `index`'s shell's box, from the viewer's top-left. */
async function pageBox(index: number): Promise<{ x: number; y: number; width: number; height: number }> {
  const shell = $(`[data-page-index="${index}"]`);
  await shell.waitForExist({ timeoutMsg: `page ${index + 1} isn't mounted` });
  const [at, size, root] = await Promise.all([shell.getLocation(), shell.getSize(), $(".lamina-viewer").getLocation()]);
  return { x: at.x - root.x, y: at.y - root.y, width: size.width, height: size.height };
}

/** The scroll content's height in CSS px. */
async function contentHeight(): Promise<number> {
  return $(".lamina-viewer-content").getSize("height");
}

/** The page layout preferences.json holds. */
async function storedLayout(): Promise<unknown> {
  return ((await invoke("preferences")) as { pageLayout?: unknown }).pageLayout;
}

describe("View ▸ Page layout", () => {
  afterEach(async () => {
    await menuClick("cmd:view.page-layout=continuous");
    await closeEveryTab();
  });

  it("puts pages side by side, shows one at a time, and keeps the choice", async () => {
    // The file opens at page 3, its open action's page, so page 1 may never be drawn until the
    // scenario goes back to it.
    await waitForSharpSince(2, await open(FIVE_PAGES));
    await focusWindow();
    await menuClick("cmd:nav.first-page");
    await waitForSharp(0);
    await waitForMenus(
      /Continuous\s+✓\s+<cmd:view\.page-layout=continuous>/,
      "View ▸ Page layout didn't tick Continuous",
    );

    // Two pages: page 2 beside page 3, the first page alone above them.
    await menuClick("cmd:view.page-layout=two-up");
    await waitForMenus(/Two pages\s+✓\s+<cmd:view\.page-layout=two-up>/, "View ▸ Page layout didn't tick Two pages");
    await browser.waitUntil(async () => (await pageBox(2)).x > (await pageBox(1)).x + (await pageBox(1)).width, {
      timeoutMsg: "page 3 isn't beside page 2",
    });
    const [left, right] = [await pageBox(1), await pageBox(2)];
    expect(Math.abs(left.y + left.height / 2 - (right.y + right.height / 2))).toBeLessThan(2);
    expect(await storedLayout()).toBe("two-up");

    // Single page: the scroll area holds one page, and Page Down at its end turns to the next.
    await menuClick("cmd:view.page-layout=single");
    await waitForMenus(
      /Single page\s+✓\s+<cmd:view\.page-layout=single>/,
      "View ▸ Page layout didn't tick Single page",
    );
    await browser.waitUntil(async () => (await contentHeight()) < (await pageBox(0)).height * 1.5, {
      timeoutMsg: "the scroll area holds more than the page shown",
    });
    await $(".lamina-viewer").click();
    await browser.execute(() => {
      const root = globalThis.document.querySelector(".lamina-viewer");
      if (root !== null) root.scrollTop = root.scrollHeight;
    });
    await browser.keys("PageDown");
    await browser.waitUntil(
      async () => {
        const second = await pageBox(1);
        return second.y >= 0 && second.y < 200;
      },
      { timeoutMsg: "Page Down at the page's end didn't turn to page 2" },
    );
    expect(await storedLayout()).toBe("single");

    await menuClick("cmd:view.page-layout=continuous");
    await browser.waitUntil(async () => (await pageBox(1)).y > (await pageBox(0)).y + (await pageBox(0)).height, {
      timeoutMsg: "Continuous didn't bring the column back",
    });
  });
});
