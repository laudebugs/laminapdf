// A form's own rules while it is filled (Paper P02, E8 plan §2.3), over fixtures/forms/scripts.pdf, in
// this run's browser with no file pickers. A date is written in its format when the field is left; an
// entry the field refuses shows its message, is never kept, and is asked about before a save; a total
// follows its inputs and one undo takes back both; and the notice names the scripts Lamina PDF skipped.
// No script runs: a dialog from one would fail the test.

import { readFileSync } from "node:fs";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, serious, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const SCRIPTS = new URL("../../../fixtures/forms/scripts.pdf", import.meta.url);

/** The reader, wide, with the scripts form open in Fill & Sign and its controls drawn. */
async function fill(): Promise<Watched & { dialogs: string[] }> {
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
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 900 }, bypassCSP: true },
  );
  const { page } = watched;
  // A script that ran would alert, print or prompt: none may.
  const dialogs: string[] = [];
  page.on("dialog", (d) => {
    dialogs.push(d.message());
    void d.dismiss();
  });
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(SCRIPTS.pathname);
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Fill & Sign", exact: true }).click();
  await page.getByRole("toolbar", { name: "Fill & Sign tools" }).waitFor();
  await page.locator(".lamina-form-field").first().waitFor({ timeout: 20_000 });
  return Object.assign(watched, { dialogs });
}

/** The field control named `name`. */
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });

/** The message under a field. */
const message = (page: Page) => page.locator(".lamina-form-note-problem");

/** The top bar's Undo. */
const undo = (page: Page) => page.locator(".paper-top-bar").getByRole("button", { name: /^Undo/ });

/** Opens the rail's Fields tab and answers its list. */
async function fieldsTab(page: Page) {
  if ((await page.getByRole("tab", { name: "Fields" }).count()) === 0) {
    await page.getByRole("button", { name: "Sidebar" }).click();
  }
  await page.getByRole("tab", { name: "Fields" }).click();
  return page.getByRole("navigation", { name: "Fields" });
}

/** Saves (a download, with no pickers) and returns the bytes. */
async function save(page: Page): Promise<Uint8Array> {
  const download: Promise<Download> = page.waitForEvent("download");
  await page.getByRole("button", { name: "Download", exact: true }).click();
  return new Uint8Array(readFileSync(await (await download).path()));
}

/** Each field's value as pdf.js reads the saved file, by field name. */
async function pdfjsValues(bytes: Uint8Array): Promise<Record<string, unknown>> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const values: Record<string, unknown> = {};
    const annotations = (await (await doc.getPage(1)).getAnnotations()) as {
      fieldName?: string;
      fieldValue?: unknown;
    }[];
    for (const a of annotations)
      if (a.fieldName !== undefined && !(a.fieldName in values)) values[a.fieldName] = a.fieldValue;
    return values;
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

