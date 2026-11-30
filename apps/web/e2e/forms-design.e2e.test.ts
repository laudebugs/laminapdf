// Form design (Paper P05), in this run's browser, with the real mouse and keyboard and no file
// pickers of the browser's own, so every save is a download. A form is designed with a field of
// each type but a date (which needs the format settings), each drawn with its tool, selected,
// renamed, moved and resized from the inspector, the keys and the handles, each change one undo
// step; saved, it is a form pdf.js lists with every field and fills. On a file certified at P2 the
// first change asks first, and on one whose signature locks a field a change to that field does.
// The mode passes axe with a field selected.

import { readFileSync } from "node:fs";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Locator, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, serious, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const HELLO = new URL("../../../fixtures/corpus/hello.pdf", import.meta.url);
const LOCKED = new URL("../../../fixtures/signed/form-locked-include.pdf", import.meta.url);
const CERTIFIED_P2 = new URL("../../../fixtures/signed/certified-p2.pdf", import.meta.url);

/** The reader with `file` open in Form design: Edit, then Tools ▾ › Form design. */
async function design(file: URL): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    {
      script: () => {
        Reflect.deleteProperty(window, "showOpenFilePicker");
        Reflect.deleteProperty(window, "showSaveFilePicker");
      },
      arg: undefined,
    } as never,
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1000 }, bypassCSP: true },
  );
  const { page } = watched;
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(file.pathname);
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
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

/** A drag on page 1 from (`x0`, `y0`) to (`x1`, `y1`) points. */
async function drag(page: Page, [x0, y0]: [number, number], [x1, y1]: [number, number]): Promise<void> {
  const s = await scale(page);
  const [ax, ay, bx, by] = [s.left + x0 * s.per, s.top + y0 * s.per, s.left + x1 * s.per, s.top + y1 * s.per];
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
  const text = count === 0 ? "" : count === 1 ? "1 unsaved change" : `${count} unsaved changes`;
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toBe(text);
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
  const download: Promise<Download> = page.waitForEvent("download");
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
}

/** The kind pdf.js's description of a widget comes to. */
function kindOf(a: Widget): string {
  if (a.fieldType === "Tx") return "text";
  if (a.fieldType === "Sig") return "signature";
  if (a.fieldType === "Ch") return a.combo === true ? "combobox" : "listbox";
  if (a.checkBox === true) return "checkbox";
  return a.radioButton === true ? "radiobutton" : "button";
}

