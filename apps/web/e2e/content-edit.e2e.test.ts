// Edit mode's tools for adding content (Paper A01, A02), in this run's browser, with the real mouse
// and keyboard: text typed into a box on the page (with a symbol from the picker), a picture from the
// file picker, and a rectangle, an ellipse, a line and a polygon drawn; each selected, moved, nudged,
// resized, turned and faded, then saved and read back by pdf.js, and opened again in the reader,
// where each is found and selectable. axe finds no serious violation in the inspector or the picker.

import { readFileSync, writeFileSync } from "node:fs";
import { deflateSync } from "node:zlib";
import { getDocument, OPS } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, heldStill, load, pressUntil, serious, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const TEXT = new URL("../../../fixtures/reading-order/two-columns-ordered.pdf", import.meta.url);
const PAGE = '.lamina-page[data-page-index="0"]';
/** Page 1's width in points. */
const WIDTH = 595.275591;

/** A `width` by `height` PNG of one colour: a logo to place. */
function png(width: number, height: number): Buffer {
  const crc = (bytes: Buffer): number => {
    let c = 0xffffffff;
    for (const b of bytes) {
      c ^= b;
      for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
    }
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type: string, data: Buffer): Buffer => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc(body), body.length + 4);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(width * 3, 0x55)]);
  const raw = Buffer.concat(Array.from({ length: height }, () => row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** The reader with `file` open in Edit mode, no file pickers of the browser's own. */
async function edit(file: URL | string, options: { serviceWorkers?: "block" } = {}): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    {
      script: () => {
        Reflect.deleteProperty(window, "showOpenFilePicker");
        Reflect.deleteProperty(window, "showSaveFilePicker");
      },
    } as never,
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1600 }, bypassCSP: true, ...options },
  );
  const { page } = watched;
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(typeof file === "string" ? file : file.pathname);
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await toolbar(page).waitFor();
  return watched;
}

const toolbar = (page: Page) => page.getByRole("toolbar", { name: "Edit tools" });
const inspectorOf = (page: Page) => page.getByRole("complementary", { name: "Added content" });

/** The viewport position of (`x`, `y`) points from page 1's top-left. */
async function at(page: Page, x: number, y: number): Promise<{ x: number; y: number }> {
  const box = await page.locator(PAGE).boundingBox();
  if (box === null) throw new Error("page 1 isn't shown");
  const scale = box.width / WIDTH;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** A click on page 1 at (`x`, `y`) points. */
async function click(page: Page, x: number, y: number): Promise<void> {
  const point = await at(page, x, y);
  await page.mouse.move(point.x, point.y, { steps: 3 });
  await page.mouse.click(point.x, point.y);
}

/** A drag on page 1 from (`x0`, `y0`) to (`x1`, `y1`) points. */
async function drag(page: Page, [x0, y0]: [number, number], [x1, y1]: [number, number]): Promise<void> {
  const from = await at(page, x0, y0);
  const to = await at(page, x1, y1);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move((from.x + to.x) / 2, (from.y + to.y) / 2, { steps: 4 });
  await page.mouse.move(to.x, to.y, { steps: 4 });
  await page.mouse.up();
}

/** The count of unsaved changes the top bar says, once it says `count`. */
async function changes(page: Page, count: number): Promise<void> {
  const text = count === 1 ? "1 unsaved change" : `${count} unsaved changes`;
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toBe(text);
}

/**
 * The east handle's box once it has stopped moving: a new selection places its handles after the
 * inspector shows, and a press on a handle that is still moving lands beside it.
 */
async function settledGrip(page: Page): Promise<{ x: number; y: number; width: number; height: number }> {
  const handle = page.locator('[data-content-handle="e"]:not([hidden])').first();
  const frames = () =>
    page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  // Shown first: two reads of no handle at all would look held still.
  await handle.waitFor();
  await heldStill(async () => {
    await frames();
    return handle.boundingBox();
  });
  const box = await handle.boundingBox();
  if (box === null) throw new Error("no east handle");
  return box;
}

/** Clicks inside an object until the inspector names it: a reopened page answers once its content is read. */
async function selectByClick(page: Page, [x, y]: [number, number], heading: string): Promise<void> {
  await pressUntil(() => click(page, x, y), inspectorOf(page).getByRole("heading", { name: heading }));
}

/** Saves (a download) and returns the file. */
async function save(page: Page): Promise<Uint8Array> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "Download", exact: true }).click();
  return new Uint8Array(readFileSync(await (await download).path()));
}

