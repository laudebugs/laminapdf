// Form design (Paper P05), in this run's browser, with the real mouse and keyboard and no file
// pickers of the browser's own, so every save is a download. A form is designed with a field of
// each type, each drawn with its tool, selected,
// renamed, moved and resized from the inspector, the keys and the handles, each change one undo
// step; saved, it is a form pdf.js lists with every field and fills. On a file certified at P2 the
// first change asks first, and on one whose signature locks a field a change to that field does.
// The mode passes axe with a field selected, and in the dark theme with handles shown. A button's
// text, Hidden when printed and a signer's reasons survive save and reopen, and a copy of a button
// keeps its text. The Date tool draws a text field with a date format in one step, which an undo
// takes back whole and a save keeps. A phone gets no Form design, only a More item that says why; on a touch screen a
// handle's target is 44 px, outside the field, and dragging it resizes.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Locator, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, serious, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const HELLO = new URL("../../../fixtures/corpus/hello.pdf", import.meta.url);
const LOCKED = new URL("../../../fixtures/signed/form-locked-include.pdf", import.meta.url);
const CERTIFIED_P2 = new URL("../../../fixtures/signed/certified-p2.pdf", import.meta.url);

/** The reader with `file` open, with no file pickers of the browser's own, in `theme`. */
async function opened(file: URL, options: Parameters<Browser["newPage"]>[0] = {}, theme = "light"): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    {
      script: (appearance: string) => {
        Reflect.deleteProperty(window, "showOpenFilePicker");
        Reflect.deleteProperty(window, "showSaveFilePicker");
        localStorage.setItem("lamina.appearance", appearance);
      },
      arg: JSON.stringify({ theme }),
    } as never,
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1000 }, bypassCSP: true, ...options },
  );
  const { page } = watched;
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(file.pathname);
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  return watched;
}

/** The reader with `file` open in Form design: Edit, then Tools ▾ › Form design. */
async function design(file: URL, options: Parameters<Browser["newPage"]>[0] = {}, theme = "light"): Promise<Watched> {
  const watched = await opened(file, options, theme);
  const { page } = watched;
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  await page.getByRole("button", { name: "Tools", exact: true }).click();
  await page.getByRole("menuitem", { name: "Form design" }).click();
  await toolbar(page).waitFor();
  return watched;
}

const toolbar = (page: Page) => page.getByRole("toolbar", { name: "Form design tools" });
const inspector = (page: Page) => page.getByRole("complementary", { name: "Field" });
/** The button of the widget of field `name`, whether or not it is selected. */
const widget = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`^${name}, `) }).first();
const tool = (page: Page, name: string) => toolbar(page).getByRole("button", { name, exact: true });

/** The page's box on screen and the points it is across, to turn points into pixels. */
async function scale(page: Page): Promise<{ left: number; top: number; per: number }> {
  const layer = page.locator(".lamina-design-layer").first();
  await layer.waitFor({ state: "attached" });
  const surface = await page.locator(".lamina-design-surface").first().boundingBox();
  const points = await layer.evaluate((el) => Number.parseFloat((el as HTMLElement).style.width));
  if (surface === null) throw new Error("page 1 isn't shown");
  return { left: surface.x, top: surface.y, per: surface.width / points };
}

/** Waits until the page's box on screen holds still between two reads. */
async function settled(page: Page): Promise<void> {
  let last = "";
  await expect
    .poll(async () => {
      const now = JSON.stringify(await scale(page));
      const same = now === last;
      last = now;
      return same;
    })
    .toBe(true);
}

/**
 * Picks the tool `name`, as a person does before drawing with it: picking one puts the selection
 * down, so the inspector leaves and the page widens into its place a moment later. A drag measured
 * before that lands somewhere else on the page.
 */
async function pick(page: Page, name: string): Promise<void> {
  const inspecting = (await inspector(page).count()) > 0;
  await tool(page, name).click();
  if (inspecting) await inspector(page).waitFor({ state: "detached" });
  await settled(page);
}

/** Fails, saying so, when a point is outside the viewport: Firefox sends the page no pointer events from there. */
function inView(page: Page, ...points: readonly (readonly [number, number])[]): void {
  const size = page.viewportSize();
  for (const [x, y] of points) {
    if (size !== null && (x < 0 || y < 0 || x > size.width || y > size.height)) {
      throw new Error(
        `the point ${Math.round(x)}, ${Math.round(y)} is outside the ${size.width} × ${size.height} viewport`,
      );
    }
  }
}

