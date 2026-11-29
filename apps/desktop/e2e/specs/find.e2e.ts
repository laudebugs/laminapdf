// Find in the document (D9c): Edit ▸ Find, Find Next and Find Previous are available with a
// document open and not without; Cmd+F or Ctrl+F opens the find bar; typing a word highlights its
// matches with "n of m"; Enter and Shift+Enter step through them, scrolling to each; Escape closes
// the bar and clears the highlights; another tab closes it; a file with no text says so. The
// engine reads each page's text and the viewer's own matcher searches it, so this runs the whole
// path in the built app on each OS.
import { platform } from "node:process";
import { $, $$, browser, expect } from "@wdio/globals";
import { Key } from "webdriverio";
import { closeAll, fixture, focusWindow, menuClick, menuSnapshot, openAndWait, view, waitForMenus } from "../app.ts";

const MOD = platform === "darwin" ? Key.Command : Key.Ctrl;
const example = (name: string) => fixture("fixtures", "golden", "examples", name);
/** The report's cover lists "Printing" once; its section runs over pages 7 and 8. */
const report = example("flowing_report.pdf");
const WORD = "printing";

const bar = () => $("search.paper-find-bar");
const field = () => $(".paper-find-input");
const count = () => $(".paper-find-count");
/** How many matches are highlighted on the pages shown. */
const highlighted = async () => await $$(".lamina-find-match").length;
const bars = async () => await $$("search.paper-find-bar").length;

/** The menu line of command `id` is there and not disabled. */
const enabled = (id: string) => new RegExp(`^(?!.*\\(disabled\\)).*<cmd:${id.replace(".", "\\.")}>`, "m");

/** Waits for the count to read "`current` of m", and returns m. */
async function waitForCount(current: number): Promise<number> {
  let total = 0;
  await browser.waitUntil(
    async () => {
      const match = /^(\d+) of (\d+)$/.exec(await count().getText());
      if (match === null || Number(match[1]) !== current) return false;
      total = Number(match[2]);
      return true;
    },
    { timeoutMsg: `the count never read "${current} of m"` },
  );
  return total;
}

/** Opens the bar through Edit ▸ Find, and types `text` in it. */
async function search(text: string): Promise<void> {
  await menuClick("cmd:find.open");
  await bar().waitForDisplayed({ timeoutMsg: "Edit ▸ Find didn't open the find bar" });
  await field().setValue(text);
}

describe("find in the document", () => {
  beforeEach(async () => {
    await closeAll();
  });

  it("should offer Find, Find Next and Find Previous with a document open, and not without one", async () => {
    await focusWindow();
    const none = await waitForMenus(/Print… \[\w+\+P\] \(disabled\)/, "Print isn't disabled");
    for (const id of ["find.open", "find.next", "find.previous"]) expect(none).not.toMatch(enabled(id));
    await openAndWait(report);
    await focusWindow();
    await waitForMenus(enabled("find.open"), "Find isn't enabled with a document open");
    const menus = await menuSnapshot();
    for (const id of ["find.next", "find.previous"]) expect(menus).toMatch(enabled(id));
  });

  it("should highlight a word with its count, step through the matches scrolling to each, and clear on Escape", async () => {
    await openAndWait(report);
    await focusWindow();
    await search(WORD);
    const total = await waitForCount(1);
    expect(total).toBeGreaterThan(2);
    await browser.waitUntil(async () => (await highlighted()) > 0, { timeoutMsg: "no match was highlighted" });
    const first = (await view()).currentPage;

    // The cover has one match, so the second is on the section's page, further on.
    await browser.keys("Enter");
    await waitForCount(2);
    await browser.waitUntil(async () => (await view()).currentPage > first, {
      timeoutMsg: "Enter didn't scroll to the next match",
    });
    await browser.keys([Key.Shift, "Enter"]);
    await waitForCount(1);
    await browser.waitUntil(async () => (await view()).currentPage === first, {
      timeoutMsg: "Shift+Enter didn't go back to the first match",
    });

    await browser.keys("Escape");
    await bar().waitForExist({ reverse: true, timeoutMsg: "Escape didn't close the find bar" });
    await browser.waitUntil(async () => (await highlighted()) === 0, {
      timeoutMsg: "closing find left the highlights",
    });
  });

  it("should open with Cmd+F or Ctrl+F, and take the shortcut again without a second bar", async () => {
    await openAndWait(report);
    await focusWindow();
    // Past EchoRegistry's window after a menu click, so the shortcut isn't taken for an echo of it.
    await browser.pause(400);
    await browser.keys([MOD, "f"]);
    await bar().waitForDisplayed({ timeoutMsg: "the shortcut didn't open the find bar" });
    await field().setValue(WORD);
    await waitForCount(1);
    await browser.pause(400);
    await browser.keys([MOD, "f"]);
    expect(await bars()).toBe(1);
  });
});

describe("find across tabs and files", () => {
  beforeEach(async () => {
    await closeAll();
  });

  it("should close the bar when another tab shows", async () => {
    await openAndWait(report);
    await focusWindow();
    await search(WORD);
    await waitForCount(1);
    await openAndWait(example("hello.pdf"));
    await bar().waitForExist({ reverse: true, timeoutMsg: "another tab left the find bar open" });
  });

  it("should say a file with no text has none, not that nothing matched", async () => {
    await openAndWait(fixture("fixtures", "golden", "images.pdf"));
    await focusWindow();
    await search("a");
    await expect($(".paper-find-note")).toHaveText(expect.stringContaining("no text to search"), {
      wait: 15_000,
    });
  });
});
