// Edit mode in the desktop window, shared by the scenarios that edit a file's content and its page
// marks: switching to Edit, choosing from Page marks, saving in place, and reading the saved file
// back with pdf.js.

import { readFileSync } from "node:fs";
import { $, browser } from "@wdio/globals";
import { getDocument, OPS } from "pdfjs-dist/legacy/build/pdf.mjs";
import { closeEveryTab, focusWindow, menuClick, open, paintsSince } from "./app.ts";

export const TOOLBAR = '[role="toolbar"][aria-label="Edit tools"]';

/** What pdf.js reads of page `number` of `path`: its text, how many paths it fills or strokes, and how many pictures it paints. */
export async function readByPdfJs(path: string, number = 1): Promise<{ text: string; paths: number; images: number }> {
  const task = getDocument({ data: new Uint8Array(readFileSync(path)), verbosity: 0 });
  const doc = await task.promise;
  try {
    const page = await doc.getPage(number);
    const items = (await page.getTextContent()).items as { str?: string }[];
    const ops = (await page.getOperatorList()).fnArray;
    return {
      text: items.map((i) => i.str ?? "").join(" "),
      paths: ops.filter((op) => op === OPS.constructPath).length,
      images: ops.filter((op) => op === OPS.paintImageXObject).length,
    };
  } finally {
    await task.destroy();
  }
}

/**
 * Opens `path`, brings its window to the front and switches to Edit, waiting for its toolbar. A
 * window in the back gets no focus or blur events under WebKitGTK, and Edit mode's fields need them.
 */
export async function edit(path: string): Promise<void> {
  await openAndDraw(path);
  await toEdit();
}

/**
 * Opens `path` and waits until a page is drawn sharp. The reader goes back to the page last read in
 * a file of that name, so it needn't be page 1.
 */
async function openAndDraw(path: string): Promise<void> {
  const since = await open(path);
  await browser.waitUntil(async () => (await paintsSince(since)).some((paint) => paint.state === "sharp"), {
    timeout: 15_000,
    timeoutMsg: `${path} wasn't drawn when it opened`,
  });
}

/** Brings the window to the front and switches to Edit, waiting for its toolbar. */
async function toEdit(): Promise<void> {
  await focusWindow();
  await $("aria/Edit").click();
  await $(TOOLBAR).waitForDisplayed({ timeoutMsg: "Edit mode's toolbar didn't show" });
}

/** Closes `path`, opens it again from the disk and switches to Edit: what was saved, read back by the engine. */
export async function reopen(path: string): Promise<void> {
  await closeEveryTab();
  await edit(path);
}

/** Waits until `count` edits are unsaved. */
export async function waitUnsaved(count: number, why: string): Promise<void> {
  await browser.waitUntil(async () => (await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)) === count, {
    timeoutMsg: `${why}: not ${count} unsaved`,
  });
}

/** Opens the Page marks menu and chooses `item`. */
export async function pageMarks(item: string): Promise<void> {
  await $(TOOLBAR).$("aria/Page marks").click();
  const entry = $(`//*[@role="menuitem"][normalize-space(.)=${JSON.stringify(item)}]`);
  await entry.waitForDisplayed({ timeoutMsg: `no ${item} in Page marks` });
  await entry.click();
}

/** The open dialog headed `name`. */
export async function dialog(name: string) {
  const found = $(`//*[@role="dialog"][.//*[self::h1 or self::h2][normalize-space(.)=${JSON.stringify(name)}]]`);
  await found.waitForDisplayed({ timeoutMsg: `the ${name} dialog didn't open` });
  return found;
}

/** Saves in place and waits until nothing is unsaved. */
export async function save(file: string): Promise<void> {
  await menuClick("cmd:file.save");
  await browser.waitUntil(async () => (await browser.getTitle()) === `${file} — Lamina PDF`, {
    timeout: 15_000,
    timeoutMsg: `${file} wasn't saved`,
  });
}
