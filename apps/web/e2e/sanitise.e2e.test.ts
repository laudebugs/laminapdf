// Sanitise document… (Paper G07), in this run's browser, with no file pickers, so every save is a
// download. The dialog opens from the More menu and the palette, looks through the file, and lists
// what each category holds; a preset ticks its categories and the button's count follows. Removing
// everything shows the report, which exports as JSON with object numbers and counts and none of the
// document's text; the saved file, opened again, has nothing hidden left to remove. Each screen
// passes axe, and on a phone the dialog and the report are sheets.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { env } from "node:process";
import type { Browser, Download, Locator, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { launch } from "./browser.ts";
import {
  clean,
  fromProtect,
  load,
  selectButton,
  selectOption,
  serious,
  started,
  still,
  type Watched,
} from "./reader.ts";

const origin = inject("origin");
/** Where screenshots go, when asked for (LAMINA_PDF_E2E_SHOTS=<dir>). */
const SHOTS = env.LAMINA_PDF_E2E_SHOTS;
let browser: Browser;
const HIDDEN = new URL("../../../fixtures/sanitise/hidden-everything.pdf", import.meta.url);
const SIGNED = new URL("../../../fixtures/signed/approval.pdf", import.meta.url);
/** The markers `tools/fixtures/sanitise.py` writes into what the sanitiser removes. */
const MARKERS = /SENTINEL-[A-Z]+-7f3a|LAMINA-OCR-7f3a/;

/** The reader at `width` × 900, with no file open; it opens and saves through file inputs and downloads. */
function emptyReader(width = 1400): Promise<Watched> {
  return load(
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
    { ignoreHTTPSErrors: true, viewport: { width, height: 900 }, bypassCSP: true, permissions: [] },
  );
}

/** The reader at `width` × 900 with `file` (a path) open. */
async function reader(file: string, width = 1400): Promise<Watched> {
  const watched = await emptyReader(width);
  const { page } = watched;
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(file);
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  return watched;
}

/** A screenshot of the page, when screenshots were asked for. */
async function shot(page: Page, name: string): Promise<void> {
  if (SHOTS === undefined) return;
  await still(page);
  await page.screenshot({ path: `${SHOTS}/sanitise-${name}.png` });
}

/** Opens Sanitise document… from More › Protect. */
async function fromMore(page: Page): Promise<Locator> {
  await fromProtect(page, "Sanitise document…");
  return page.getByRole("dialog", { name: "Sanitise document" });
}

/** Opens Sanitise document… from the palette. */
async function fromPalette(page: Page): Promise<Locator> {
  await page.keyboard.press("ControlOrMeta+K");
  await page.keyboard.type("Sanitise document");
  // The command comes with the editing code the reader loads once a file is open: until then the
  // palette says no command matches, and Enter runs nothing. A person presses Enter on the row.
  await page.getByRole("option", { name: /^Sanitise document…/ }).waitFor();
  await page.keyboard.press("Enter");
  return page.getByRole("dialog", { name: "Sanitise document" });
}

/** The checkbox of the category named `name`. */
const category = (dialog: Locator, name: string) => dialog.getByRole("checkbox", { name, exact: true });

/**
 * Ticks or unticks the category named `name` as a person does: a click on its words, which its
 * label holds. Its input is visually hidden, and Firefox and WebKit can't scroll a clipped input
 * into view, so a click forced on the input misses it once the dialog scrolls.
 */
async function toggle(dialog: Locator, name: string): Promise<void> {
  const before = await category(dialog, name).isChecked();
  await dialog.locator(".paper-sanitise-name").getByText(name, { exact: true }).click();
  await expect.poll(() => category(dialog, name).isChecked()).toBe(!before);
}

/** The confirm button, whatever its count. */
const removeButton = (dialog: Locator) => dialog.getByRole("button", { name: /^Remove (\d+ items|1 item)$/ });

/** The count the confirm button names, once the preview of the ticks has given it. */
async function buttonCount(dialog: Locator): Promise<number> {
  await removeButton(dialog).waitFor({ timeout: 20_000 });
  const text = (await removeButton(dialog).textContent()) ?? "";
  return Number(/\d+/.exec(text)?.[0] ?? Number.NaN);
}

/** Saves (a download, with no pickers) and returns where the bytes are. */
async function save(page: Page): Promise<string> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "Download", exact: true }).click();
  return (await download).path();
}

