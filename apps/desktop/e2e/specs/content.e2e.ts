// Edit mode in the desktop window (E6j), as a person uses it: text typed into a box drawn on the
// page, a rectangle drawn, and a watermark added from Page marks, each one unsaved step; saved in
// place and read back from the file by pdf.js. Opened again, Manage page marks finds the watermark,
// which reads the page marks through the engine process.
import { copyFileSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { getDocument, OPS } from "pdfjs-dist/legacy/build/pdf.mjs";
import { Key } from "webdriverio";
import { closeEveryTab, fixture, menuClick, openAndWait } from "../app.ts";
import { workingCopies } from "../paths.ts";

const dir = join(workingCopies, "content");
const PAGE = '.lamina-page[data-page-index="0"]';
const TOOLBAR = '[role="toolbar"][aria-label="Edit tools"]';

/** A fresh copy of hello.pdf, to edit and save. */
function copyOfHello(name: string): string {
  const path = join(dir, name);
  copyFileSync(fixture("fixtures", "golden", "examples", "hello.pdf"), path);
  return path;
}

/** What pdf.js reads of page 1 of `path`: its text, and how many paths it fills or strokes. */
async function readByPdfJs(path: string): Promise<{ text: string; paths: number }> {
  const task = getDocument({ data: new Uint8Array(readFileSync(path)), verbosity: 0 });
  const doc = await task.promise;
  try {
    const page = await doc.getPage(1);
    const items = (await page.getTextContent()).items as { str?: string }[];
    const ops = (await page.getOperatorList()).fnArray;
    return {
      text: items.map((i) => i.str ?? "").join(" "),
      paths: ops.filter((op) => op === OPS.constructPath).length,
    };
  } finally {
    await task.destroy();
  }
}

/** Opens `path` and switches to Edit, waiting for its toolbar. */
async function edit(path: string): Promise<void> {
  await openAndWait(path);
  await $("aria/Edit").click();
  await $(TOOLBAR).waitForDisplayed({ timeoutMsg: "Edit mode's toolbar didn't show" });
}

/** The viewport position of (`x`, `y`) points from page 1's top-left (hello.pdf is US Letter). */
async function at(x: number, y: number): Promise<{ x: number; y: number }> {
  const box = await browser.execute((selector) => {
    const found = globalThis.document.querySelector(selector)?.getBoundingClientRect();
    return found === undefined ? undefined : { x: found.left, y: found.top, width: found.width };
  }, PAGE);
  if (box === undefined) throw new Error("page 1 isn't shown");
  const scale = box.width / 612;
  return { x: Math.round(box.x + x * scale), y: Math.round(box.y + y * scale) };
}

/** A press at `from` and a release at `to`, in page points, with the mouse. */
async function drag(from: [number, number], to: [number, number]): Promise<void> {
  const a = await at(...from);
  const b = await at(...to);
  await browser
    .action("pointer", { parameters: { pointerType: "mouse" } })
    .move({ origin: "viewport", ...a })
    .down({ button: 0 })
    .move({ origin: "viewport", x: Math.round((a.x + b.x) / 2), y: Math.round((a.y + b.y) / 2) })
    .move({ origin: "viewport", ...b })
    .up({ button: 0 })
    .perform();
}

/** Waits until `count` edits are unsaved. */
async function waitUnsaved(count: number, why: string): Promise<void> {
  await browser.waitUntil(async () => (await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)) === count, {
    timeoutMsg: `${why}: not ${count} unsaved`,
  });
}

/**
 * Waits for the inspector to name the selected object `heading`. One selector, since a chained
 * `$` doesn't wait for the panel it starts from.
 */
async function inspecting(heading: string): Promise<void> {
  await $(
    `//*[contains(@class, "paper-inspector")]//h2[normalize-space(.)=${JSON.stringify(heading)}]`,
  ).waitForDisplayed({
    timeoutMsg: `the inspector didn't show a ${heading}`,
  });
}

