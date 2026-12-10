// Form design's Format, Validation and Calculation sections and its Calculation order dialog
// (Paper P05), in this run's browser with the real mouse and keyboard, over fixtures/forms/
// invoice.pdf: the total's sum is taken away and set again from its two fields, its currency
// changes to euros, and the calculation order moves; filled in Fill & Sign, the total follows, and
// the saved file holds the format, the order and the value, as Lamina PDF and pdf.js read it. On a
// PDF/A file every behaviour control is disabled, with the reason. In tab order mode (P06) two
// clicks on the page put two fields first, the list moves a third, and Use nearby text labels every
// field in turn; Fill & Sign names each control by its label, and the saved file holds the custom
// order and the labels, as pdf.js reads them too. No serious axe violation.

import { readFileSync } from "node:fs";
import { Document, init } from "@laminapdf/sdk";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, selectButton, serious, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const INVOICE = new URL("../../../fixtures/forms/invoice.pdf", import.meta.url);
const PDFA = new URL("../../../fixtures/forms/pdfa-form.pdf", import.meta.url);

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
  const chooser = started(page.waitForEvent("filechooser"));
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
/** The calculation's check box for field `name`. */
const source = (page: Page, name: string) => inspector(page).getByRole("checkbox", { name, exact: true });

/** Selects field `name` on the page and waits for the inspector to show it. */
async function select(page: Page, name: string): Promise<void> {
  await widget(page, name).click();
  await expect.poll(() => inspector(page).getByLabel("Field name").inputValue()).toBe(name);
}

/** Ticks or unticks a calculation's field by its label, as a person does: the drawn box covers the input. */
async function tick(page: Page, name: string, on: boolean): Promise<void> {
  await inspector(page)
    .locator("label")
    .filter({ hasText: new RegExp(`^${name}$`) })
    .click();
  await expect.poll(() => source(page, name).isChecked()).toBe(on);
}

/** Saves (a download, with no pickers) and returns the bytes. */
async function save(page: Page): Promise<Uint8Array> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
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

/** Each field's accessible label as pdf.js reads the saved file, by field name. */
async function pdfjsLabels(bytes: Uint8Array): Promise<Record<string, unknown>> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const labels: Record<string, unknown> = {};
    const annotations = (await (await doc.getPage(1)).getAnnotations()) as {
      fieldName?: string;
      alternativeText?: unknown;
    }[];
    for (const a of annotations) if (a.fieldName !== undefined) labels[a.fieldName] = a.alternativeText;
    return labels;
  } finally {
    await task.destroy();
  }
}

/** Types `text` into the field `name` in Fill & Sign and leaves it with Tab. */
async function enter(page: Page, name: string, text: string): Promise<void> {
  const control = page.getByLabel(name, { exact: true });
  await control.focus();
  await control.fill(text);
  await control.press("Tab");
}

beforeAll(async () => {
  await init({ extract: true });
  browser = await launch();
});

afterAll(async () => {
  await browser?.close();
});

