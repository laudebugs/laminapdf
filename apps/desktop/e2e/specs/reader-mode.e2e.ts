// Reader mode (D9e): Tools ▸ Reader mode is available with a document open and not without; it
// swaps the page view for the reading column of the document's reflow, which the engine reads,
// ticks the menu item and says where the column comes from in the status bar; choosing it again
// leaves. The R key enters too, with focus in the page view. A larger text size stays for the
// next time until Reset. An untagged file reads approximately, and a block's View original
// page leaves at its place. This runs the engine's read, the shared column and the menus in the
// built app on each OS.
import { $, browser, expect } from "@wdio/globals";
import { closeAll, fixture, focusWindow, menuClick, openAndWait, waitForMenus, withText } from "../app.ts";

const tagged = fixture("fixtures", "golden", "tagged-report.pdf");
const untagged = fixture("fixtures", "reading-order", "two-columns-reversed.pdf");

/** The reading column, or its empty state, while reader mode is on. */
const column = () => $('section[aria-label="Reader mode"]');

/** The menu line of Reader mode is there and not disabled. */
const enabled = /^(?!.*\(disabled\)).*<cmd:view\.reader-mode>/m;
/** The menu line of Reader mode is ticked. */
const ticked = /✓ {2}<cmd:view\.reader-mode>/;

/** The column's text size, as the page computes it. */
async function size(): Promise<string> {
  return (await column().$("article").getCSSProperty("font-size")).value ?? "";
}

/** Waits for reader mode's column to show its text. */
async function waitForColumn(text: string): Promise<void> {
  await column().waitForDisplayed({ timeoutMsg: "reader mode's column never showed" });
  await column()
    .$(`//*[contains(text(), ${JSON.stringify(text)})]`)
    .waitForDisplayed({
      timeoutMsg: `the column never showed "${text}"`,
    });
}

describe("reader mode", () => {
  beforeEach(async () => {
    await closeAll();
  });

  it("should offer Reader mode with a document open, and not without one", async () => {
    await focusWindow();
    const none = await waitForMenus(/<cmd:view\.reader-mode>/, "Reader mode isn't in the menus");
    expect(none).not.toMatch(enabled);
    await openAndWait(tagged);
    await focusWindow();
    await waitForMenus(enabled, "Reader mode isn't enabled with a document open");
  });

  it("should show the tagged file's column from its tags, tick the menu item, and leave on choosing it again", async () => {
    await openAndWait(tagged);
    await focusWindow();
    await menuClick("cmd:view.reader-mode");
    await waitForColumn("Notes");
    await withText("Reader mode · from tags").waitForDisplayed({ timeoutMsg: "the status bar didn't say where from" });
    await waitForMenus(ticked, "Reader mode isn't ticked while on");
    await menuClick("cmd:view.reader-mode");
    await column().waitForDisplayed({ reverse: true, timeoutMsg: "choosing Reader mode again didn't leave it" });
    await waitForMenus(/^(?!.*✓).*<cmd:view\.reader-mode>/m, "Reader mode stayed ticked");
  });

  it("should enter on the R key with focus in the page view", async () => {
    await openAndWait(tagged);
    await focusWindow();
    // Where the skip link puts focus: the viewer's scroller, in the canvas whose keys R is one of.
    const scroller = await $('.paper-reader-canvas [tabindex="0"]');
    await browser.execute((element: { focus(): void }) => element.focus(), scroller);
    await browser.keys("r");
    await waitForColumn("Notes");
  });
});

describe("reader mode's settings and its approximate column", () => {
  beforeEach(async () => {
    await closeAll();
  });

  it("should keep a larger text size for the next time, until Reset", async () => {
    await openAndWait(tagged);
    await focusWindow();
    await menuClick("cmd:view.reader-mode");
    await waitForColumn("Notes");
    const before = await size();
    await $('button[aria-label="Reader settings"]').click();
    await $('button[aria-label="Larger text"]').click();
    await browser.waitUntil(async () => (await size()) !== before, {
      timeoutMsg: "Larger text didn't change the column",
    });
    const larger = await size();
    // The settings are kept for every document: leaving and entering again keeps the size.
    await menuClick("cmd:view.reader-mode");
    await column().waitForDisplayed({ reverse: true });
    await menuClick("cmd:view.reader-mode");
    await waitForColumn("Notes");
    expect(await size()).toBe(larger);
    // Leaving closed the settings panel.
    await $('button[aria-label="Reader settings"]').click();
    await $("button*=Reset to defaults").click();
    await browser.waitUntil(async () => (await size()) === before, { timeoutMsg: "Reset didn't restore the size" });
  });

  it("should read an untagged file approximately and leave at a block's place on its page", async () => {
    await openAndWait(untagged);
    await focusWindow();
    await menuClick("cmd:view.reader-mode");
    await column().waitForDisplayed({ timeoutMsg: "reader mode's column never showed" });
    await withText("Reader mode · approximate").waitForDisplayed({
      timeoutMsg: "the status bar didn't say approximate",
    });
    const block = column().$("[data-block]");
    await block.moveTo();
    await block.$('button[aria-label^="View original page"]').click();
    await column().waitForDisplayed({ reverse: true, timeoutMsg: "View original page didn't leave reader mode" });
    await $(".paper-reader-origin").waitForExist({ timeoutMsg: "the block wasn't outlined on its page" });
  });
});