describe(`formatted input, validation and calculated fields (${BROWSER})`, () => {
  it("[cap E.05 web round-trip] writes a date in its format on leaving the field, and keeps the plain value in the file", async () => {
    const watched = await fill();
    const { page } = watched;
    const due = field(page, "due");
    // Shown as its format writes it, plain while it is edited.
    await expect.poll(() => due.inputValue()).toBe("November 18, 2026");
    await due.focus();
    expect(await due.inputValue()).toBe("11/18/2026");
    await due.fill("1/2/2027");
    await due.press("Tab");
    await expect.poll(() => due.inputValue()).toBe("January 2, 2027");
    // A number field has a numeric keyboard, takes no letters, and draws right-aligned.
    const price = field(page, "price");
    expect(await price.getAttribute("inputmode")).toBe("decimal");
    await price.focus();
    await price.fill("");
    await price.pressSequentially("12ab3");
    expect(await price.inputValue()).toBe("123");
    await price.press("Escape");
    const values = await pdfjsValues(await save(page));
    expect(values.due).toBe("1/2/2027");
    expect(watched.dialogs).toEqual([]);
    await clean(watched);
  });

  it("[cap E.07 web read] shows an invalid entry's message, keeps the last valid value, and asks before a save drops it", async () => {
    const watched = await fill();
    const { page } = watched;
    const due = field(page, "due");
    await due.focus();
    await due.fill("13/45/2027");
    await due.press("Tab");
    await message(page).waitFor();
    expect(await message(page).textContent()).toBe("Enter a date, like November 3, 2026.");
    expect(await message(page).getAttribute("role")).toBe("alert");
    expect(await due.getAttribute("aria-invalid")).toBe("true");
    expect(await due.getAttribute("aria-describedby")).toBe(await message(page).getAttribute("id"));
    expect(await due.inputValue()).toBe("13/45/2027");
    await expect.poll(() => page.locator(".paper-form-required").textContent()).toContain("1 field needs attention");
    const rows = await fieldsTab(page);
    await expect.poll(() => rows.getByRole("link", { name: /due/ }).textContent()).toContain("Check date");
    expect(await serious(page)).toEqual([]);
    // The range of a price.
    const price = field(page, "price");
    await price.focus();
    await price.fill("20000");
    await price.press("Tab");
    await expect.poll(() => message(page).allTextContents()).toContain("Enter a number from 0 to 10000.");
    await price.focus();
    await price.fill("99");
    await price.press("Tab");
    await expect.poll(() => message(page).count()).toBe(1);
    // Saving asks, naming the field; Go to field leaves everything as it is.
    await page.getByRole("button", { name: "Download", exact: true }).click();
    const ask = page.getByRole("alertdialog", { name: "Save without an answer that isn’t valid?" });
    await ask.waitFor();
    expect(await ask.textContent()).toContain("1 answer isn’t valid and won’t be saved: due.");
    expect(await serious(page)).toEqual([]);
    await ask.getByRole("button", { name: "Go to field" }).click();
    await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("due");
    // Escape puts the last valid value back and takes the message away.
    await due.press("Escape");
    await expect.poll(() => message(page).count()).toBe(0);
    await expect.poll(() => due.inputValue()).toBe("November 18, 2026");
    expect(await due.getAttribute("aria-invalid")).toBeNull();
    // An invalid entry again: Save without it keeps the valid answers only.
    await due.focus();
    await due.fill("nonsense");
    await due.press("Tab");
    await message(page).waitFor();
    const download: Promise<Download> = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download", exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Save without it" }).click();
    const values = await pdfjsValues(new Uint8Array(readFileSync(await (await download).path())));
    expect([values.due, values.price]).toEqual(["11/18/2026", "99"]);
    expect(watched.dialogs).toEqual([]);
    await clean(watched);
  });

  it("[cap E.08 web read] works a total out from its inputs in the same undo step as the change", async () => {
    const watched = await fill();
    const { page } = watched;
    const total = field(page, "total");
    expect(await total.evaluate((el) => el.tagName)).toBe("OUTPUT");
    const caption = await total.getAttribute("aria-describedby");
    expect(await page.locator(`[id="${caption}"]`).textContent()).toBe("Calculated: price and qty multiplied");
    const qty = field(page, "qty");
    await qty.focus();
    await qty.fill("4");
    await qty.press("Tab");
    await expect.poll(() => total.textContent()).toBe("Σ$4,938.00");
    await undo(page).click();
    await expect.poll(() => qty.inputValue()).toBe("3");
    await expect.poll(() => total.textContent()).toBe("Σ");
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });

  it("[cap E.07 web read] lists every skipped script with its field in the notice and its Details, and runs none", async () => {
    const watched = await fill();
    const { page } = watched;
    const notice = page.getByRole("region", { name: "Scripts" });
    await notice.waitFor();
    const text = (await notice.textContent()) ?? "";
    expect(text).toContain("This form has scripts.");
    expect(text).toContain("handled 32 of 43 scripts natively");
    for (const name of ["custom", "twice", "unknown", "doubled"]) expect(text).toContain(name);
    expect(await serious(page)).toEqual([]);
    await notice.getByRole("button", { name: "Details" }).click();
    const panel = page.getByRole("dialog", { name: "Scripts in this form" });
    await panel.waitFor();
    await expect.poll(() => panel.getByRole("cell", { name: "Skipped", exact: true }).count()).toBe(11);
    expect(await panel.getByRole("cell", { name: "Handled", exact: true }).count()).toBe(32);
    expect(await serious(page)).toEqual([]);
    await panel.getByRole("button", { name: "Done" }).click();
    await notice.getByRole("button", { name: "Dismiss notice" }).click();
    await expect.poll(() => notice.count()).toBe(0);
    expect(watched.dialogs).toEqual([]);
    await clean(watched);
  });
});
