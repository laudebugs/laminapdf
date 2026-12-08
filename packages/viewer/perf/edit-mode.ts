// Edit mode in the built reader (todo E19a): what a person feels while editing, which the viewer's
// own scenarios can't show, because they drive the bare viewer with Edit mode off. The harness
// serves the reader's production build (`apps/web/dist`, from `cargo xtask web build`) beside its
// own page, opens the 100-page fixture in it as a person does (the file picker), turns Edit mode
// on and drives it with the real pointer. The probe (@laminapdf/test-utils/edit-mode-probe) sees
// the page's worker calls and React's commits and records frames; the reader carries no test code.
//
// Every figure here is report-only: a frame time depends on the runner, and the counted figures
// are asserted in the reader's e2e suite (apps/web/e2e/edit-mode-costs.e2e.test.ts) instead.

import { Buffer } from "node:buffer";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  type EditCosts,
  installEditModeProbe,
  markCosts,
  readCosts,
  startFrames,
  stopFrames,
  workersQuiet,
} from "@laminapdf/test-utils/edit-mode-probe";
import type { BrowserContext, Page } from "playwright";
import { logoPng } from "./fixtures.ts";

/** A drag or a hover sweep: the frames while the pointer moved. */
export interface PointerFigures {
  /** The median time between frames, in ms. */
  readonly frameP50Ms: number;
  /** The 95th percentile time between frames, in ms. */
  readonly frameP95Ms: number;
  /** Tasks over 50 ms, or null where the browser can't count them (Firefox, WebKit). */
  readonly longTasks: number | null;
  /** The `pointermove` events the page received, so a browser that coalesces moves differently shows. */
  readonly pointerMoves: number;
}

/** Edit mode's figures in one browser (`BrowserResult["editMode"]`). */
export interface EditModeResult {
  /** A rectangle the person added, dragged across the page. */
  readonly dragAdded: PointerFigures;
  /** The page's "Page 1" heading, which the file already had, dragged across the page. */
  readonly dragOriginal: PointerFigures;
  /** The pointer swept across the page's text with the Edit text tool on. */
  readonly hoverEditText: PointerFigures;
  /**
   * From the pointer's release to the last worker answer the edit set off (its redraw and the
   * reads after it), for a rectangle drawn: the median of the first five edits.
   */
  readonly editMs: number;
  /** The same for the twentieth edit in a row. */
  readonly twentiethEditMs: number;
  /** The same for a rectangle drawn after a 2 MB picture was placed. */
  readonly afterPictureMs: number;
  /** The same after 50 pages were scrolled through in Edit mode. */
  readonly afterScrollMs: number;
  /** What the first edit set off: the worker calls by method and React's commits. */
  readonly firstEdit: EditCosts;
}

/** The file every scenario edits: 100 A4 pages of text, "Page N" at the top of each. */
const FIXTURE = "hundred";
/** A4's width in points: the fixture's page width. */
const WIDTH = 595;
/** Where the fixture's "Page 1" heading sits, in points from the page's top-left. */
const HEADING: Point = [70, 66];
/** How long the workers must be quiet before an edit counts as settled, in ms: longer than Edit mode's 800 ms wait before it reads the objects the file drew. */
const QUIET_MS = 1500;
/** A drag's pointer moves, about one a frame. */
const DRAG_STEPS = 60;
const STEP_MS = 16;
/** Edits in a row: the first five give the median, the last the twentieth edit's figure. */
const EDITS = 20;
/** The placed picture's side in pixels: noise, so about 2 MB of PNG. */
const PICTURE_SIDE = 816;
/** Pages scrolled through in Edit mode before an edit. */
const SCROLLED_PAGES = 50;

type Point = readonly [x: number, y: number];

function percentile(values: readonly number[], p: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? Number.NaN;
}

