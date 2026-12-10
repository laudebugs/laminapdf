// Detect fields (Paper P07), in this run's browser, with the real mouse and keyboard on flat forms
// from the labelled set. Suggestions are outlined and listed but not in the file: leaving with
// some not reviewed asks first, and the file is as it was. Accept all on this page makes every
// field as one undo step, and the saved form has them where the original form had its fields, and
// fills in pdf.js. A suggestion is accepted, edited, rejected and restored from the list and the
// inspector and from the keys, and three check boxes are grouped as one radio group. The review
// passes axe.

import { readFileSync } from "node:fs";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, selectButton, selectOption, serious, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const UNDERLINED = new URL("../../../fixtures/forms/flat/underlined.pdf", import.meta.url);
const UNDERLINED_LABELS = new URL("../../../fixtures/forms/flat/underlined.labels.json", import.meta.url);
const APPLICATION = new URL("../../../fixtures/forms/flat/application.pdf", import.meta.url);

/** The reader with `file` open in Form design, with no file pickers of the browser's own. */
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
const list = (page: Page) => page.getByRole("list", { name: "Suggested fields" });
const inspector = (page: Page) => page.getByRole("complementary", { name: "Field" });
/** The outlines of the suggestions not yet reviewed. */
const outlines = (page: Page) => page.locator(".lamina-design-suggestion");

/** Detect fields, then the list once detection is done; resolves the number of rows. */
async function detect(page: Page): Promise<number> {
  await toolbar(page).getByRole("button", { name: "Detect fields", exact: true }).click();
  await list(page).waitFor({ timeout: 30_000 });
  return list(page).getByRole("listitem").count();
}

/** The count of unsaved changes the top bar says, once it says `count`. */
async function changes(page: Page, count: number): Promise<void> {
  const text = count === 0 ? /^(No unsaved changes)?$/ : new RegExp(`^${count} unsaved changes?$`);
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toMatch(text);
}

/** Saves (a download, with no pickers) and returns the bytes. */
async function save(page: Page): Promise<Uint8Array> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "Download", exact: true }).click();
  return new Uint8Array(readFileSync(await (await download).path()));
}

/** Each widget pdf.js finds on page 1 of `bytes`: its field's name and type and its box, [x0, y0, x1, y1] from the page's top-left. */
async function pdfjsWidgets(bytes: Uint8Array): Promise<{ name: string; type: string; box: number[]; id: string }[]> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const page = await doc.getPage(1);
    const top = page.view[3] ?? 0;
    const annotations = (await page.getAnnotations()) as {
      subtype: string;
      fieldName?: string;
      fieldType?: string;
      rect?: number[];
      id: string;
    }[];
    return annotations
      .filter((a) => a.subtype === "Widget" && a.fieldName !== undefined)
      .map((a) => {
        const [x0 = 0, y0 = 0, x1 = 0, y1 = 0] = a.rect ?? [];
        return { name: a.fieldName ?? "", type: a.fieldType ?? "", box: [x0, top - y1, x1, top - y0], id: a.id };
      });
  } finally {
    await task.destroy();
  }
}

/** How much boxes `a` and `b` overlap: their intersection over their union. */
function overlap(a: readonly number[], b: readonly number[]): number {
  const [ax0 = 0, ay0 = 0, ax1 = 0, ay1 = 0] = a;
  const [bx0 = 0, by0 = 0, bx1 = 0, by1 = 0] = b;
  const w = Math.max(0, Math.min(ax1, bx1) - Math.max(ax0, bx0));
  const h = Math.max(0, Math.min(ay1, by1) - Math.max(ay0, by0));
  const area = (r: readonly number[]) => ((r[2] ?? 0) - (r[0] ?? 0)) * ((r[3] ?? 0) - (r[1] ?? 0));
  return (w * h) / (area(a) + area(b) - w * h);
}