/** A drag on page 1 from (`x0`, `y0`) to (`x1`, `y1`) points. */
async function drag(page: Page, [x0, y0]: [number, number], [x1, y1]: [number, number]): Promise<void> {
  const s = await scale(page);
  const [ax, ay, bx, by] = [s.left + x0 * s.per, s.top + y0 * s.per, s.left + x1 * s.per, s.top + y1 * s.per];
  inView(page, [ax, ay], [bx, by]);
  await page.mouse.move(ax, ay);
  await page.mouse.down();
  await page.mouse.move((ax + bx) / 2, (ay + by) / 2, { steps: 4 });
  await page.mouse.move(bx, by, { steps: 4 });
  await page.mouse.up();
}

/** A click on page 1 at (`x`, `y`) points. */
async function click(page: Page, x: number, y: number): Promise<void> {
  const s = await scale(page);
  await page.mouse.move(s.left + x * s.per, s.top + y * s.per, { steps: 3 });
  await page.mouse.click(s.left + x * s.per, s.top + y * s.per);
}

/** The count of unsaved changes the top bar says, once it says `count`. */
async function changes(page: Page, count: number): Promise<void> {
  // Nothing unsaved reads as nothing before a first edit, and as "No unsaved changes" after a save.
  const text = count === 0 ? /^(No unsaved changes)?$/ : new RegExp(`^${count} unsaved changes?$`);
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toMatch(text);
}

/** A widget's left, top, width and height in points, as the layer places it. */
async function placeOf(el: Locator): Promise<number[]> {
  return el.evaluate((node) => {
    const style = (node as HTMLElement).style;
    return [style.left, style.top, style.width, style.height].map((v) => Math.round(Number.parseFloat(v) * 100) / 100);
  });
}

/** Saves (a download, with no pickers) and returns the bytes. */
async function save(page: Page): Promise<Uint8Array> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "Download", exact: true }).click();
  return new Uint8Array(readFileSync(await (await download).path()));
}

/** What pdf.js says of a widget: its field's name and kind. */
interface Widget {
  subtype: string;
  fieldName?: string;
  fieldType?: string;
  checkBox?: boolean;
  radioButton?: boolean;
  pushButton?: boolean;
  combo?: boolean;
  alternativeText?: string;
  rect?: number[];
}

/** The kind pdf.js's description of a widget comes to. */
function kindOf(a: Widget): string {
  if (a.fieldType === "Tx") return "text";
  if (a.fieldType === "Sig") return "signature";
  if (a.fieldType === "Ch") return a.combo === true ? "combobox" : "listbox";
  if (a.checkBox === true) return "checkbox";
  return a.radioButton === true ? "radiobutton" : "button";
}

/** The form fields pdf.js finds in `bytes`, by name, with the kind, label and place of each (points from the page's top-left). */
async function pdfjsFields(
  bytes: Uint8Array,
): Promise<Record<string, { kind: string; label: string | undefined; place: number[] }>> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const found: Record<string, { kind: string; label: string | undefined; place: number[] }> = {};
    const page = await doc.getPage(1);
    const top = page.view[3] ?? 0;
    for (const a of (await page.getAnnotations()) as Widget[]) {
      if (a.subtype !== "Widget" || a.fieldName === undefined || found[a.fieldName] !== undefined) continue;
      const [x0 = 0, y0 = 0, x1 = 0, y1 = 0] = a.rect ?? [];
      found[a.fieldName] = {
        kind: kindOf(a),
        label: a.alternativeText === "" ? undefined : a.alternativeText,
        place: [x0, top - y1, x1 - x0, y1 - y0],
      };
    }
    return found;
  } finally {
    await task.destroy();
  }
}

/** Writes `bytes` to a file of their own, for the reader to open again. */
function keep(bytes: Uint8Array): URL {
  const file = join(mkdtempSync(join(tmpdir(), "lamina-design-")), "designed.pdf");
  writeFileSync(file, bytes);
  return pathToFileURL(file);
}

/** Whether every number of `a` is within `by` points of `b`'s. */
function near(a: readonly number[], b: readonly number[], by = 0.6): boolean {
  return a.length === b.length && a.every((v, i) => Math.abs(v - (b[i] ?? Number.NaN)) <= by);
}