describe(`form design's behaviour settings in ${BROWSER}`, () => {
  it("[cap E.07 web round-trip] gives the total a euro format, and the saved file shows it", async () => {
    const watched = await design(INVOICE);
    const { page } = watched;
    await select(page, "total");
    const panel = inspector(page);
    await expect.poll(() => selectButton(panel, "Show the value as").textContent()).toBe("Number");
    await expect.poll(() => panel.getByLabel("Currency symbol").inputValue()).toBe("$");
    await panel.getByLabel("Currency symbol").fill("€");
    await panel.getByLabel("Currency symbol").press("Enter");
    await panel.getByLabel("Smallest value").fill("0");
    await panel.getByLabel("Smallest value").press("Enter");
    await expect.poll(() => panel.getByLabel("Smallest value").inputValue()).toBe("0");
    expect(await serious(page)).toEqual([]);

    await page.getByRole("button", { name: "Fill & Sign", exact: true }).click();
    await page.getByRole("toolbar", { name: "Fill & Sign tools" }).waitFor();
    await enter(page, "qty1", "2");
    await enter(page, "price1", "3");
    await expect.poll(() => page.getByLabel("total", { exact: true }).textContent()).toContain("€6.00");

    const bytes = await save(page);
    using doc = Document.open(bytes);
    const total = doc.formFields().fields.find((f) => f.name === "total");
    expect(total === undefined ? undefined : doc.fieldBehaviour(total.id)).toMatchObject({
      format: { type: "number", currency: "€", prepend: true },
      validate: { type: "range", min: 0 },
    });
    expect((await pdfjsValues(bytes)).total).toBe("6");
    await clean(watched);
  });

  it("[cap E.08 web round-trip] sets the total's sum again from its fields and moves it in the calculation order", async () => {
    const watched = await design(INVOICE);
    const { page } = watched;
    await select(page, "total");
    const panel = inspector(page);
    await expect.poll(() => selectButton(panel, "Value").textContent()).toBe("Sum of fields");
    await tick(page, "amount1", false);
    await tick(page, "amount2", false);
    // Unticking the last field takes the calculation away, and the choice waits for a field.
    await tick(page, "amount1", true);
    await tick(page, "amount2", true);

    await panel.getByRole("button", { name: "Calculation order…" }).click();
    const dialog = page.getByRole("dialog", { name: "Calculation order" });
    await expect.poll(() => dialog.locator("li").allTextContents()).toEqual(["amount1", "amount2", "total"]);
    await dialog.getByRole("button", { name: "Move amount1 down" }).click();
    await expect.poll(() => dialog.locator("li").allTextContents()).toEqual(["amount2", "amount1", "total"]);
    expect(await serious(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Done" }).first().click();
    await dialog.waitFor({ state: "hidden" });

    const bytes = await save(page);
    using doc = Document.open(bytes);
    const names = new Map(doc.formFields().fields.map((f) => [f.id, f.name]));
    expect(doc.calculationOrder().map((id) => names.get(id))).toEqual(["amount2", "amount1", "total"]);
    await clean(watched);
  });

  it("[cap E.09 web round-trip] [cap L.06 web write] orders the tab stops by clicks and the list, and labels every field from nearby text", async () => {
    const watched = await design(INVOICE);
    const { page } = watched;
    if ((await page.getByRole("tab", { name: "Fields" }).count()) === 0) {
      await page.getByRole("button", { name: "Sidebar" }).click();
    }
    await page.getByRole("tab", { name: "Fields" }).click();
    await toolbar(page).getByRole("button", { name: "Tab order" }).click();
    const stops = page.getByRole("list", { name: "Tab stops" });
    const names = () => stops.locator(".paper-design-stop-name").allTextContents();
    await expect.poll(async () => (await names()).slice(0, 2)).toEqual(["number (no label)", "date (no label)"]);
    await expect.poll(() => toolbar(page).getByText("14 fields have no accessible label").count()).toBe(1);

    // Two clicks on the page: customer.name, then number, come first.
    await widget(page, "customer.name").click();
    await widget(page, "number").click();
    await expect
      .poll(async () => (await names()).slice(0, 3))
      .toEqual(["customer.name (no label)", "number (no label)", "date (no label)"]);
    await expect.poll(() => selectButton(page, "Order on page 1").textContent()).toContain("Custom");

    // The list moves the selected stop: number goes below date.
    await stops.getByRole("button", { name: "Move ‘number (no label)’ down" }).click();
    await expect
      .poll(async () => (await names()).slice(0, 3))
      .toEqual(["customer.name (no label)", "date (no label)", "number (no label)"]);

    // Use nearby text gives customer.name the word beside it, and says what a screen reader will say.
    await stops.getByRole("button", { name: /^customer\.name/ }).click();
    const panel = inspector(page);
    await panel.getByText("Nearby text: ‘Name’").waitFor();
    await panel.getByRole("button", { name: "Use nearby text" }).click();
    await expect.poll(() => panel.getByLabel("Accessible label").inputValue()).toBe("Name");
    await panel.getByText("Screen readers will say: ‘Name, text field, blank’").waitFor();
    await expect.poll(() => toolbar(page).getByText("13 fields have no accessible label").count()).toBe(1);
    expect(await serious(page)).toEqual([]);

    // The toolbar's count goes to each field without a label in turn; each takes its nearby text.
    const labels = ["Name"];
    const count = toolbar(page).getByRole("button", { name: /no accessible label$/ });
    for (let left = 13; left > 0; left--) {
      await count.click();
      await panel.getByRole("button", { name: "Use nearby text" }).click();
      await expect.poll(() => panel.getByLabel("Accessible label").inputValue()).not.toBe("");
      labels.push(await panel.getByLabel("Accessible label").inputValue());
      if (left > 1) {
        const now = left === 2 ? "1 field has" : `${left - 1} fields have`;
        await expect.poll(() => count.textContent()).toBe(`${now} no accessible label`);
      }
    }
    await expect.poll(() => count.count()).toBe(0);

    // In Fill & Sign each field is a control named by its new label, as a screen reader announces it.
    await page.getByRole("button", { name: "Fill & Sign", exact: true }).click();
    await page.getByRole("toolbar", { name: "Fill & Sign tools" }).waitFor();
    await expect.poll(() => page.getByRole("textbox", { name: "Name", exact: true }).count()).toBe(1);
    const snapshot = await page.locator(".web-viewer").ariaSnapshot();
    for (const label of new Set(labels)) expect(snapshot).toContain(`"${label}"`);

    const bytes = await save(page);
    using doc = Document.open(bytes);
    const fields = doc.formFields().fields;
    const named = new Map(fields.map((f) => [f.id, f.name]));
    expect(fields.find((f) => f.name === "customer.name")?.tooltip).toBe("Name");
    const order = doc.tabOrder(0);
    expect(order.widgets.slice(0, 3).map((w) => named.get(w.field))).toEqual(["customer.name", "date", "number"]);
    expect(fields.filter((f) => (f.tooltip ?? "") === "")).toEqual([]);
    expect((await pdfjsLabels(bytes))["customer.name"]).toBe("Name");
    await clean(watched);
  });

  it("disables every behaviour control on a PDF/A file, and says why", async () => {
    const watched = await design(PDFA);
    const { page } = watched;
    await select(page, "name");
    const panel = inspector(page);
    const why = panel.getByText("This file is PDF/A, which doesn't allow formats, validation or calculations.");
    await expect.poll(() => why.isVisible()).toBe(true);
    await expect.poll(() => selectButton(panel, "Show the value as").isDisabled()).toBe(true);
    await expect.poll(() => panel.getByLabel("Smallest value").isDisabled()).toBe(true);
    await expect.poll(() => selectButton(panel, "Value").isDisabled()).toBe(true);
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });
});