/** Fills text field `name` in pdf.js, saves from it, and reads back what the saved file holds there. */
async function fillInPdfjs(bytes: Uint8Array, name: string, value: string): Promise<unknown> {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 });
  const doc = await task.promise;
  try {
    const page = await doc.getPage(1);
    const annotations = (await page.getAnnotations()) as { fieldName?: string; id: string }[];
    for (const a of annotations) if (a.fieldName === name) doc.annotationStorage.setValue(a.id, { value });
    const saved = await doc.saveDocument();
    const again = getDocument({ data: saved.slice(), verbosity: 0 });
    const reopened = await again.promise;
    try {
      const read = (await (await reopened.getPage(1)).getAnnotations()) as {
        fieldName?: string;
        fieldValue?: unknown;
      }[];
      return read.find((a) => a.fieldName === name)?.fieldValue;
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

describe(`Detect fields (${BROWSER})`, () => {
  it("outlines and lists suggestions without adding them, and leaving with some not reviewed asks first and keeps the file as it was", async () => {
    const watched = await design(UNDERLINED);
    const { page } = watched;
    const rows = await detect(page);
    expect(rows).toBeGreaterThan(0);
    expect(await outlines(page).count()).toBe(rows);
    await page.getByText("Suggested fields for this flat form.").waitFor();
    await toolbar(page)
      .getByText(new RegExp(`^Page 1: ${rows} suggestions · 0 accepted · 0 rejected$`))
      .waitFor();
    // The field tools pause while suggestions are reviewed.
    expect(await toolbar(page).getByRole("button", { name: "Text field", exact: true }).count()).toBe(0);
    // The first suggestion is in the inspector, saying why it is there.
    await inspector(page).getByText("Why lamina suggests it").waitFor();
    await changes(page, 0);
    expect(await serious(page)).toEqual([]);

    await toolbar(page).getByRole("button", { name: "Done", exact: true }).click();
    const asked = page.getByRole("alertdialog", { name: `${rows} suggestions not reviewed. Leave them?` });
    await asked.waitFor();
    await asked.getByRole("button", { name: "Keep reviewing" }).click();
    expect(await list(page).count()).toBe(1);
    await toolbar(page).getByRole("button", { name: "Done", exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Leave them" }).click();
    await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
    expect(await outlines(page).count()).toBe(0);
    await changes(page, 0);
    await clean(watched);
  });

  it("accepts every suggestion on the page as one step, where the original form had its fields, and pdf.js fills them", async () => {
    const watched = await design(UNDERLINED);
    const { page } = watched;
    const rows = await detect(page);
    await toolbar(page).getByRole("button", { name: "Accept all on this page" }).click();
    await changes(page, 1);
    await toolbar(page)
      .getByText(new RegExp(`^Page 1: ${rows} suggestions · ${rows} accepted · 0 rejected$`))
      .waitFor();
    expect(await outlines(page).count()).toBe(0);
    // One undo takes every field back, and the suggestions are to review again.
    await page.getByRole("button", { name: /^Undo / }).click();
    await changes(page, 0);
    await expect.poll(() => outlines(page).count()).toBe(rows);
    await page.getByRole("button", { name: /^Redo / }).click();
    await changes(page, 1);
    await expect.poll(() => outlines(page).count()).toBe(0);

    const bytes = await save(page);
    await clean(watched);
    const widgets = await pdfjsWidgets(bytes);
    const labels = JSON.parse(readFileSync(UNDERLINED_LABELS, "utf8")) as {
      pages: { fields: { name: string; rect: number[] }[] }[];
    };
    const original = labels.pages[0]?.fields ?? [];
    // Every field the original form had is matched by a new one over it.
    const unmatched = original.filter((f) => !widgets.some((w) => overlap(w.box, f.rect) >= 0.5)).map((f) => f.name);
    expect([widgets.length, unmatched]).toEqual([rows, []]);
    const first = widgets.find((w) => w.type === "Tx");
    expect(first === undefined ? undefined : await fillInPdfjs(bytes, first.name, "Ada Lovelace")).toBe("Ada Lovelace");
  });

  it("accepts, edits, rejects and restores a suggestion from the list and the inspector, and groups check boxes as one radio group", async () => {
    const watched = await design(APPLICATION);
    const { page } = watched;
    const rows = await detect(page);
    const first = list(page).getByRole("listitem").first();
    const title = (await first.locator(".paper-design-row-name").textContent()) ?? "";

    // Reject hides the outline; Restore brings it back.
    const shown = await outlines(page).count();
    await first.getByRole("button", { name: `Reject ${title}` }).click();
    await first.getByText("Rejected").waitFor();
    expect(await outlines(page).count()).toBe(shown - 1);
    await first.getByRole("button", { name: "Restore" }).click();
    await first.getByRole("button", { name: `Accept ${title}` }).waitFor();

    // The inspector renames it and makes it a date field before Accept makes it, as one step.
    await first.locator("[data-suggestion-row]").click();
    const name = inspector(page).getByRole("textbox", { name: "Field name" });
    await name.fill("applicant_since");
    await name.press("Enter");
    await selectOption(inspector(page), "Field type", "Date");
    expect(await selectButton(inspector(page), "Date format").textContent()).toBe("mm/dd/yyyy");
    await inspector(page).getByRole("button", { name: "Accept", exact: true }).click();
    await changes(page, 1);
    await first.getByText("Accepted").waitFor();
    await page.getByRole("button", { name: /^applicant_since, text field/ }).waitFor();

    // From the keyboard: ↓ moves along the rows and Delete rejects the row with the focus.
    const second = list(page).getByRole("listitem").nth(1);
    await second.locator("[data-suggestion-row]").click();
    await page.keyboard.press("ArrowDown");
    const third = list(page).getByRole("listitem").nth(2).locator("[data-suggestion-row]");
    await expect.poll(() => third.getAttribute("aria-current")).toBe("true");
    await page.keyboard.press("Delete");
    await list(page).getByRole("listitem").nth(2).getByText("Rejected").waitFor();

    // On the page, with a field selected: Enter on an outline shows its suggestion and keeps the
    // focus there, and Delete rejects the suggestion, not the field.
    await page.getByRole("button", { name: /^applicant_since, text field/ }).click();
    const fourth = list(page).getByRole("listitem").nth(3);
    const id = (await fourth.locator("[data-suggestion-row]").getAttribute("data-suggestion-row")) ?? "";
    const outline = page.locator(`[data-suggestion="${id}"]`);
    await outline.focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => fourth.locator("[data-suggestion-row]").getAttribute("aria-current")).toBe("true");
    expect(await outline.evaluate((el) => el === document.activeElement)).toBe(true);
    await page.keyboard.press("Delete");
    await fourth.getByText("Rejected").waitFor();
    await changes(page, 1);
    await page.getByRole("button", { name: /^applicant_since, text field/ }).waitFor();

    // The mailing check boxes side by side are offered as one choice; grouping them makes one radio group.
    const hint = page.locator(".paper-design-suggest-hint");
    await hint.getByText("‘Newsletter’, ‘Events’ and 1 more look like one choice.").waitFor();
    await hint.getByRole("button", { name: "Group as one radio group" }).click();
    await expect.poll(() => list(page).getByRole("listitem").count()).toBe(rows - 2);
    expect(await hint.count()).toBe(0);
    await list(page).getByText("Radio group · 3").nth(1).waitFor();
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });
});