/** What pdf.js reads of page 1 of `bytes`: its text, and the count of pictures and paths it draws. */
async function read(bytes: Uint8Array) {
  // pdf.js takes the buffer it is given, so it reads a copy: the bytes are opened in the reader after.
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const page = await doc.getPage(1);
    const text = (await page.getTextContent()).items.map((i) => ("str" in i ? i.str : "")).join("");
    const ops = (await page.getOperatorList()).fnArray;
    const count = (op: number) => ops.filter((o) => o === op).length;
    return {
      text,
      images: count(OPS.paintImageXObject),
      paths: count(OPS.constructPath),
    };
  } finally {
    await task.destroy();
  }
}

/** The reader with the saved `bytes` open in Edit mode, to find what was added again. */
function reopen(bytes: Uint8Array): Promise<Watched> {
  const path = `${process.env.TMPDIR ?? "/tmp"}/content-edit-${Date.now()}-${Math.random().toString(36).slice(2)}.pdf`;
  writeFileSync(path, bytes);
  return edit(path);
}

/** The inspector's X, Y, W and H fields as numbers. */
async function geometry(page: Page): Promise<{ x: number; y: number; w: number; h: number }> {
  const field = async (name: string) =>
    Number(await inspectorOf(page).getByRole("textbox", { name, exact: true }).inputValue());
  return { x: await field("X"), y: await field("Y"), w: await field("W"), h: await field("H") };
}

/** Opens Insert symbol… from the inspector, picks the symbol named `name` and closes it. */
async function symbol(page: Page, name: string): Promise<void> {
  await inspectorOf(page).getByRole("button", { name: "Insert symbol…" }).click();
  const dialog = page.getByRole("dialog", { name: "Insert symbol" });
  await dialog.getByRole("textbox", { name: "Search symbols" }).fill(name);
  expect(await serious(page)).toEqual([]);
  await dialog.getByRole("button", { name, exact: true }).click();
  await dialog.getByRole("button", { name: "Done", exact: true }).click();
  await dialog.waitFor({ state: "hidden" });
}