/** The reader with the fixture open in Edit mode, the probe installed and the workers quiet. */
async function editing(context: BrowserContext, readerUrl: string, fixtures: URL): Promise<Page> {
  const page = await context.newPage();
  await page.addInitScript(installEditModeProbe);
  await page.goto(readerUrl);
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose a file" }).click();
  const buffer = readFileSync(new URL(`${FIXTURE}.pdf`, fixtures));
  await (await chooser).setFiles({ name: `${FIXTURE}.pdf`, mimeType: "application/pdf", buffer });
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 60_000 });
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  await workersQuiet(page, QUIET_MS);
  return page;
}

/** The viewport position of `point` (in points from page `index`'s top-left), the page scrolled into view. */
async function on(page: Page, [x, y]: Point, index = 0): Promise<{ x: number; y: number }> {
  const sheet = page.locator(`.lamina-page[data-page-index="${index}"]`);
  await sheet.scrollIntoViewIfNeeded();
  const box = await sheet.boundingBox();
  if (box === null) throw new Error(`page ${index + 1} isn't shown`);
  const scale = box.width / WIDTH;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

const tool = (page: Page, name: string) =>
  page.getByRole("toolbar", { name: "Edit tools" }).getByRole("button", { name, exact: true }).click();

/** Waits until the top bar counts `count` unsaved changes. */
async function changes(page: Page, count: number): Promise<void> {
  const text = count === 1 ? "1 unsaved change" : `${count} unsaved changes`;
  await page.locator(".paper-top-bar-save-state", { hasText: text }).waitFor({ timeout: 60_000 });
}

/** Moves the pointer from `from` to `to` in `DRAG_STEPS` moves about a frame apart, pressed or not. */
async function sweep(page: Page, from: { x: number; y: number }, to: { x: number; y: number }, pressed: boolean) {
  await page.mouse.move(from.x, from.y);
  if (pressed) await page.mouse.down();
  for (let step = 1; step <= DRAG_STEPS; step++) {
    const t = step / DRAG_STEPS;
    await page.mouse.move(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
    await page.waitForTimeout(STEP_MS);
  }
  if (pressed) await page.mouse.up();
}

/** The frames of one `sweep`. */
async function framesOf(page: Page, move: () => Promise<void>): Promise<PointerFigures> {
  await startFrames(page);
  await move();
  const { frameMs, longTasks, pointerMoves } = await stopFrames(page);
  return { frameP50Ms: percentile(frameMs, 0.5), frameP95Ms: percentile(frameMs, 0.95), longTasks, pointerMoves };
}

/**
 * Draws a rectangle at `at` (points, 60 by 40) on page `index` with the Shape tool, as the
 * `count`th change, and returns what it set off once the workers are quiet.
 */
async function drawRectangle(page: Page, at: Point, count: number, index = 0): Promise<EditCosts> {
  await tool(page, "Choose shape");
  await page.getByRole("menuitemradio", { name: "Rectangle" }).click();
  const from = await on(page, at, index);
  const to = await on(page, [at[0] + 60, at[1] + 40], index);
  await markCosts(page);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 6 });
  await page.mouse.up();
  await changes(page, count);
  await workersQuiet(page, QUIET_MS);
  return readCosts(page);
}

/** The time `drawRectangle` reports, failing loudly when the probe saw no answer after the release. */
function settledMs(costs: EditCosts, what: string): number {
  if (costs.releaseToLastAnswerMs === null) throw new Error(`${what}: no worker answer came after the release`);
  return costs.releaseToLastAnswerMs;
}

/** Twenty rectangles in a row on page 1, in a grid so none is drawn over another. */
async function edits(page: Page): Promise<{ first: EditCosts; editMs: number; twentiethEditMs: number }> {
  const runs: EditCosts[] = [];
  for (let i = 0; i < EDITS; i++) {
    const at: Point = [80 + (i % 5) * 90, 120 + Math.floor(i / 5) * 60];
    runs.push(await drawRectangle(page, at, i + 1));
  }
  const [first] = runs;
  const last = runs.at(-1);
  if (first === undefined || last === undefined) throw new Error("no edit was made");
  const firstFive = runs.slice(0, 5).map((run, i) => settledMs(run, `edit ${i + 1}`));
  return { first, editMs: percentile(firstFive, 0.5), twentiethEditMs: settledMs(last, `edit ${EDITS}`) };
}