beforeAll(async () => {
  browser = await launch();
});

afterAll(async () => {
  await browser?.close();
});

describe("sanitise", () => {
  it("[cap G.08 web round-trip] [cap G.09 web round-trip] [cap G.10 web round-trip] [cap G.13 web write] sanitises hidden-everything.pdf, reports what went, saves, and finds nothing left once reopened", async () => {
    const watched = await reader(HIDDEN.pathname);
    const { page } = watched;
    const dialog = await fromMore(page);
    await dialog.getByRole("checkbox", { name: "Earlier versions" }).waitFor({ timeout: 30_000 });
    await shot(page, "dialog");
    // Before sharing outside the organisation keeps the comments; earlier versions are always on.
    expect(await selectButton(dialog, "Preset").textContent()).toBe("Before sharing outside the organisation");
    expect(await category(dialog, "Comments and markup").isChecked()).toBe(false);
    expect(await category(dialog, "Attachments").isChecked()).toBe(true);
    expect(await category(dialog, "Earlier versions").isDisabled()).toBe(true);
    const sharing = await buttonCount(dialog);
    // Everything ticks the comments too, and the button counts them once it has read them.
    await selectOption(dialog, "Preset", "Everything");
    expect(await category(dialog, "Comments and markup").isChecked()).toBe(true);
    await expect.poll(() => buttonCount(dialog)).toBeGreaterThan(sharing);
    // Unticking one makes the preset Custom.
    await toggle(dialog, "Attachments");
    expect(await selectButton(dialog, "Preset").textContent()).toBe("Custom");
    await selectOption(dialog, "Preset", "Everything");
    await buttonCount(dialog);
    // A row's items, named by kind, page and object number.
    const show = dialog.getByRole("button", { name: "Show attachments" });
    await show.click();
    expect(await show.getAttribute("aria-expanded")).toBe("true");
    expect(await dialog.getByRole("list", { name: "Attachments" }).textContent()).toMatch(/Embedded file · object \d+/);
    expect(await serious(page)).toEqual([]);
    await shot(page, "dialog-expanded");
    const count = await buttonCount(dialog);
    await removeButton(dialog).click();
    await dialog.waitFor({ state: "hidden", timeout: 30_000 });
    // The report: what went, and the scan after the removal.
    const report = page.getByRole("complementary", { name: "Sanitise report" });
    await report.waitFor();
    expect(await report.getByRole("status").first().textContent()).toContain(
      `${count} items removed. A scan after removal found nothing left in the removed categories.`,
    );
    expect(await report.getByRole("heading", { name: /Attachments/ }).count()).toBe(1);
    expect(await report.getByRole("heading", { name: /Kept/ }).count()).toBe(1);
    expect(await serious(page)).toEqual([]);
    await shot(page, "report");
    // Export report… as JSON: object numbers and counts, no document text.
    const exported: Promise<Download> = started(page.waitForEvent("download"));
    await report.getByRole("button", { name: "Export report…" }).click();
    await page.getByRole("menuitem", { name: "As JSON" }).click();
    const json = readFileSync(await (await exported).path(), "utf8");
    const parsed = JSON.parse(json) as { schema: string; attachments: { object?: number }[]; scan: { left: number } };
    expect([parsed.schema, parsed.scan.left, typeof parsed.attachments[0]?.object]).toEqual([
      "laminapdf.sanitise/1",
      0,
      "number",
    ]);
    expect(json).not.toMatch(MARKERS);
    // Saved and opened again, the file has nothing hidden left to remove.
    const bytes = readFileSync(await save(page));
    expect(bytes.toString("latin1")).not.toMatch(/SENTINEL-[A-Z]+-7f3a/);
    // The download goes with its page: a copy outside it is opened again.
    const saved = join(mkdtempSync(join(tmpdir(), "sanitise-")), "hidden-everything.pdf");
    writeFileSync(saved, bytes);
    await clean(watched);
    const again = await reader(saved);
    const scan = await fromPalette(again.page);
    await scan.getByRole("heading", { name: "Nothing hidden to remove" }).waitFor({ timeout: 30_000 });
    expect(await serious(again.page)).toEqual([]);
    await shot(again.page, "nothing");
    await scan.getByRole("button", { name: "Close", exact: true }).first().click();
    await clean(again);
  });

  it("undoes the removal in one step, which takes the report away", async () => {
    const watched = await reader(HIDDEN.pathname);
    const { page } = watched;
    const dialog = await fromPalette(page);
    await buttonCount(dialog);
    await removeButton(dialog).click();
    const report = page.getByRole("complementary", { name: "Sanitise report" });
    await report.waitFor({ timeout: 30_000 });
    await page.keyboard.press("ControlOrMeta+Z");
    await report.waitFor({ state: "detached" });
    await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent()).toBe("No unsaved changes");
    await clean(watched);
  });

  it("removes only the earlier versions of a signed file as a step of its own, whose undo leaves an edit before it", async () => {
    const watched = await reader(SIGNED.pathname);
    const { page } = watched;
    // An edit first: the sanitise's Undo must never take it back.
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Pages", exact: true }).click();
    await page.getByRole("menuitem", { name: "Rotate page right" }).click();
    await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent()).toBe("1 unsaved change");
    const dialog = await fromMore(page);
    await dialog.getByRole("checkbox", { name: "Earlier versions" }).waitFor({ timeout: 30_000 });
    await selectOption(dialog, "Preset", "Custom");
    for (const name of [
      "Document information and metadata",
      "Attachments",
      "Scripts and actions",
      "Hidden layers and off-page content",
    ]) {
      const box = category(dialog, name);
      if ((await box.isChecked()) && !(await box.isDisabled())) await toggle(dialog, name);
    }
    const remove = dialog.getByRole("button", { name: "Remove signatures and sanitise" });
    await remove.waitFor({ timeout: 20_000 });
    expect(await serious(page)).toEqual([]);
    await shot(page, "signed-history-only");
    await remove.click();
    const report = page.getByRole("complementary", { name: "Sanitise report" });
    await report.waitFor({ timeout: 30_000 });
    await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent()).toBe("2 unsaved changes");
    await shot(page, "signed-history-only-report");
    await page.getByRole("button", { name: "Undo", exact: true }).first().click();
    await report.waitFor({ state: "detached" });
    await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent()).toBe("1 unsaved change");
    await clean(watched);
  });

  it("shows the dialog and the report as sheets on a phone", async () => {
    const watched = await reader(HIDDEN.pathname, 390);
    const { page } = watched;
    const dialog = await fromPalette(page);
    await dialog.getByRole("checkbox", { name: "Earlier versions" }).waitFor({ timeout: 30_000 });
    expect(await dialog.evaluate((d) => d.closest(".paper-sheet") !== null)).toBe(true);
    expect(await serious(page)).toEqual([]);
    await shot(page, "phone-dialog");
    await buttonCount(dialog);
    await removeButton(dialog).click();
    const report = page.getByRole("dialog", { name: "Sanitise report" });
    await report.waitFor({ timeout: 30_000 });
    expect(await serious(page)).toEqual([]);
    await shot(page, "phone-report");
    await clean(watched);
  });

  it("offers to sanitise first from Export… when the file has attachments or scripts", async () => {
    const watched = await reader(HIDDEN.pathname);
    const { page } = watched;
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Export…" }).click();
    const exporting = page.getByRole("dialog", { name: "Export" });
    await exporting.getByText(/This file contains \d+ attachments? and \d+ scripts?\. Sanitise first\?/).waitFor();
    await exporting.getByRole("button", { name: "Sanitise…" }).click();
    await page.getByRole("dialog", { name: "Sanitise document" }).waitFor();
    await clean(watched);
  });

  it("makes the offer when Sanitise document… loads after Export… was chosen", async () => {
    const watched = await emptyReader();
    const { page } = watched;
    // The reader loads Sanitise document… with the rest of the editing once a file is open: hold that
    // back. The chunk is later.ts's (apps/web/src/later.ts); renaming it breaks this pattern.
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(/\/assets\/later-[^/]+\.js$/, async (route) => {
      await held;
      await route.continue();
    });
    const chooser = started(page.waitForEvent("filechooser"));
    await page.getByRole("button", { name: "Choose a file" }).click();
    await (await chooser).setFiles(HIDDEN.pathname);
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Export…" }).click();
    // Export… was chosen while Sanitise document… had yet to load: once it loads, the dialog offers it.
    release();
    const exporting = page.getByRole("dialog", { name: "Export" });
    await exporting.getByText(/This file contains \d+ attachments? and \d+ scripts?\. Sanitise first\?/).waitFor();
    await clean(watched);
  });
});