/** Opens the Page marks menu and chooses `item`. */
async function pageMarks(item: string): Promise<void> {
  await $(TOOLBAR).$("aria/Page marks").click();
  const entry = $(`//*[@role="menuitem"][normalize-space(.)=${JSON.stringify(item)}]`);
  await entry.waitForDisplayed({ timeoutMsg: `no ${item} in Page marks` });
  await entry.click();
}

/** The open dialog headed `name`. */
async function dialog(name: string) {
  const found = $(`//*[@role="dialog"][.//*[self::h1 or self::h2][normalize-space(.)=${JSON.stringify(name)}]]`);
  await found.waitForDisplayed({ timeoutMsg: `the ${name} dialog didn't open` });
  return found;
}

/** Saves in place and waits until nothing is unsaved. */
async function save(file: string): Promise<void> {
  await menuClick("cmd:file.save");
  await browser.waitUntil(async () => (await browser.getTitle()) === `${file} — Lamina PDF`, {
    timeout: 15_000,
    timeoutMsg: `${file} wasn't saved`,
  });
}

describe("Edit mode", () => {
  before(() => {
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
  });
  afterEach(closeEveryTab);

  it("types text into a box drawn on the page, and saves it", async () => {
    const path = copyOfHello("text.pdf");
    await edit(path);
    await $(TOOLBAR).$("aria/Add text").click();
    await drag([72, 200], [330, 200]);
    const box = $("aria/New text box on page 1, edit text");
    await box.waitForDisplayed({ timeoutMsg: "no box to type into" });
    await browser.keys("Reviewed on the desktop");
    await browser.keys(Key.Escape);
    await waitUnsaved(1, "the text box");
    await inspecting("Text box");

    await save("text.pdf");
    expect((await readByPdfJs(path)).text).toContain("Reviewed on the desktop");
  });

  it("draws a rectangle, and saves it", async () => {
    const path = copyOfHello("shape.pdf");
    const before = (await readByPdfJs(path)).paths;
    await edit(path);
    await $(TOOLBAR).$("aria/Choose shape").click();
    const rectangle = $('//*[@role="menuitemradio"][contains(normalize-space(.), "Rectangle")]');
    await rectangle.waitForDisplayed({ timeoutMsg: "no Rectangle in Choose shape" });
    await rectangle.click();
    // The menu's closing covers the page for a moment: the press waits until it has gone.
    await rectangle.waitForExist({ reverse: true, timeoutMsg: "Choose shape's menu stayed open" });
    await drag([100, 120], [220, 170]);
    await inspecting("Rectangle");
    await waitUnsaved(1, "the rectangle");

    await save("shape.pdf");
    expect((await readByPdfJs(path)).paths).toBeGreaterThan(before);
  });

  it("adds a watermark from Page marks, saves it, and finds it again in Manage page marks", async () => {
    const path = copyOfHello("watermark.pdf");
    await edit(path);
    await pageMarks("Watermark…");
    const add = await dialog("Page marks");
    // The field labelled Text, not the radio button of the same name that chooses words over a picture.
    await add.$('.//input[not(@type="radio") and not(@type="checkbox")]').setValue("DRAFT");
    const button = add.$("button=Add watermark");
    await browser.waitUntil(() => button.isEnabled(), { timeoutMsg: "Add watermark stayed off" });
    await button.click();
    await waitUnsaved(1, "the watermark");

    await save("watermark.pdf");
    expect((await readByPdfJs(path)).text).toContain("DRAFT");

    // The engine reads the saved file's marks: Manage page marks lists the watermark.
    await pageMarks("Manage page marks…");
    const manage = await dialog("Manage page marks");
    await manage.$("aria/Remove Watermark: DRAFT").waitForDisplayed({ timeoutMsg: "the watermark isn't listed" });
    await browser.keys(Key.Escape);
  });
});
