// A form's own rules while it is filled (Paper P02, E8 plan §2.3), over fixtures/forms/scripts.pdf, in
// this run's browser with no file pickers. A date is written in its format when the field is left; an
// entry the field refuses shows its message, is never kept, and is asked about before a save; a total
// follows its inputs and one undo takes back both; and the notice names the scripts Lamina PDF skipped.
// No script runs: a dialog from one would fail the test.

import { readFileSync } from "node:fs";
import { Document, init } from "@laminapdf/sdk";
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
  await init({ extract: true });
  browser = await launch();
});

afterAll(async () => {
  await browser?.close();
});

/** Each field's stored value in `bytes`, by name, as Lamina PDF reads the file. */
function storedValues(bytes: Uint8Array): {
  values: Record<string, unknown>;
  formatOf: (name: string) => unknown;
  calculated: ReadonlySet<string>;
} {
  using doc = Document.open(bytes);
  const { fields } = doc.formFields();
  const values = Object.fromEntries(fields.map((f) => [f.name, f.value]));
  const formats = Object.fromEntries(fields.map((f) => [f.name, doc.fieldBehaviour(f.id).format]));
  const calculated = new Set(fields.filter((f) => doc.fieldBehaviour(f.id).calculate).map((f) => f.name));
  return { values, formatOf: (name) => formats[name], calculated };
}

/** Types `text` into the field `name` and leaves it with Tab. */
async function enter(page: Page, name: string, text: string): Promise<void> {
  const control = field(page, name);
  await control.focus();
  await control.fill(text);
  await control.press("Tab");
}

/** The alert note under a field has `role="alert"`: a screen reader says it. */
/**
 * Records the text of every element that comes into the page with `role="alert"`, which is what a
 * screen reader says. The message holds the role only until the field is redrawn (#886), so it is
 * caught as it arrives rather than read afterwards. Returns a read of what has been seen.
 */
async function watchAlerts(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const seen: string[] = [];
    Reflect.set(window, "__alerts", seen);
    const alertsIn = (node: Node): string[] =>
      node instanceof HTMLElement && node.getAttribute("role") === "alert" ? [node.textContent ?? ""] : [];
    new MutationObserver((records) => {
      seen.push(...records.flatMap((r) => [...r.addedNodes].flatMap(alertsIn)));
    }).observe(document.body, { childList: true, subtree: true });
  });
  return () => page.evaluate(() => Reflect.get(window, "__alerts") as string[]);
}

