// Redact mode (Paper G08), in this run's browser, with no file pickers, so a save is a download.
// Redact opens from Edit's toolbar with the Review tab and the status bar's note; Mark text marks
// a line dragged across, Mark area a box, and Mark for redaction on the selection's toolbar marks
// what is selected. Accept and Reject set each mark's state, the preview covers the accepted mark's
// text in a solid box and locks the marks while it is on, and the saved file, opened again, still
// has the marks with their states. Nothing here is removed: the marks are annotations.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Browser, Download, Locator, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { launch } from "./browser.ts";
import { load, serious, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const TEXT_LINE = new URL("../../../fixtures/redaction/text-line.pdf", import.meta.url);
const PAGE = '.lamina-page[data-page-index="0"]';

/** The reader at 1400 × 900 with `file` (a path) open and its text read. */
async function reader(file: string): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    {
      script: () => {
        Reflect.deleteProperty(window, "showOpenFilePicker");
        Reflect.deleteProperty(window, "showSaveFilePicker");
        // Marks carry the name comments do, when one is set.
        localStorage.setItem("lamina.comment.author", "Ada");
      },
      arg: undefined,
    } as never,
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 900 }, bypassCSP: true, permissions: [] },
  );
  const { page } = watched;
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(file);
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.locator(`${PAGE} .lamina-text-layer span`).first().waitFor();
  return watched;
}

/** Opens Redact from Edit's toolbar. */
async function openRedact(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).getByRole("button", { name: "Redact", exact: true }).click();
  await page.getByRole("toolbar", { name: "Redact tools" }).waitFor();
}

const tools = (page: Page) => page.getByRole("toolbar", { name: "Redact tools" });
const review = (page: Page) => page.locator(".paper-redact-review");

/** Where `text` is drawn in page 1's text layer, in the viewport: the box of its letters. */
function textBox(page: Page, text: string): Promise<{ x: number; y: number; width: number; height: number }> {
  return page.evaluate(
    ([selector, wanted]) => {
      for (const span of document.querySelectorAll(selector)) {
        const node = span.firstChild;
        const at = node?.textContent?.indexOf(wanted) ?? -1;
        if (node === null || at < 0) continue;
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at + wanted.length);
        const r = range.getBoundingClientRect();
        return { x: r.x, y: r.y, width: r.width, height: r.height };
      }
      throw new Error(`no ${wanted} on page 1`);
    },
    [`${PAGE} .lamina-text-layer span`, text] as const,
  );
}

/** A drag from (`x0`, `y0`) to (`x1`, `y1`) in the viewport. */
async function drag(page: Page, x0: number, y0: number, x1: number, y1: number): Promise<void> {
  await page.mouse.move(x0, y0);
  await page.mouse.down();
  await page.mouse.move(x1, y1, { steps: 6 });
  await page.mouse.up();
}

/** The box of `locator` in the viewport. */
async function box(locator: Locator): Promise<{ x: number; y: number; width: number; height: number }> {
  const found = await locator.boundingBox();
  if (found === null) throw new Error("not shown");
  return found;
}

/** How many marks the layer draws on page 1. */
const marks = (page: Page) => page.locator(`${PAGE} .web-redact-mark`);

/** Saves (a download, with no pickers) and returns a copy of it, kept once the page closes. */
async function save(page: Page): Promise<string> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "Download", exact: true }).click();
  const copy = join(mkdtempSync(join(tmpdir(), "lamina-redact-")), "text-line.pdf");
  writeFileSync(copy, readFileSync(await (await download).path()));
  return copy;
}

beforeAll(async () => {
  browser = await launch();
});

afterAll(async () => {
  await browser?.close();
});