/** Fills the text field `name` and the check box `box` in pdf.js, saves from it, and reads what the saved file holds. */
async function fillInPdfjs(bytes: Uint8Array, name: string, box: string): Promise<Record<string, unknown>> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const found = ((await (await doc.getPage(1)).getAnnotations()) as (Widget & { id: string })[]).filter(
      (a) => a.fieldName === name || a.fieldName === box,
    );
    for (const a of found) {
      doc.annotationStorage.setValue(a.id, a.fieldName === name ? { value: "Ada Lovelace" } : { value: true });
    }
    const saved = await doc.saveDocument();
    const again = getDocument({ data: saved.slice(), verbosity: 0 });
    const reopened = await again.promise;
    try {
      const values: Record<string, unknown> = {};
      for (const a of (await (await reopened.getPage(1)).getAnnotations()) as (Widget & { fieldValue?: unknown })[]) {
        if (a.fieldName === name || a.fieldName === box) values[a.fieldName] = a.fieldValue;
      }
      return values;
    } finally {
      await again.destroy();
    }
  } finally {
    await task.destroy();
  }
}

beforeAll(async () => {
  browser = await launch();
});

afterAll(async () => {
  await browser?.close();
});

describe(`Form design (${BROWSER})`, () => {
  it("[cap E.01 web round-trip] [cap E.02 web round-trip] [cap E.03 web round-trip] [cap E.04 web round-trip] [cap E.15 web round-trip] draws a field of every type, changes each from the inspector, the keys and the handles, and the saved form holds each in Lamina and in pdf.js", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    // At 1400 px the tools, toggles and Done share one row, so the page sits where the drags expect.
    const rowOf = async (name: string) =>
      (await toolbar(page).getByRole("button", { name, exact: true }).boundingBox())?.y;
    // Done is a little taller than the tools: on one row, their tops are within a few pixels.
    const done = (await rowOf("Done")) ?? 0;
    const select = (await rowOf("Select")) ?? 0;
    expect(Math.abs(done - select)).toBeLessThan(8);
    // Form design is a tool of Edit: the switcher shows Edit selected.
    expect(await page.getByRole("button", { name: "Edit", exact: true }).getAttribute("aria-pressed")).toBe("true");

    // One field of each type, drawn by dragging (a click places the default size).
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    await changes(page, 1);
    // The new field is selected, the tool is put down and the inspector shows it.
    await inspector(page).waitFor();
    expect(await widget(page, "text_1").getAttribute("aria-label")).toBe("text_1, text field, selected");
    expect(await tool(page, "Select").getAttribute("aria-pressed")).toBe("true");

    await pick(page, "Check box");
    await drag(page, [72, 140], [86, 154]);
    await widget(page, "check_box_1").waitFor();
    await pick(page, "Radio group");
    await click(page, 72, 180);
    await widget(page, "radio_group_1").waitFor();
    await pick(page, "Dropdown");
    await drag(page, [72, 260], [222, 280]);
    await widget(page, "dropdown_1").waitFor();
    await pick(page, "List box");
    await drag(page, [72, 300], [222, 360]);
    await widget(page, "list_box_1").waitFor();
    await pick(page, "Button");
    await click(page, 300, 400);
    await widget(page, "button_1").waitFor();
    await pick(page, "Signature");
    // Inside the viewport: Firefox sends no pointer events from outside it.
    await drag(page, [72, 380], [252, 426]);
    await widget(page, "signature_1").waitFor();
    await changes(page, 7);
    await expect.poll(() => toolbar(page).locator(".paper-design-count").textContent()).toBe("7 fields");
    // A radio group has a button for each option.
    await expect.poll(() => page.getByRole("button", { name: /^radio_group_1, / }).count()).toBe(2);

    // The inspector renames a field; a name another field has is refused and the old one kept.
    await widget(page, "text_1").click();
    const name = inspector(page).getByLabel("Field name");
    await name.fill("check_box_1");
    await name.press("Enter");
    await inspector(page).getByText("Another field is called check_box_1").waitFor();
    await changes(page, 7);
    await name.fill("full_name");
    await name.press("Enter");
    await widget(page, "full_name").waitFor();
    await changes(page, 8);
    // Enter and the blur that follows are one edit, not two.
    await inspector(page).getByLabel("Accessible label").fill("Your full name");
    await inspector(page).getByLabel("Accessible label").press("Enter");
    await page.locator("body").click({ position: { x: 5, y: 5 } });
    await changes(page, 9);

    // Position: the typed way to every drag.
    const x = inspector(page).getByLabel("X", { exact: true });
    await x.fill("100");
    await x.press("Enter");
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[0]).toBe(100);
    await changes(page, 10);

    // Keys: an arrow moves the field one point, Shift ten, Alt and an arrow resizes. Presses in a
    // burst are one step, from where each left the field.
    await widget(page, "full_name").focus();
    const [, top = 0, width = 0, height = 0] = await placeOf(widget(page, "full_name"));
    // Four presses together, so a slow browser can't split the burst.
    await widget(page, "full_name").evaluate((el) => {
      for (const init of [
        { key: "ArrowRight" },
        { key: "ArrowRight" },
        { key: "ArrowDown", shiftKey: true },
        { key: "ArrowRight", altKey: true },
      ]) {
        el.dispatchEvent(new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true }));
      }
    });
    await expect.poll(async () => await placeOf(widget(page, "full_name"))).toEqual([102, top + 10, width + 1, height]);
    // A person who can't see the page hears where it is now.
    await expect
      .poll(() => page.locator(".web-form-bar [role=status]").last().textContent())
      .toContain("full_name is at 102");
    await changes(page, 11);

    // A handle resizes: dragged east, the field grows, and the whole drag is one step.
    const before = await placeOf(widget(page, "full_name"));
    const handle = await page.locator('.lamina-design-handle[data-handle="e"]:not([hidden])').first().boundingBox();
    if (handle === null) throw new Error("no east handle");
    const gripX = handle.x + handle.width / 2;
    const gripY = handle.y + handle.height / 2;
    await page.mouse.move(gripX, gripY);
    await page.mouse.down();
    await page.mouse.move(gripX + 40, gripY, { steps: 5 });
    await page.mouse.up();
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[2]).toBeGreaterThan((before[2] ?? 0) + 20);
    await changes(page, 12);
    // Undo puts the size back: one step for the whole drag.
    await page.getByRole("button", { name: /^Undo / }).click();
    await changes(page, 11);
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[2]).toBe(before[2]);
    await page.getByRole("button", { name: /^Redo / }).click();
    await changes(page, 12);

    // A dropdown's options, Required, and a signature field's lock.
    await widget(page, "dropdown_1").click();
    await inspector(page).getByRole("button", { name: "Add option" }).click();
    await changes(page, 13);
    // The switch's label covers its input, as a person sees it.
    await inspector(page).getByText("Required", { exact: true }).click();
    await changes(page, 14);
    await widget(page, "signature_1").click();
    await inspector(page).getByText("Lock these fields when signed", { exact: true }).click();
    await changes(page, 15);

    expect(await serious(page)).toEqual([]);

    // Duplicate and Delete are one step each, and undoable; after a delete the focus is on the list's next row.
    if ((await page.getByRole("tab", { name: "Fields" }).count()) === 0) {
      await page.getByRole("button", { name: "Sidebar" }).click();
    }
    await page.getByRole("tab", { name: "Fields" }).click();
    await widget(page, "check_box_1").click();
    await inspector(page).getByRole("button", { name: "Duplicate field" }).click();
    await widget(page, "check_box_2").waitFor();
    await changes(page, 16);
    await inspector(page).getByRole("button", { name: "Delete field" }).click();
    await expect.poll(() => page.getByRole("button", { name: /^check_box_2, / }).count()).toBe(0);
    await changes(page, 17);
    // Focus moves once the list has its rows without the deleted one: wait for it on a row.
    const focusedRow = () =>
      page.evaluate(() => {
        const row = document.activeElement;
        return row?.closest(".paper-design-rows") === null || row?.getAttribute("role") !== "option"
          ? undefined
          : (row.textContent ?? "");
      });
    await expect.poll(focusedRow).toBeDefined();
    expect(await focusedRow()).not.toMatch(/check_box_2/);

    // The place of the text field now, in points, and the file saved.
    const placed = await placeOf(widget(page, "full_name"));
    const bytes = await save(page);

    // pdf.js reads every field with its kind, its label and its place, and fills the form.
    const found = await pdfjsFields(bytes);
    expect(Object.fromEntries(Object.entries(found).map(([n, f]) => [n, f.kind]))).toEqual({
      full_name: "text",
      check_box_1: "checkbox",
      radio_group_1: "radiobutton",
      dropdown_1: "combobox",
      list_box_1: "listbox",
      button_1: "button",
      signature_1: "signature",
    });
    expect(found.full_name?.label).toBe("Your full name");
    expect(near(found.full_name?.place ?? [], placed)).toBe(true);
    expect(await fillInPdfjs(bytes, "full_name", "check_box_1")).toEqual({
      full_name: "Ada Lovelace",
      check_box_1: "Yes",
    });
    await clean(watched);

    // Opened again in Lamina PDF, each field is as it was left.
    const again = await design(keep(bytes));
    const next = again.page;
    await widget(next, "button_1").waitFor();
    expect(near(await placeOf(widget(next, "full_name")), placed)).toBe(true);
    await expect.poll(() => next.getByRole("button", { name: /^radio_group_1, radio group/ }).count()).toBe(2);
    await widget(next, "check_box_1").click();
    expect(await inspector(next).getByText("Check box", { exact: true }).count()).toBeGreaterThan(0);
    await widget(next, "full_name").click();
    expect(await inspector(next).getByLabel("Accessible label").inputValue()).toBe("Your full name");
    await widget(next, "dropdown_1").click();
    await expect.poll(() => inspector(next).locator(".paper-design-option").count()).toBe(4);
    expect(await inspector(next).getByRole("switch", { name: "Required" }).isChecked()).toBe(true);
    await widget(next, "list_box_1").click();
    await expect.poll(() => inspector(next).locator(".paper-design-option").count()).toBe(3);
    await widget(next, "signature_1").click();
    await expect
      .poll(() => inspector(next).getByRole("switch", { name: "Lock these fields when signed" }).isChecked())
      .toBe(true);
    expect(await inspector(next).getByRole("radio", { name: "Every field", exact: true }).isChecked()).toBe(true);
    expect(await widget(next, "button_1").getAttribute("aria-label")).toContain("button");
    await clean(again);
  });

  it("creates a field with the keyboard alone: a tool, the placement moved with the arrows, then Enter", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await tool(page, "Text field").focus();
    await page.keyboard.press("Enter");
    // The placement takes the focus and says what it is, and where.
    await expect
      .poll(() => page.evaluate(() => document.activeElement?.className ?? ""))
      .toContain("lamina-design-ghost");
    expect(await page.locator(".lamina-design-ghost:focus").getAttribute("aria-label")).toContain("72, 72");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Shift+ArrowDown");
    await expect.poll(() => page.locator(".web-form-bar [role=status]").last().textContent()).toBe("At 73, 82 pt");
    await page.keyboard.press("Enter");
    await widget(page, "text_1").waitFor();
    await changes(page, 1);
    expect((await placeOf(widget(page, "text_1"))).slice(0, 2)).toEqual([73, 82]);
    // The focus lands on the field made, so the keyboard goes on from there.
    await expect
      .poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? ""))
      .toBe("text_1, text field, selected");
    // Escape puts a tool down without making a field.
    await tool(page, "Check box").focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Escape");
    await expect.poll(() => tool(page, "Check box").getAttribute("aria-pressed")).toBe("false");
    expect(await page.getByRole("button", { name: /^check_box_1, / }).count()).toBe(0);
    await changes(page, 1);
    await clean(watched);
  });

  it("ends a drag that loses the window or its page, and the next drag works", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    const x = inspector(page).getByLabel("X", { exact: true });
    await x.fill("120");
    await x.press("Enter");
    await changes(page, 2);
    const field = widget(page, "text_1");
    await expect.poll(async () => (await placeOf(field))[0]).toBe(120);
    const grip = async () => {
      const box = await field.boundingBox();
      if (box === null) throw new Error("no field");
      return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    };
    // The window loses the focus mid-drag: nothing is made.
    let at = await grip();
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await page.mouse.move(at.x + 30, at.y + 30, { steps: 4 });
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await page.mouse.up();
    await changes(page, 2);
    expect((await placeOf(field))[0]).toBe(120);
    // An undo redraws the page under the pointer: the drag ends, and nothing is stuck.
    at = await grip();
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await page.mouse.move(at.x + 30, at.y + 30, { steps: 4 });
    await page.keyboard.press("ControlOrMeta+z");
    await changes(page, 1);
    await page.mouse.up();
    await changes(page, 1);
    await expect.poll(async () => (await placeOf(widget(page, "text_1")))[0]).not.toBe(120);
    const settled = await placeOf(widget(page, "text_1"));
    at = await grip();
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await page.mouse.move(at.x + 40, at.y, { steps: 4 });
    await page.mouse.up();
    await changes(page, 2);
    await expect.poll(async () => (await placeOf(widget(page, "text_1")))[0]).toBeGreaterThan((settled[0] ?? 0) + 20);
    await clean(watched);
  });

  it("makes key moves not yet made before a save, drops them for an undo, and never asks after Done", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    await changes(page, 1);
    const placed = await placeOf(widget(page, "text_1"));
    const press = () =>
      widget(page, "text_1").evaluate((el) => {
        el.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
      });
    // An undo right after a press takes back the step before it (the field's making), and the
    // press is dropped, not made on a field that is gone.
    await press();
    await page.keyboard.press("ControlOrMeta+z");
    await expect.poll(() => page.getByRole("button", { name: /^text_1, / }).count()).toBe(0);
    await changes(page, 0);
    await page.getByRole("button", { name: /^Redo / }).click();
    await expect.poll(async () => await placeOf(widget(page, "text_1"))).toEqual(placed);
    // A save right after a press holds the move.
    await widget(page, "text_1").click();
    await press();
    const bytes = await save(page);
    expect(near((await pdfjsFields(bytes)).text_1?.place ?? [], [(placed[0] ?? 0) + 1, ...placed.slice(1)])).toBe(true);
    expect(watched.log.filter((line) => line.includes("Form design failed"))).toEqual([]);
    await clean(watched);
  });

  it("shows the field where an undo and a redo leave it, after a save in between", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    const placed = await placeOf(widget(page, "text_1"));
    const moved = [(placed[0] ?? 0) + 1, ...placed.slice(1)];
    await widget(page, "text_1").evaluate((el) => {
      el.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    });
    // The save settles the move first, and the file holds it.
    const bytes = await save(page);
    expect(near((await pdfjsFields(bytes)).text_1?.place ?? [], moved)).toBe(true);
    await expect.poll(async () => await placeOf(widget(page, "text_1"))).toEqual(moved);
    // Undo after the save puts the field back, whole (no "undid part of" notice), on the page and in what the form reads; redo moves it again.
    await page.keyboard.press("ControlOrMeta+z");
    await expect.poll(async () => await placeOf(widget(page, "text_1"))).toEqual(placed);
    expect(await page.getByText(/^Undid part of/).count()).toBe(0);
    await page.getByRole("button", { name: /^Redo / }).click();
    await expect.poll(async () => await placeOf(widget(page, "text_1"))).toEqual(moved);
    await page.keyboard.press("ControlOrMeta+z");
    await expect.poll(async () => await placeOf(widget(page, "text_1"))).toEqual(placed);
    expect(watched.log.filter((line) => line.includes("Form design failed"))).toEqual([]);
    await clean(watched);
  });

  it("undoes a fractional move whole after a save, and redoes it", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    const placed = await placeOf(widget(page, "text_1"));
    // A position the file keeps to six decimals, which a save writes and a rebase reads back.
    const x = inspector(page).getByLabel("X", { exact: true });
    await x.fill("100.1234567");
    await x.press("Enter");
    await expect.poll(async () => (await placeOf(widget(page, "text_1")))[0]).toBe(100.12);
    await save(page);
    await page.keyboard.press("ControlOrMeta+z");
    await expect.poll(async () => await placeOf(widget(page, "text_1"))).toEqual(placed);
    expect(await page.getByText(/^Undid part of/).count()).toBe(0);
    await page.getByRole("button", { name: /^Redo / }).click();
    await expect.poll(async () => (await placeOf(widget(page, "text_1")))[0]).toBe(100.12);
    await clean(watched);
  });

  it("opens no question for key moves still waiting when Done is pressed", async () => {
    const watched = await design(LOCKED);
    const { page } = watched;
    const locked = page.locator('.lamina-design-widget[data-locked="true"]').first();
    await locked.waitFor();
    await locked.focus();
    // The page's clock stands still from the key press until Done: the move waits KEY_QUIET_MS for
    // another press, and a click slower than that (a busy runner) would see it made, and asked about.
    await page.clock.install();
    await page.clock.pauseAt(Date.now() + 60_000);
    await page.keyboard.press("ArrowRight");
    await toolbar(page).getByRole("button", { name: "Done" }).click();
    await page.clock.resume();
    await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
    await page.getByRole("button", { name: "Tools", exact: true }).click();
    await page.getByRole("menuitem", { name: "Form design" }).click();
    await locked.waitFor();
    expect(await page.getByRole("alertdialog").count()).toBe(0);
    await changes(page, 0);
    await clean(watched);
  });

  it("asks before the first change to a file certified at P2, keeps it from being made when refused, and shows the banner once applied", async () => {
    const watched = await design(CERTIFIED_P2);
    const { page } = watched;
    await pick(page, "Text field");
    await click(page, 100, 200);
    const dialog = page.getByRole("alertdialog", { name: "Change this certified file?" });
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await changes(page, 0);
    expect(await page.getByRole("button", { name: /^text_1, / }).count()).toBe(0);
    await pick(page, "Text field");
    await click(page, 100, 200);
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Apply anyway" }).click();
    await widget(page, "text_1").waitFor();
    await changes(page, 1);
    await page.getByRole("region", { name: "Certified file" }).waitFor();
    await clean(watched);
  });

  it("changes an unlocked field of a signed file without asking, and asks about a locked one each time, with no certification banner", async () => {
    const watched = await design(LOCKED);
    const { page } = watched;
    const locked = page.locator('.lamina-design-widget[data-locked="true"]').first();
    const free = page.locator('.lamina-design-widget[data-locked="false"]').first();
    await locked.waitFor();
    const dialog = page.getByRole("alertdialog", { name: "Change a locked field?" });
    await locked.focus();
    await page.keyboard.press("ArrowRight");
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await changes(page, 0);
    // A field no lock covers moves without a question, and the saved file holds the move.
    const was = await placeOf(free);
    await free.focus();
    await page.keyboard.press("ArrowRight");
    await changes(page, 1);
    expect(await dialog.count()).toBe(0);
    expect(
      near(await placeOf(page.locator('.lamina-design-widget[data-locked="false"]').first()), [
        (was[0] ?? 0) + 1,
        ...was.slice(1),
      ]),
    ).toBe(true);
    const bytes = await save(page);
    await clean(watched);
    const again = await design(keep(bytes));
    const next = again.page;
    const freed = next.locator('.lamina-design-widget[data-locked="false"]').first();
    await freed.waitFor();
    expect(near(await placeOf(freed), [(was[0] ?? 0) + 1, ...was.slice(1)])).toBe(true);
    // A lock asks again after it was agreed to, and agreeing shows no certification banner.
    const lockedAgain = next.locator('.lamina-design-widget[data-locked="true"]').first();
    for (let i = 1; i <= 2; i++) {
      await lockedAgain.focus();
      await next.keyboard.press("ArrowRight");
      await next.getByRole("alertdialog", { name: "Change a locked field?" }).waitFor();
      await next.getByRole("alertdialog").getByRole("button", { name: "Apply anyway" }).click();
      await changes(next, i);
    }
    expect(await next.getByRole("region", { name: "Certified file" }).count()).toBe(0);
    await clean(again);
  });
  it("sets a button's text, Hidden when printed and the reasons a signer gives, each one step, and the saved file keeps them", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await pick(page, "Button");
    await click(page, 300, 250);
    await widget(page, "button_1").waitFor();
    await changes(page, 1);
    const text = inspector(page).getByLabel("Button text");
    expect(await text.inputValue()).toBe("Button");
    await text.fill("Send the form");
    await text.press("Enter");
    await changes(page, 2);
    // A button takes no value, so it has no Required or Read-only; it can still stay off paper.
    expect(await inspector(page).getByRole("switch", { name: "Required" }).count()).toBe(0);
    await inspector(page).getByText("Hidden when printed", { exact: true }).click();
    await changes(page, 3);

    await pick(page, "Signature");
    await drag(page, [72, 300], [252, 346]);
    await widget(page, "signature_1").waitFor();
    await changes(page, 4);
    const reasons = inspector(page).getByLabel("Reasons for signing");
    await reasons.fill("I agree to the repair\nI am the tenant");
    // The list commits when the focus leaves it: Enter starts a new line.
    await inspector(page).getByLabel("Field name").focus();
    await changes(page, 5);
    await inspector(page).getByText("The signer must give one of these reasons", { exact: true }).click();
    await changes(page, 6);

    const bytes = await save(page);
    await clean(watched);
    const again = await design(keep(bytes));
    const next = again.page;
    await widget(next, "button_1").click();
    expect(await inspector(next).getByLabel("Button text").inputValue()).toBe("Send the form");
    expect(await inspector(next).getByRole("switch", { name: "Hidden when printed" }).isChecked()).toBe(true);
    await widget(next, "signature_1").click();
    expect(await inspector(next).getByLabel("Reasons for signing").inputValue()).toBe(
      "I agree to the repair\nI am the tenant",
    );
    expect(
      await inspector(next).getByRole("switch", { name: "The signer must give one of these reasons" }).isChecked(),
    ).toBe(true);
    // A copy of the button keeps its text, not the word "Button".
    await widget(next, "button_1").click();
    await next.getByRole("button", { name: "Duplicate field" }).click();
    await widget(next, "button_2").waitFor();
    expect(await inspector(next).getByLabel("Button text").inputValue()).toBe("Send the form");
    await clean(again);
  });

  it("draws a date field in one step, which one undo takes back, and the saved file keeps its date format", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    await pick(page, "Date");
    await drag(page, [72, 100], [222, 120]);
    await widget(page, "date_1").waitFor();
    await changes(page, 1);
    // A date field is a text field that shows its value as a date, in the first pattern Format offers.
    expect(await widget(page, "date_1").getAttribute("aria-label")).toBe("date_1, text field, selected");
    await expect.poll(() => inspector(page).getByLabel("Show the value as").inputValue()).toBe("date");
    expect(await inspector(page).getByLabel("Pattern").inputValue()).toBe("mm/dd/yyyy");

    // One undo takes back the field and its format together.
    await page.getByRole("button", { name: /^Undo / }).click();
    await changes(page, 0);
    await expect.poll(() => widget(page, "date_1").count()).toBe(0);
    await page.getByRole("button", { name: /^Redo / }).click();
    await widget(page, "date_1").waitFor();
    await changes(page, 1);

    const bytes = await save(page);
    await clean(watched);
    const again = await design(keep(bytes));
    const next = again.page;
    await widget(next, "date_1").click();
    await expect.poll(() => inspector(next).getByLabel("Show the value as").inputValue()).toBe("date");
    expect(await inspector(next).getByLabel("Pattern").inputValue()).toBe("mm/dd/yyyy");
    await clean(again);
  });

  it("isn't offered on a phone: Edit has no Tools, and More says Form design needs a larger screen", async () => {
    const watched = await opened(HELLO, { viewport: { width: 390, height: 844 }, hasTouch: true });
    const { page } = watched;
    expect(await page.getByRole("button", { name: "Tools", exact: true }).count()).toBe(0);
    // The phone's top bar and its bottom bar each have a More; the edit items are in the top bar's.
    await page.getByRole("button", { name: "More", exact: true }).first().click();
    const item = page.getByRole("menuitem", { name: /Form design on a larger screen/ });
    await item.waitFor();
    expect(await item.getAttribute("aria-disabled")).toBe("true");
    expect(await item.textContent()).toContain("Form design needs a larger screen.");
    await clean(watched);
  });

  it("draws 44 px handles under a finger, and a drag of one resizes the field", async () => {
    const watched = await design(HELLO, { viewport: { width: 1180, height: 820 }, hasTouch: true });
    const { page } = watched;
    expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches)).toBe(true);
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    // The new field is selected: the inspector comes in and the page narrows to make room.
    await inspector(page).waitFor();
    await settled(page);
    const handle = page.locator('.lamina-design-handle[data-handle="e"]').first();
    const box = await handle.boundingBox();
    expect(Math.round(box?.width ?? 0)).toBeGreaterThanOrEqual(44);
    const [, , width = 0] = await placeOf(widget(page, "text_1"));
    if (box === null) throw new Error("no handle");
    // The targets sit outside the field, so a finger in its middle, even near an edge, moves it.
    const field = await widget(page, "text_1").boundingBox();
    if (field === null) throw new Error("no field");
    const under = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.className ?? "", [
      field.x + field.width - 12,
      field.y + field.height / 2,
    ] as const);
    expect(under).not.toContain("lamina-design-handle");
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 + 40, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    await expect.poll(async () => ((await placeOf(widget(page, "text_1")))[2] ?? 0) > width).toBe(true);
    await changes(page, 2);
    await clean(watched);
  });

  it("passes axe in the dark theme with a field selected and its handles shown", async () => {
    const watched = await design(HELLO, {}, "dark");
    const { page } = watched;
    expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe("dark");
    await pick(page, "Text field");
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    await page.locator(".lamina-design-handle").first().waitFor();
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });
});