describe(`formatted input, validation and calculated fields (${BROWSER})`, () => {
  it("[cap E.05 web round-trip] writes a date in its format on leaving the field; the saved file keeps the format and changes only that field", async () => {
    const watched = await fill();
    const { page } = watched;
    const due = field(page, "due");
    // Shown as its format writes it, plain while it is edited.
    await expect.poll(() => due.inputValue()).toBe("November 18, 2026");
    expect(await serious(page)).toEqual([]);
    await due.focus();
    expect(await due.inputValue()).toBe("11/18/2026");
    expect(await serious(page)).toEqual([]);
    await due.fill("1/2/2027");
    await due.press("Tab");
    await expect.poll(() => due.inputValue()).toBe("January 2, 2027");
    const before = storedValues(new Uint8Array(readFileSync(SCRIPTS.pathname)));
    const after = storedValues(await save(page));
    expect(after.values.due).toEqual({ type: "text", value: "1/2/2027" });
    expect(after.formatOf("due")).toEqual(before.formatOf("due"));
    expect(after.formatOf("due")).toMatchObject({ type: "date", pattern: "mmmm d, yyyy" });
    const changed = Object.keys(after.values).filter(
      (n) => !after.calculated.has(n) && JSON.stringify(after.values[n]) !== JSON.stringify(before.values[n]),
    );
    // Totals the form works out may follow the change; no other input differs.
    expect(changed).toEqual(["due"]);
    expect(watched.dialogs).toEqual([]);
    await clean(watched);
  });

  it("filters a number field's keystrokes and asks for a numeric keyboard", async () => {
    const watched = await fill();
    const { page } = watched;
    const price = field(page, "price");
    expect(await price.getAttribute("inputmode")).toBe("decimal");
    await price.focus();
    await price.fill("");
    await price.pressSequentially("1#2a.3!.4");
    expect(await price.inputValue()).toBe("12.34");
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });

  it("[cap E.07 web read] shows a refused date's message, counts it, and keeps the last valid value", async () => {
    const watched = await fill();
    const { page } = watched;
    const due = field(page, "due");
    const alerts = await watchAlerts(page);
    await enter(page, "due", "13/45/2027");
    await message(page).waitFor();
    expect(await message(page).textContent()).toBe("Enter a date, like November 3, 2026.");
    await expect.poll(alerts).toContain("Enter a date, like November 3, 2026.");
    expect(await due.getAttribute("aria-invalid")).toBe("true");
    expect(await due.getAttribute("aria-describedby")).toBe(await message(page).getAttribute("id"));
    expect(await due.inputValue()).toBe("13/45/2027");
    await expect.poll(() => page.locator(".paper-form-required").textContent()).toContain("1 field needs attention");
    const rows = await fieldsTab(page);
    await expect.poll(() => rows.getByRole("link", { name: /due/ }).textContent()).toContain("Check date");
    expect(await serious(page)).toEqual([]);
    // Nothing was kept: Escape puts the value the file has back, and the message goes.
    await due.focus();
    await due.press("Escape");
    await expect.poll(() => message(page).count()).toBe(0);
    await expect.poll(() => due.inputValue()).toBe("November 18, 2026");
    expect(await due.getAttribute("aria-invalid")).toBeNull();
    await clean(watched);
  });

  it("[cap E.07 web read] announces each new refusal as an alert, even one worded like the last", async () => {
    const watched = await fill();
    const { page } = watched;
    const alerts = await watchAlerts(page);
    const count = async () => (await alerts()).length;
    await enter(page, "due", "nonsense");
    await expect.poll(count).toBe(1);
    // A second refusal of the same field, with the same words, is a new alert.
    await enter(page, "due", "99/99/9999");
    await expect.poll(count).toBe(2);
    await clean(watched);
  });

  it("[cap E.07 web read] says a price's range", async () => {
    const watched = await fill();
    const { page } = watched;
    await enter(page, "price", "20000");
    await expect.poll(() => message(page).allTextContents()).toContain("Enter a number from 0 to 10000.");
    await clean(watched);
  });

  it("[cap E.07 web read] asks before a save drops a refused answer, and Go to field leaves it as it is", async () => {
    const watched = await fill();
    const { page } = watched;
    // A valid answer gives the file something to save.
    await enter(page, "price", "99");
    await enter(page, "due", "13/45/2027");
    await message(page).waitFor();
    await page.getByRole("button", { name: "Download", exact: true }).click();
    const ask = page.getByRole("alertdialog", { name: "Save without an answer that isn’t valid?" });
    await ask.waitFor();
    expect(await ask.textContent()).toContain("1 answer isn’t valid and won’t be saved: due.");
    expect(await serious(page)).toEqual([]);
    await ask.getByRole("button", { name: "Go to field" }).click();
    await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("due");
    expect(await field(page, "due").inputValue()).toBe("13/45/2027");
    await clean(watched);
  });

  it("[cap E.07 web read] saves without a refused answer when told to: the file keeps the valid ones", async () => {
    const watched = await fill();
    const { page } = watched;
    await enter(page, "price", "99");
    await enter(page, "due", "nonsense");
    await message(page).waitFor();
    const download: Promise<Download> = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download", exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Save without it" }).click();
    const values = await pdfjsValues(new Uint8Array(readFileSync(await (await download).path())));
    expect([values.due, values.price]).toEqual(["11/18/2026", "99"]);
    expect(watched.dialogs).toEqual([]);
    await clean(watched);
  });

  it("[cap E.07 web read] asks before closing the file with a refused answer, then drops it", async () => {
    const watched = await fill();
    const { page } = watched;
    await enter(page, "due", "13/45/2027");
    await message(page).waitFor();
    await page.getByRole("button", { name: "Close scripts.pdf" }).click();
    const ask = page.getByRole("alertdialog", { name: "Close without an answer that isn’t valid?" });
    await ask.waitFor();
    // Go to field keeps the file open.
    await ask.getByRole("button", { name: "Go to field" }).click();
    await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("due");
    await page.getByRole("button", { name: "Close scripts.pdf" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Close without it" }).click();
    await page.getByRole("button", { name: "Choose a file" }).waitFor();
    // Nothing of the refused answer was kept: the file, opened again, has the date it had.
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("button", { name: "Choose a file" }).click();
    await (await chooser).setFiles(SCRIPTS.pathname);
    await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
    await page.getByRole("button", { name: "Fill & Sign", exact: true }).click();
    await expect.poll(() => field(page, "due").inputValue()).toBe("November 18, 2026");
    expect(await message(page).count()).toBe(0);
    await clean(watched);
  });

  it("[cap E.08 web read] works a total out from its inputs in the same undo step as the change", async () => {
    const watched = await fill();
    const { page } = watched;
    const total = field(page, "total");
    expect(await total.evaluate((el) => el.tagName)).toBe("OUTPUT");
    const caption = await total.getAttribute("aria-describedby");
    expect(await page.locator(`[id="${caption}"]`).textContent()).toBe("Calculated: price and qty multiplied");
    expect(await serious(page)).toEqual([]);
    const qty = field(page, "qty");
    await qty.focus();
    await qty.fill("4");
    await qty.press("Tab");
    await expect.poll(() => total.textContent()).toBe("Σ$4,938.00");
    expect(await serious(page)).toEqual([]);
    await undo(page).click();
    await expect.poll(() => qty.inputValue()).toBe("3");
    await expect.poll(() => total.textContent()).toBe("Σ");
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });

  it("lists every skipped script with its field in the notice and its Details, and runs none", async () => {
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