describe(`Edit mode's content tools in ${BROWSER}`, () => {
  beforeAll(async () => {
    browser = await launch();
  });

  afterAll(async () => {
    await browser?.close();
  });

  it("[cap A.01 web round-trip] [cap A.12 web round-trip] types text into a box and a symbol from the picker, saves it, and finds it again", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    // The row starts with what has changed: nothing yet, so Review edits is off.
    const summary = toolbar(page).locator(".paper-content-edits-text");
    const review = toolbar(page).getByRole("button", { name: "Review edits" });
    expect(await summary.textContent()).toBe("No edits yet");
    expect(await review.isDisabled()).toBe(true);
    await toolbar(page).getByRole("button", { name: "Add text", exact: true }).click();
    await drag(page, [72, 60], [330, 60]);
    const box = page.getByRole("textbox", { name: "New text box on page 1, edit text" });
    await box.waitFor();
    await box.pressSequentially("Reviewed ");
    // Inside a box being typed, the top bar says nothing is unsaved yet.
    expect(await page.locator(".paper-top-bar-save-state").textContent()).not.toMatch(/unsaved change/);
    await symbol(page, "right arrow");
    await box.pressSequentially(" done");
    expect(await serious(page)).toEqual([]);
    await box.press("Escape");
    await changes(page, 1);
    // The box is an object now: selected, with its inspector.
    const inspector = inspectorOf(page);
    await inspector.getByRole("heading", { name: "Text box" }).waitFor();
    expect(await serious(page)).toEqual([]);
    // The summary names the edit and its page, and Review edits opens the history.
    expect(await summary.textContent()).toBe("1 edit on page 1");
    await review.click();
    await page.getByRole("heading", { name: "History" }).waitFor();

    const bytes = await save(page);
    expect((await read(bytes)).text).toContain("Reviewed → done");

    // Opened again, it is found where it was: a click selects it and the inspector names it.
    const again = await reopen(bytes);
    await click(again.page, 80, 65);
    await inspectorOf(again.page).getByRole("heading", { name: "Text box" }).waitFor();
    await clean(again);
    await clean(watched);
  });

  it("[cap B.01 web write] [cap B.04 web round-trip] [cap B.09 web round-trip] places a picture from the picker, then drags, nudges, turns, resizes, crops, fades and deletes it", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    const chooser = started(page.waitForEvent("filechooser"));
    await toolbar(page).getByRole("button", { name: "Image", exact: true }).click();
    await (await chooser).setFiles({ name: "northwind-logo.png", mimeType: "image/png", buffer: png(192, 64) });
    await changes(page, 1);
    const inspector = inspectorOf(page);
    await inspector.getByRole("heading", { name: "Image" }).waitFor();
    await inspector.getByText("northwind-logo.png · 192 × 64 px · PNG").waitFor();
    expect(await serious(page)).toEqual([]);

    // Moved by the arrow keys, which gather into one step; Shift moves ten points.
    const x = inspector.getByRole("textbox", { name: "X", exact: true });
    const before = Number(await x.inputValue());
    await page.locator(".lamina-viewer").first().focus();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Shift+ArrowRight");
    await expect.poll(async () => Number(await x.inputValue()), { timeout: 10_000 }).toBeCloseTo(before + 11, 1);
    await changes(page, 2);

    // Faded: the slider takes the value when it is let go of, one step.
    const opacity = inspector.getByRole("slider", { name: "Opacity" });
    await opacity.fill("50");
    await opacity.blur();
    await inspector.getByText("50%", { exact: true }).waitFor();

    // Turned by its field.
    const rotate = inspector.getByRole("textbox", { name: "Rotate", exact: true });
    await rotate.fill("30");
    await rotate.press("Enter");
    await expect.poll(async () => Number(await rotate.inputValue()), { timeout: 10_000 }).toBe(30);

    // Undo names the step.
    expect(await page.getByRole("button", { name: /^Undo/ }).first().isEnabled()).toBe(true);

    // Dragged by its body, one step: Undo takes it back and Redo makes it again.
    const placed = await geometry(page);
    await drag(
      page,
      [placed.x + placed.w / 2, placed.y + placed.h / 2],
      [placed.x + placed.w / 2 + 40, placed.y + placed.h / 2 + 30],
    );
    // Each step is waited for in the top bar's count, then the fields are read once.
    await changes(page, 5);
    await page
      .getByRole("button", { name: /^Undo move/ })
      .first()
      .waitFor();
    const dragged = await geometry(page);
    expect(dragged.x).toBeGreaterThan(placed.x + 30);
    await page.getByRole("button", { name: /^Undo/ }).first().click();
    await changes(page, 4);
    // The inspector reads the object again after the step, so it can trail the top bar's count:
    // waited for, until it shows exactly where the object was.
    await expect.poll(async () => (await geometry(page)).x).toBeCloseTo(placed.x, 0);
    await page
      .getByRole("button", { name: /^Redo move/ })
      .first()
      .click();
    await changes(page, 5);
    await expect.poll(async () => (await geometry(page)).x).toBeCloseTo(dragged.x, 0);

    // Resized by a handle of the turned picture, then undone.
    const turnedBox = await geometry(page);
    const grip = await page.locator('[data-content-handle="e"]:not([hidden])').first().boundingBox();
    if (grip === null) throw new Error("no east handle");
    await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
    await page.mouse.down();
    await page.mouse.move(grip.x + grip.width / 2 + 40, grip.y + grip.height / 2 + 20, { steps: 4 });
    await page.mouse.up();
    await changes(page, 6);
    await page
      .getByRole("button", { name: /^Undo resize/ })
      .first()
      .waitFor();
    // The inspector follows once the page's objects are read back after the step.
    await expect.poll(async () => (await geometry(page)).w, { timeout: 30_000 }).toBeGreaterThan(turnedBox.w + 10);
    await page
      .getByRole("button", { name: /^Undo resize/ })
      .first()
      .click();
    await changes(page, 5);
    await page
      .getByRole("button", { name: /^Redo resize/ })
      .first()
      .waitFor();
    await expect.poll(async () => (await geometry(page)).w).toBeCloseTo(turnedBox.w, 0);
    expect(await rotate.inputValue()).toBe("30");

    // Cropped from the left: the inset is kept.
    const left = inspector.getByRole("textbox", { name: "Left", exact: true });
    await left.fill("12");
    await left.press("Enter");
    await expect.poll(() => left.inputValue(), { timeout: 10_000 }).toBe("12");

    const where = await geometry(page);
    const bytes = await save(page);
    expect((await read(bytes)).images).toBeGreaterThan(0);

    // Opened again, it is found where it was, as faded as it was, and can be changed.
    const again = await reopen(bytes);
    await click(again.page, where.x + where.w / 2, where.y + where.h / 2);
    const found = inspectorOf(again.page);
    await found.getByRole("heading", { name: "Image" }).waitFor();
    await found.getByText("50%", { exact: true }).waitFor();
    expect(Math.round((await geometry(again.page)).x)).toBe(Math.round(where.x));
    expect(await found.getByRole("textbox", { name: "Left", exact: true }).inputValue()).toBe("12");
    await clean(again);

    await inspector.getByRole("button", { name: "Delete image", exact: true }).click();
    await inspector.waitFor({ state: "hidden" });
    await clean(watched);
  });

  it("[cap B.05 web round-trip] [cap B.02 web write] draws a rectangle, an ellipse, a line and a polygon, resizes one by a handle, and saves them", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    const shape = async (name: string) => {
      await toolbar(page).getByRole("button", { name: "Choose shape", exact: true }).click();
      await page.getByRole("menuitemradio", { name }).click();
    };
    // Rectangle by a drag.
    await shape("Rectangle");
    await drag(page, [100, 100], [220, 160]);
    const inspector = inspectorOf(page);
    await inspector.getByRole("heading", { name: "Rectangle" }).waitFor();
    await changes(page, 1);
    // Resized by its east handle: the width field follows.
    const width = inspector.getByRole("textbox", { name: "W", exact: true });
    const wide = Number(await width.inputValue());
    const grip = await settledGrip(page);
    await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
    await page.mouse.down();
    await page.mouse.move(grip.x + grip.width / 2 + 40, grip.y + grip.height / 2, { steps: 4 });
    await page.mouse.up();
    // The resize is one step: wait for its entry in the history, then for the count it makes.
    await page
      .locator(".paper-top-bar")
      .getByRole("button", { name: /^Undo resize/ })
      .waitFor();
    await changes(page, 2);
    // The inspector's fields follow once the page's objects are read back after the step, a
    // moment after the history names it.
    await expect.poll(async () => Number(await width.inputValue()), { timeout: 30_000 }).toBeGreaterThan(wide + 10);
    // An ellipse by a click: 72 points square.
    await shape("Ellipse");
    await click(page, 300, 300);
    await inspector.getByRole("heading", { name: "Ellipse" }).waitFor();
    await expect.poll(() => inspector.getByRole("textbox", { name: "W", exact: true }).inputValue()).toBe("72");
    // A line by a drag, a polygon by three clicks and Enter.
    await shape("Line");
    await drag(page, [100, 400], [250, 400]);
    await inspector.getByRole("heading", { name: "Line" }).waitFor();
    await shape("Polygon");
    await click(page, 400, 400);
    await click(page, 480, 400);
    await click(page, 440, 470);
    // The page took the press, so Enter is the page's: it closes the polygon.
    await page.keyboard.press("Enter");
    await inspector.getByRole("heading", { name: "Polygon" }).waitFor();
    await changes(page, 5);
    expect(await serious(page)).toEqual([]);

    const bytes = await save(page);
    expect((await read(bytes)).paths).toBeGreaterThanOrEqual(4);

    // Opened again, each is found by a click inside it.
    const again = await reopen(bytes);
    await selectByClick(again.page, [300 + 36, 300 + 36], "Ellipse");
    await selectByClick(again.page, [110, 130], "Rectangle");
    await clean(again);
    await clean(watched);
  });

  it("fills a rectangle with a colour from the picker, which the saved file keeps to the byte and the inspector shows again", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    await toolbar(page).getByRole("button", { name: "Choose shape", exact: true }).click();
    await page.getByRole("menuitemradio", { name: "Rectangle" }).click();
    await drag(page, [100, 100], [220, 160]);
    const inspector = inspectorOf(page);
    await inspector.getByRole("heading", { name: "Rectangle" }).waitFor();
    await changes(page, 1);
    // "Custom…" opens the picker; the hex field takes the colour when Enter is pressed.
    const fill = inspector.getByRole("group", { name: "Fill" });
    await fill.getByRole("button", { name: "Custom…" }).click();
    const picker = page.getByRole("dialog", { name: "Custom colour" });
    expect(await serious(page)).toEqual([]);
    const hex = picker.getByRole("textbox", { name: "Hex value" });
    await hex.fill("#12ab9f");
    await hex.press("Enter");
    // One colour is one change: the fill is the second.
    await changes(page, 2);
    await page.keyboard.press("Escape");
    const custom = fill.getByRole("button", { name: "Custom…" });
    await expect.poll(() => custom.getAttribute("data-selected")).toBe("");
    expect(
      await fill
        .getByRole("button", { name: "Custom…" })
        .evaluate((e) => getComputedStyle(e).getPropertyValue("--swatch")),
    ).toBe("#12ab9f");

    const bytes = await save(page);
    // pdf.js reads the fill back as the colour that was typed.
    const task = getDocument({ data: bytes.slice(), verbosity: 0 });
    const doc = await task.promise;
    try {
      const list = await (await doc.getPage(1)).getOperatorList();
      const colours = list.fnArray.flatMap((op, i) => (op === OPS.setFillRGBColor ? [list.argsArray[i]] : []));
      expect(colours.map((c) => String(c).toLowerCase())).toContain("#12ab9f");
    } finally {
      await task.destroy();
    }

    // Opened again, the fill reads as the custom colour, not as one of the four.
    const again = await reopen(bytes);
    await selectByClick(again.page, [110, 130], "Rectangle");
    const reopened = inspectorOf(again.page)
      .getByRole("group", { name: "Fill" })
      .getByRole("button", { name: "Custom…" });
    await expect.poll(() => reopened.getAttribute("data-selected")).toBe("");
    await clean(again);
    await clean(watched);
  });

  it("colours typed text from a colour set, then from the picker, as one edit that the saved file keeps", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    await toolbar(page).getByRole("button", { name: "Add text", exact: true }).click();
    await drag(page, [72, 60], [330, 60]);
    const box = page.getByRole("textbox", { name: "New text box on page 1, edit text" });
    await box.waitFor();
    await box.pressSequentially("Royal");
    const colour = inspectorOf(page).getByRole("button", { name: /^Colour/ });
    await colour.click();
    await page.getByRole("option", { name: "Royal blue" }).click();
    // The box being typed keeps the colour, so the field names it, not the default Ink.
    await expect.poll(() => colour.textContent()).toBe("Royal blue");

    // Pick a colour… takes any other: the hex field sets it when Enter is pressed.
    await colour.click();
    await page.getByRole("button", { name: "Pick a colour…" }).click();
    await page.getByRole("textbox", { name: "Hex value" }).fill("#12AB9F");
    await page.keyboard.press("Enter");
    await page.keyboard.press("Escape");
    await expect.poll(() => colour.textContent()).toBe("#12AB9F");

    // The box and its colours are one change; the saved file draws the text in the colour picked.
    // Done once the sets have closed: they fade out over the inspector.
    await page.getByRole("listbox", { name: "Colour" }).waitFor({ state: "detached" });
    await inspectorOf(page).getByRole("button", { name: "Done", exact: true }).click();
    await changes(page, 1);
    const bytes = await save(page);
    const task = getDocument({ data: bytes.slice(), verbosity: 0 });
    const doc = await task.promise;
    try {
      const list = await (await doc.getPage(1)).getOperatorList();
      const colours = list.fnArray.flatMap((op, i) => (op === OPS.setFillRGBColor ? [list.argsArray[i]] : []));
      expect(colours.map((c) => String(c).toLowerCase())).toContain("#12ab9f");
    } finally {
      await task.destroy();
    }
    await clean(watched);
  });

  it("keeps typed text in its box while a font it needs can't be downloaded, and saves it once it can", async () => {
    // Issue #974. Blocked service workers: the page's own fetch of the font is the one made to fail.
    const watched = await edit(TEXT, { serviceWorkers: "block" });
    const { page } = watched;
    const fonts = /\.(ttf|otf)$/;
    await page.route(fonts, (route) => route.abort("failed"));
    await toolbar(page).getByRole("button", { name: "Add text", exact: true }).click();
    await drag(page, [72, 60], [330, 60]);
    const box = page.getByRole("textbox", { name: "New text box on page 1, edit text" });
    await box.waitFor();
    // Helvetica has no ∑, so saving the box downloads a font that does.
    await box.pressSequentially("Total ∑");
    await inspectorOf(page).getByRole("button", { name: "Done", exact: true }).click();
    const said = page.getByText("Couldn’t load a font this text needs");
    await said.waitFor();
    expect(await box.inputValue()).toBe("Total ∑");

    // A press elsewhere with Add text still on doesn't replace the box.
    await click(page, 200, 300);
    await said.waitFor();
    expect(await box.inputValue()).toBe("Total ∑");

    await page.unroute(fonts);
    await inspectorOf(page).getByRole("button", { name: "Done", exact: true }).click();
    await changes(page, 1);
    await box.waitFor({ state: "hidden" });
    expect((await read(await save(page))).text).toContain("Total ∑");
    await watched.page.close();
  });

  it("places a text box and a shape from the keyboard, with no pointer", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    const viewer = page.locator(".lamina-viewer").first();
    await toolbar(page).getByRole("button", { name: "Add text", exact: true }).click();
    await viewer.focus();
    await page.keyboard.press("Enter");
    const box = page.getByRole("textbox", { name: "New text box on page 1, edit text" });
    await box.waitFor();
    await box.pressSequentially("Keys");
    await box.press("Escape");
    await changes(page, 1);
    const inspector = inspectorOf(page);
    await inspector.getByRole("heading", { name: "Text box" }).waitFor();
    await toolbar(page).getByRole("button", { name: "Shape", exact: true }).click();
    await viewer.focus();
    await page.keyboard.press("Enter");
    await inspector.getByRole("heading", { name: "Rectangle" }).waitFor();
    await changes(page, 2);
    // `[` and `]` step through the objects without a pointer.
    await viewer.focus();
    await page.keyboard.press("[");
    await inspector.getByRole("heading", { name: "Text box" }).waitFor();
    await page.keyboard.press("]");
    await inspector.getByRole("heading", { name: "Rectangle" }).waitFor();
    // Nudged and deleted by keys too.
    await viewer.focus();
    await page.keyboard.press("Shift+ArrowDown");
    await page.keyboard.press("Delete");
    await inspector.waitFor({ state: "hidden" });
    await changes(page, 4);
    await clean(watched);
  });

  it("asks for alternative text when a PDF/UA file won't take a picture without it", async () => {
    const watched = await edit(new URL("../../../fixtures/pages/tagged.pdf", import.meta.url));
    const { page } = watched;
    const chooser = started(page.waitForEvent("filechooser"));
    await toolbar(page).getByRole("button", { name: "Image", exact: true }).click();
    await (await chooser).setFiles({ name: "IMG_2041.png", mimeType: "image/png", buffer: png(96, 48) });
    const dialog = page.getByRole("dialog", { name: "Describe this picture" });
    await dialog.waitFor();
    expect(await serious(page)).toEqual([]);
    // Nothing was placed while it asked (and no failure toast), and Cancel places nothing.
    const unsaved = () => page.locator(".paper-top-bar-save-state").textContent();
    expect(await unsaved()).not.toMatch(/unsaved change/);
    await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
    await dialog.waitFor({ state: "hidden" });
    expect(await unsaved()).not.toMatch(/unsaved change/);
    expect(await page.getByText(/Couldn.t add/).count()).toBe(0);
    // Asked again, the word "decorative" typed as alternative text is text, not decoration.
    const again = started(page.waitForEvent("filechooser"));
    await toolbar(page).getByRole("button", { name: "Image", exact: true }).click();
    await (await again).setFiles({ name: "IMG_2041.png", mimeType: "image/png", buffer: png(96, 48) });
    await dialog.waitFor();
    await dialog.getByRole("textbox", { name: "Alternative text" }).fill("decorative");
    await dialog.getByRole("button", { name: "Add picture", exact: true }).click();
    await changes(page, 1);
    const alt = inspectorOf(page).getByRole("textbox", { name: "Alternative text" });
    await expect.poll(() => alt.inputValue(), { timeout: 10_000 }).toBe("decorative");
    await clean(watched);
  });

  it("refuses a file that isn't a JPEG or PNG in a dialog that names the formats", async () => {
    const watched = await edit(TEXT);
    const { page } = watched;
    const chooser = started(page.waitForEvent("filechooser"));
    await toolbar(page).getByRole("button", { name: "Image", exact: true }).click();
    await (await chooser).setFiles({
      name: "holiday.heic",
      mimeType: "image/heic",
      buffer: Buffer.from("not a picture"),
    });
    const dialog = page.getByRole("dialog", { name: "lamina can’t place this file" });
    await dialog.getByText("JPEG or PNG").waitFor();
    await dialog.getByRole("button", { name: "OK", exact: true }).click();
    await dialog.waitFor({ state: "hidden" });
    await clean(watched);
  });
});