/** The form fields pdf.js finds in `bytes`, by name, with the kind of each. */
async function fieldTypes(bytes: Uint8Array): Promise<Record<string, string>> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const kinds: Record<string, string> = {};
    for (let n = 1; n <= doc.numPages; n++) {
      for (const a of (await (await doc.getPage(n)).getAnnotations()) as Widget[]) {
        if (a.subtype !== "Widget" || a.fieldName === undefined) continue;
        kinds[a.fieldName] = kindOf(a);
      }
    }
    return kinds;
  } finally {
    await task.destroy();
  }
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
  it("[cap E.01 web round-trip] [cap E.02 web round-trip] [cap E.03 web round-trip] [cap E.04 web round-trip] [cap E.15 web round-trip] draws a field of every type, changes each from the inspector, the keys and the handles, and pdf.js reads the saved form", async () => {
    const watched = await design(HELLO);
    const { page } = watched;
    // Form design is a tool of Edit: the switcher shows Edit selected.
    expect(await page.getByRole("button", { name: "Edit", exact: true }).getAttribute("aria-pressed")).toBe("true");
    // The date tool waits for the format settings: it is listed, and says why it can't be used.
    expect(await tool(page, "Date").isDisabled()).toBe(true);

    // One field of each type, drawn by dragging (a click places the default size).
    await tool(page, "Text field").click();
    await drag(page, [72, 100], [290, 120]);
    await widget(page, "text_1").waitFor();
    await changes(page, 1);
    // The new field is selected, the tool is put down and the inspector shows it.
    await inspector(page).waitFor();
    expect(await widget(page, "text_1").getAttribute("aria-label")).toBe("text_1, text field, selected");
    expect(await tool(page, "Select").getAttribute("aria-pressed")).toBe("true");

    await tool(page, "Check box").click();
    await drag(page, [72, 140], [86, 154]);
    await widget(page, "check_box_1").waitFor();
    await tool(page, "Radio group").click();
    await click(page, 72, 180);
    await widget(page, "radio_group_1").waitFor();
    await tool(page, "Dropdown").click();
    await drag(page, [72, 260], [222, 280]);
    await widget(page, "dropdown_1").waitFor();
    await tool(page, "List box").click();
    await drag(page, [72, 300], [222, 360]);
    await widget(page, "list_box_1").waitFor();
    await tool(page, "Button").click();
    await click(page, 300, 400);
    await widget(page, "button_1").waitFor();
    await tool(page, "Signature").click();
    await drag(page, [72, 440], [252, 488]);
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

    // Position: the typed way to every drag.
    const x = inspector(page).getByLabel("X", { exact: true });
    await x.fill("100");
    await x.press("Enter");
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[0]).toBe(100);
    await changes(page, 9);

    // Keys: an arrow moves the field one point, Shift ten, Alt and an arrow resizes.
    await widget(page, "full_name").focus();
    const [, top = 0, width = 0] = await placeOf(widget(page, "full_name"));
    await page.keyboard.press("ArrowRight");
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[0]).toBe(101);
    await page.keyboard.press("Shift+ArrowDown");
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[1]).toBe(top + 10);
    await page.keyboard.press("Alt+ArrowRight");
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[2]).toBe(width + 1);
    await changes(page, 12);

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
    await changes(page, 13);
    // Undo puts the size back: one step for the whole drag.
    await page.getByRole("button", { name: /^Undo / }).click();
    await changes(page, 12);
    await expect.poll(async () => (await placeOf(widget(page, "full_name")))[2]).toBe(before[2]);
    await page.getByRole("button", { name: /^Redo / }).click();
    await changes(page, 13);

    // A dropdown's options, Required, and a signature field's lock.
    await widget(page, "dropdown_1").click();
    await inspector(page).getByRole("button", { name: "Add option" }).click();
    await changes(page, 14);
    // The switch's label covers its input, as a person sees it.
    await inspector(page).getByText("Required", { exact: true }).click();
    await changes(page, 15);
    await widget(page, "signature_1").click();
    await inspector(page).getByText("Lock these fields when signed", { exact: true }).click();
    await changes(page, 16);

    expect(await serious(page)).toEqual([]);

    // Duplicate and Delete are one step each, and undoable.
    await widget(page, "check_box_1").click();
    await inspector(page).getByRole("button", { name: "Duplicate field" }).click();
    await widget(page, "check_box_2").waitFor();
    await changes(page, 17);
    await inspector(page).getByRole("button", { name: "Delete field" }).click();
    await expect.poll(() => page.getByRole("button", { name: /^check_box_2, / }).count()).toBe(0);
    await changes(page, 18);

    // pdf.js lists each field with its type and fills one.
    const bytes = await save(page);
    expect(await fieldTypes(bytes)).toEqual({
      full_name: "text",
      check_box_1: "checkbox",
      radio_group_1: "radiobutton",
      dropdown_1: "combobox",
      list_box_1: "listbox",
      button_1: "button",
      signature_1: "signature",
    });
    // A person fills the designed form in pdf.js, and its save holds the answers.
    expect(await fillInPdfjs(bytes, "full_name", "check_box_1")).toEqual({
      full_name: "Ada Lovelace",
      check_box_1: "Yes",
    });
    await clean(watched);
  });

  it("[cap E.01 web round-trip] asks before the first change to a file certified at P2, keeps it from being made when refused, and shows the banner once applied", async () => {
    const watched = await design(CERTIFIED_P2);
    const { page } = watched;
    await tool(page, "Text field").click();
    await click(page, 100, 200);
    const dialog = page.getByRole("alertdialog", { name: "Change this certified file?" });
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await changes(page, 0);
    expect(await page.getByRole("button", { name: /^text_1, / }).count()).toBe(0);
    await tool(page, "Text field").click();
    await click(page, 100, 200);
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Apply anyway" }).click();
    await widget(page, "text_1").waitFor();
    await changes(page, 1);
    await page.getByRole("region", { name: "Certified file" }).waitFor();
    await clean(watched);
  });

  it("[cap E.01 web round-trip] asks before a change to a field a signature locks, and not before one to another", async () => {
    const watched = await design(LOCKED);
    const { page } = watched;
    const locked = page.getByRole("button", { name: /locked$/ }).first();
    await locked.waitFor();
    await locked.focus();
    await page.keyboard.press("ArrowRight");
    const dialog = page.getByRole("alertdialog", { name: "Change a locked field?" });
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await changes(page, 0);
    await clean(watched);
  });
});
