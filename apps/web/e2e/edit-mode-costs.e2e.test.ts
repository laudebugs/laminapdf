// What one edit in Edit mode costs the reader (todo E19a), counted rather than timed, so the PR lane
// can hold it (ADR 0018 tier 11: no gate on a duration). A rectangle is drawn on page 1 of a
// 30-page file, once straight after the file opens and once after the view has scrolled through
// it, and the page counts what the edit set off until the worker has been quiet for a while: the
// calls the page sent the document worker, by method, and React's commits and the renders of the
// reader's root component, through the shared probe (@laminapdf/test-utils/edit-mode-probe). The
// counts are today's; each todo of round E19 that lowers one changes it here, with the reason.

import { Builder, init } from "@laminapdf/sdk";
import {
  type EditCosts,
  installEditModeProbe,
  markCosts,
  readCosts,
  workersQuiet,
} from "@laminapdf/test-utils/edit-mode-probe";
import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { launch } from "./browser.ts";
import { clean, load, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;

/** The file's page count: enough that a scroll reads many more pages than the one edited. */
const PAGES = 30;
/** US Letter's width in points. */
const WIDTH = 612;
/**
 * How long the worker must be quiet before an edit counts as settled, in ms: longer than Edit
 * mode's 800 ms wait before it reads the objects the file drew (READ_AFTER_MS in
 * packages/content/src/controller.ts), so those reads are counted too.
 */
const QUIET_MS = 1500;

/** `PAGES` US Letter pages, each with a filled box near its top: something on every page to read. */
function pages(): Buffer {
  using b = new Builder();
  for (let i = 0; i < PAGES; i++) {
    const page = b.page("Letter");
    page
      .surface()
      .fillColor([0.2, 0.4, 0.6])
      .path((p) => p.rect([72, 72, 200, 40]))
      .fill();
    page.finish();
  }
  using doc = b.finish();
  return Buffer.from(doc.save());
}

/** The reader with the 30-page file open in Edit mode, counting. */
async function editing(): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    { script: installEditModeProbe, arg: [] },
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1000 } },
  );
  const { page } = watched;
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles({ name: "thirty.pdf", mimeType: "application/pdf", buffer: pages() });
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  await settled(page);
  return watched;
}

/** Waits until the workers have been quiet for `QUIET_MS`. */
const settled = (page: Page) => workersQuiet(page, QUIET_MS);

/**
 * Draws a rectangle on page `index` (zero-based) by a drag, and counts what it set off until the
 * worker settles: the edit itself, its redraw and every read that follows it.
 */
async function drawAndCount(page: Page, index: number, expectedChanges: number): Promise<EditCosts> {
  const sheet = page.locator(`.lamina-page[data-page-index="${index}"]`);
  await sheet.scrollIntoViewIfNeeded();
  await settled(page);
  const box = await sheet.boundingBox();
  if (box === null) throw new Error(`page ${index + 1} isn't shown`);
  const scale = box.width / WIDTH;
  const toolbar = page.getByRole("toolbar", { name: "Edit tools" });
  await toolbar.getByRole("button", { name: "Choose shape", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Rectangle" }).click();
  await markCosts(page);
  const from = { x: box.x + 300 * scale, y: box.y + 300 * scale };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 60 * scale, from.y + 40 * scale, { steps: 6 });
  await page.mouse.up();
  const text = expectedChanges === 1 ? "1 unsaved change" : `${expectedChanges} unsaved changes`;
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toBe(text);
  await settled(page);
  return readCosts(page);
}

/**
 * Scrolls the view a screen at a time to the end of the file and back to the top, so Edit mode has
 * read every page. The viewer mounts only the pages near the view, so the view itself is scrolled.
 */
async function scrollThrough(page: Page): Promise<void> {
  const viewer = page.locator(".lamina-viewer").first();
  for (;;) {
    const atEnd = await viewer.evaluate((element) => {
      element.scrollBy({ top: element.clientHeight });
      return element.scrollTop + element.clientHeight >= element.scrollHeight - 1;
    });
    await settled(page);
    if (atEnd) break;
  }
  await viewer.evaluate((element) => element.scrollTo({ top: 0 }));
  await page.locator('.lamina-page[data-page-index="0"]').waitFor();
}

describe("what one edit in Edit mode costs", () => {
  beforeAll(async () => {
    await init();
    browser = await launch();
  });

  afterAll(async () => {
    await browser.close();
  });

  it("counts the worker calls and React's renders one rectangle sets off, before and after a scroll through the file", {
    timeout: 180_000,
  }, async () => {
    const watched = await editing();
    const { page } = watched;
    const fresh = await drawAndCount(page, 0, 1);
    await scrollThrough(page);
    const scrolled = await drawAndCount(page, 0, 2);
    // The figures go to the log first, so a run that fails below still says what it measured.
    console.log(`E19a edit costs: ${JSON.stringify({ fresh, scrolled })}`);
    // The edit itself: one call, whatever was read before it.
    expect(fresh.calls.applyEdit).toBe(1);
    expect(scrolled.calls.applyEdit).toBe(1);
    // The rest are ceilings at what main sets off today (2026-12-08), so nothing grows unseen;
    // the todo that lowers one lowers its ceiling here.
    // Edit mode reads the added objects and what the file drew on every page it has read, after
    // every edit: 31 and 30 reads once the 30 pages were seen, against 3 and 2 on a fresh file.
    // E19b reads only the edited page.
    expect(scrolled.calls.addedObjects ?? 0).toBeLessThanOrEqual(31);
    expect(scrolled.calls.contentObjects ?? 0).toBeLessThanOrEqual(30);
    expect(fresh.calls.addedObjects ?? 0).toBeLessThanOrEqual(3);
    expect(fresh.calls.contentObjects ?? 0).toBeLessThanOrEqual(2);
    // Each page in view reads its links again after an edit, whichever page changed: no todo
    // aims at this; it fell from 14 to 8 with the root's fewer draws.
    expect(Math.max(fresh.calls.pageLinks ?? 0, scrolled.calls.pageLinks ?? 0)).toBeLessThanOrEqual(8);
    // React: the reader's root draws only for what it shows. A session's first edit starts the
    // session and leaves the first unsaved change, one draw each; a later edit changes neither.
    // An edit commits 12 times at most (13 in WebKit).
    expect(Math.max(fresh.commits, scrolled.commits)).toBeLessThanOrEqual(13);
    expect(fresh.appRenders).toBeLessThanOrEqual(2);
    expect(scrolled.appRenders).toBeLessThanOrEqual(1);
    // The top bar draws for what it shows: the edit's busy state, then the unsaved count (and on a
    // session's first edit, the session's start); before E19e it drew with the root, 6 and 5 times.
    // The rail shows nothing an edit changes.
    expect(fresh.barRenders.topBar).toBeLessThanOrEqual(3);
    expect(scrolled.barRenders.topBar).toBeLessThanOrEqual(2);
    expect(Math.max(fresh.barRenders.leftRail, scrolled.barRenders.leftRail)).toBe(0);
    await clean(watched);
  });
});