describe("redact", () => {
  it("marks text and an area, accepts and rejects them, previews, and keeps the marks through a save", async () => {
    const watched = await reader(TEXT_LINE.pathname);
    const { page } = watched;
    await openRedact(page);
    // The Review tab opens, empty, and the status bar says what saving does.
    await expect.poll(() => review(page).getByText("Nothing marked yet").isVisible()).toBe(true);
    await page.getByRole("button", { name: /Saving now keeps the marks only/ }).waitFor();

    // Mark text: a drag across the first secret.
    await tools(page).getByRole("button", { name: "Mark text", exact: true }).click();
    const first = await textBox(page, "SECRET-text-1");
    await drag(page, first.x + 1, first.y + first.height / 2, first.x + first.width - 1, first.y + first.height / 2);
    await expect.poll(() => marks(page).count(), { timeout: 20_000 }).toBe(1);
    await expect.poll(() => tools(page).getByText("1 mark · nothing removed yet").isVisible()).toBe(true);
    await review(page)
      .getByRole("button", { name: /Accept “.*SECRET-text-1/ })
      .waitFor();

    // Mark area: a box in an empty part of the page.
    await tools(page).getByRole("button", { name: "Mark area", exact: true }).click();
    // Below both lines, where the page has nothing.
    const below = await textBox(page, "SECRET-text-2");
    await drag(page, below.x, below.y + 80, below.x + 160, below.y + 140);
    await expect.poll(() => marks(page).count(), { timeout: 20_000 }).toBe(2);
    // With the keyboard: Enter starts a box on the page in view, and the hint says where it is.
    await page.keyboard.press("Enter");
    await expect
      .poll(() =>
        tools(page)
          .getByText(/^Box \d+, \d+, 144 × 36 pt/)
          .isVisible(),
      )
      .toBe(true);
    await page.keyboard.press("Shift+ArrowRight");
    await expect
      .poll(() =>
        tools(page)
          .getByText(/^Box \d+, \d+, 144 × 36 pt/)
          .isVisible(),
      )
      .toBe(true);
    await page.keyboard.press("Escape");
    await expect.poll(() => review(page).getByText("0 accepted · 2 to review · 0 rejected").isVisible()).toBe(true);

    // Accept the text, reject the area.
    await review(page)
      .getByRole("button", { name: /Accept “.*SECRET-text-1/ })
      .click();
    await review(page).getByRole("button", { name: "Reject Area", exact: true }).click();
    await expect.poll(() => review(page).getByText("1 accepted · 0 to review · 1 rejected").isVisible()).toBe(true);
    expect(
      await review(page).getByRole("button", { name: "Reject Area", exact: true }).getAttribute("aria-pressed"),
    ).toBe("true");
    // A rejected mark stays on the page, dashed and muted: its state is in its name too.
    await page.locator(`${PAGE} .web-redact-mark[data-review="rejected"]`).waitFor();

    // Preview: the accepted mark's text is under a solid box, and the marks are locked.
    await tools(page).getByRole("button", { name: "Preview result", exact: true }).click();
    await page.getByText("Preview of the accepted marks.").waitFor();
    const fill = page.locator(`${PAGE} .web-redact-fill`).first();
    await fill.waitFor({ timeout: 20_000 });
    const covered = await box(fill);
    const secret = await textBox(page, "SECRET-text-1");
    const middle = { x: secret.x + secret.width / 2, y: secret.y + secret.height / 2 };
    expect(middle.x).toBeGreaterThanOrEqual(covered.x - 1);
    expect(middle.x).toBeLessThanOrEqual(covered.x + covered.width + 1);
    expect(middle.y).toBeGreaterThanOrEqual(covered.y - 1);
    expect(middle.y).toBeLessThanOrEqual(covered.y + covered.height + 1);
    expect(await review(page).getByRole("button", { name: "Reject Area", exact: true }).isDisabled()).toBe(true);
    // The second secret was never marked: nothing covers it.
    expect(await page.locator(`${PAGE} .web-redact-fill`).count()).toBe(1);
    expect(await serious(page)).toEqual([]);
    await tools(page).getByRole("button", { name: "Preview result", exact: true }).click();

    // Saved and opened again, the marks are there with their states.
    const path = await save(page);
    await watched.page.close();
    const again = await reader(path);
    await openRedact(again.page);
    await expect
      .poll(() => review(again.page).getByText("1 accepted · 0 to review · 1 rejected").isVisible(), {
        timeout: 20_000,
      })
      .toBe(true);
    expect(await marks(again.page).count()).toBe(2);
    await again.page.close();
  });

  it("marks the selected text from the selection's toolbar", async () => {
    const { page } = await reader(TEXT_LINE.pathname);
    const second = await textBox(page, "SECRET-text-2");
    await drag(
      page,
      second.x + 1,
      second.y + second.height / 2,
      second.x + second.width - 1,
      second.y + second.height / 2,
    );
    await page
      .getByRole("toolbar", { name: "Text selection" })
      .getByRole("button", { name: "Mark for redaction" })
      .click();
    await tools(page).waitFor({ timeout: 20_000 });
    await expect.poll(() => marks(page).count(), { timeout: 20_000 }).toBe(1);
    await review(page)
      .getByRole("button", { name: /Accept “.*SECRET-text-2/ })
      .waitFor();
    // The inspector shows the mark and says nothing is removed.
    const inspector = page.getByRole("complementary", { name: "Redaction mark" });
    await inspector.getByText("Marked, not removed.").waitFor();
    // The Comments panel never lists a mark, nor finds the text under it.
    await page.getByRole("button", { name: "Comment", exact: true }).click();
    await page.getByRole("button", { name: "Comments", exact: true }).click();
    const comments = page.getByRole("complementary", { name: "Comments" });
    await comments.waitFor();
    // The file has no comments but the mark, so the panel has nothing to list or search.
    await comments
      .getByText(/no comments/i)
      .first()
      .waitFor();
    expect(await comments.locator(".paper-comment-thread").count()).toBe(0);
    expect(await comments.textContent()).not.toContain("SECRET-text-2");
    // Back in Redact, the mark goes.
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page
      .getByRole("toolbar", { name: "Edit tools" })
      .getByRole("button", { name: "Redact", exact: true })
      .click();
    await marks(page).first().click();
    await inspector.getByRole("button", { name: "Delete mark" }).click();
    await expect.poll(() => marks(page).count()).toBe(0);
    await page.close();
  });

  it("marks an area with the keyboard alone: Mark area, then Enter, arrows and Enter", async () => {
    const { page } = await reader(TEXT_LINE.pathname);
    await openRedact(page);
    const area = tools(page).getByRole("button", { name: "Mark area", exact: true });
    await area.focus();
    await page.keyboard.press("Enter");
    // The page takes the keys at once: Enter starts the box rather than turning the tool off.
    await page.keyboard.press("Enter");
    await expect
      .poll(() =>
        tools(page)
          .getByText(/^Box \d+, \d+, 144 × 36 pt/)
          .isVisible(),
      )
      .toBe(true);
    await page.keyboard.press("Alt+ArrowRight");
    await page.keyboard.press("Enter");
    await expect.poll(() => marks(page).count(), { timeout: 20_000 }).toBe(1);
    await page.close();
  });
});