/** A rectangle drawn, then pressed and dragged across the page. */
async function dragAdded(page: Page): Promise<PointerFigures> {
  await drawRectangle(page, [100, 400], 1);
  await tool(page, "Select");
  const from = await on(page, [130, 420]);
  const to = await on(page, [430, 600]);
  const figures = await framesOf(page, () => sweep(page, from, to, true));
  await changes(page, 2);
  return figures;
}

/** The "Page 1" heading pressed until Edit mode has read it and picks it, then dragged. */
async function dragOriginal(page: Page): Promise<PointerFigures> {
  await tool(page, "Select");
  const heading = await on(page, HEADING);
  const picked = page.getByRole("complementary", { name: "Page content" }).getByRole("heading").first();
  for (let tries = 0; !(await picked.isVisible()); tries++) {
    if (tries === 30) throw new Error("Edit mode never picked the page's heading");
    await page.mouse.click(heading.x, heading.y);
    await page.waitForTimeout(500);
  }
  const to = await on(page, [HEADING[0] + 300, HEADING[1] + 400]);
  const figures = await framesOf(page, () => sweep(page, heading, to, true));
  await changes(page, 1);
  return figures;
}

/** The pointer swept down the page's text, unpressed, with Edit text on: it outlines each line. */
async function hoverEditText(page: Page): Promise<PointerFigures> {
  await tool(page, "Edit text");
  const from = await on(page, [100, 100]);
  const to = await on(page, [500, 740]);
  return framesOf(page, () => sweep(page, from, to, false));
}

/** A 2 MB picture placed from the file picker, then a rectangle drawn. */
async function afterPicture(page: Page): Promise<number> {
  const chooser = page.waitForEvent("filechooser");
  await tool(page, "Image");
  const buffer = Buffer.from(logoPng(PICTURE_SIDE));
  await (await chooser).setFiles({ name: "noise.png", mimeType: "image/png", buffer });
  await changes(page, 1);
  await workersQuiet(page, QUIET_MS);
  return settledMs(await drawRectangle(page, [300, 700], 2), "the edit after the picture");
}

/** The view scrolled through 50 pages, a page at a time, then back to page 1, and a rectangle drawn. */
async function afterScroll(page: Page): Promise<number> {
  for (let index = 1; index <= SCROLLED_PAGES; index++) {
    await page.locator(`.lamina-page[data-page-index="${index}"]`).scrollIntoViewIfNeeded();
    await page.waitForTimeout(STEP_MS * 5);
  }
  await workersQuiet(page, QUIET_MS);
  return settledMs(await drawRectangle(page, [300, 300], 1), "the edit after the scroll");
}

/**
 * Every Edit mode scenario against the reader served at `readerUrl`, each on a page of its own
 * (`fixtures` is where the harness's PDFs are).
 */
export async function editMode(context: BrowserContext, readerUrl: string, fixtures: URL): Promise<EditModeResult> {
  const fresh = async <T>(scenario: (page: Page) => Promise<T>): Promise<T> => {
    const page = await editing(context, readerUrl, fixtures);
    try {
      return await scenario(page);
    } finally {
      await page.close();
    }
  };
  const { first, editMs, twentiethEditMs } = await fresh(edits);
  return {
    dragAdded: await fresh(dragAdded),
    dragOriginal: await fresh(dragOriginal),
    hoverEditText: await fresh(hoverEditText),
    editMs,
    twentiethEditMs,
    afterPictureMs: await fresh(afterPicture),
    afterScrollMs: await fresh(afterScroll),
    firstEdit: first,
  };
}

/** The reader's production build, which `cargo xtask web build` writes. */
export const READER_DIST = fileURLToPath(new URL("../../../apps/web/dist/", import.meta.url));
