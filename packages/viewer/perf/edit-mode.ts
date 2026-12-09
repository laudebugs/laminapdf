// Edit mode in the built reader: what a person feels while editing, which the viewer's
// own scenarios can't show, because they drive the bare viewer with Edit mode off. The harness
// serves the reader's production build (`apps/web/dist`, from `cargo xtask web build`) beside its
// own page, opens the 100-page fixture in it as a person does (the file picker), turns Edit mode
// on and drives it with the real pointer. The probe (@laminapdf/test-utils/edit-mode-probe) sees
// the page's worker calls and React's commits and records frames; the reader carries no test code.
//
// Every figure here is report-only: a frame time depends on the runner, and the counted figures
// are asserted in the reader's e2e suite (apps/web/e2e/edit-mode-costs.e2e.test.ts) instead.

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
import type { Browser, BrowserContext, Page } from "playwright";
import type { PictureName } from "./fixtures.ts";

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
  /** The reads of layout inside `pointermove` handlers, per frame drawn: each can force a layout. */
  readonly layoutReadsPerFrame: number;
}

/** One edit's times from the pointer's release, in ms. */
export interface EditTimes {
  /** To the last render the edit set off: the page drawn as the edit left it. */
  readonly drawnMs: number;
  /**
   * To the last worker answer: also the reads that follow an edit, among them what the file drew,
   * which Edit mode reads 800 ms after an edit (READ_AFTER_MS), so this is never under 800 ms.
   */
  readonly settledMs: number;
}

/** Edit mode's figures in one browser (`BrowserResult["editMode"]`). */
export interface EditModeResult {
  /** A rectangle the person added, dragged across the page. */
  readonly dragAdded: PointerFigures;
  /** The page's "Page 1" heading, which the file already had, scaled by a corner handle across the page. */
  readonly dragOriginal: PointerFigures;
  /** The pointer swept across the page's text with the Edit text tool on. */
  readonly hoverEditText: PointerFigures;
  /** A rectangle drawn: each time's median over the first five edits in a row. */
  readonly edit: EditTimes;
  /** The twentieth edit in a row. */
  readonly twentiethEdit: EditTimes;
  /** A rectangle drawn after a 2 MB picture was placed. */
  readonly afterPicture: EditTimes;
  /** A rectangle drawn after a 20 MB picture was placed. */
  readonly afterLargePicture: EditTimes;
  /** A rectangle drawn on a file that opened repaired, whose every redraw is a full rewrite. */
  readonly repairedEdit: EditTimes;
  /** History's "Opened file" row chosen after twenty edits: twenty steps undone at once. */
  readonly backTwentySteps: EditTimes;
  /** A rectangle drawn after 50 pages were scrolled through in Edit mode. */
  readonly afterScroll: EditTimes;
  /** What the first edit set off: the worker calls by method and React's commits. */
  readonly firstEdit: EditCosts;
}

/** Tall enough for a whole page at the reader's opening zoom, so every point a scenario presses is on screen (as in the reader's e2e suite). */
const VIEWPORT = { width: 1400, height: 1600 } as const;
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
/** The file that opens repaired (fixtures.ts): `hundred` with a broken `startxref`. */
const REPAIRED_FIXTURE = "repaired";
/** Pages scrolled through in Edit mode before an edit. */
const SCROLLED_PAGES = 50;

/** A point on a page, in points from its top-left. */
type Point = readonly [x: number, y: number];
/** A point in the viewport, in CSS pixels: where the mouse goes. */
type ViewportPoint = { readonly x: number; readonly y: number };

const median = (values: readonly number[]) => percentile(values, 0.5);

function percentile(values: readonly number[], p: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? Number.NaN;
}

/** The reader with `fixture` open in Edit mode, the probe installed and the workers quiet. */
async function openInEditMode(
  context: BrowserContext,
  readerUrl: string,
  fixtures: URL,
  fixture: string = FIXTURE,
): Promise<Page> {
  const page = await context.newPage();
  // The probe also removes the File System Access pickers, so the file chooser below opens.
  await page.addInitScript(installEditModeProbe);
  await page.goto(readerUrl);
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose a file" }).click();
  const buffer = readFileSync(new URL(`${fixture}.pdf`, fixtures));
  await (await chooser).setFiles({ name: `${fixture}.pdf`, mimeType: "application/pdf", buffer });
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 60_000 });
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  await workersQuiet(page, QUIET_MS);
  return page;
}

/** The viewport position of `point` (in points from page `index`'s top-left), the page scrolled into view. */
async function viewportPoint(page: Page, [x, y]: Point, index = 0): Promise<ViewportPoint> {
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
async function untilUnsavedChanges(page: Page, count: number): Promise<void> {
  const text = count === 1 ? "1 unsaved change" : `${count} unsaved changes`;
  await page.locator(".paper-top-bar-save-state", { hasText: text }).waitFor({ timeout: 60_000 });
}

/** Moves the pointer from `from` to `to` in `DRAG_STEPS` moves about a frame apart, pressed or not. */
async function sweep(page: Page, from: ViewportPoint, to: ViewportPoint, pressed: boolean) {
  await page.mouse.move(from.x, from.y);
  if (pressed) await page.mouse.down();
  for (let step = 1; step <= DRAG_STEPS; step++) {
    const t = step / DRAG_STEPS;
    await page.mouse.move(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
    await page.waitForTimeout(STEP_MS);
  }
  if (pressed) await page.mouse.up();
}

/** The frames, long tasks and pointer moves while `move` runs. */
async function framesOf(page: Page, move: () => Promise<void>): Promise<PointerFigures> {
  await startFrames(page);
  await move();
  const { frameMs, longTasks, pointerMoves, layoutReadsInMoves } = await stopFrames(page);
  return {
    frameP50Ms: percentile(frameMs, 0.5),
    frameP95Ms: percentile(frameMs, 0.95),
    longTasks,
    pointerMoves,
    layoutReadsPerFrame: frameMs.length === 0 ? 0 : layoutReadsInMoves / frameMs.length,
  };
}

/**
 * Draws a rectangle at `at` (points, 60 by 40) on page `index` with the Shape tool, as the
 * `count`th change, and returns what it set off once the workers are quiet.
 */
async function drawRectangle(page: Page, at: Point, count: number, index = 0): Promise<EditCosts> {
  await tool(page, "Choose shape");
  await page.getByRole("menuitemradio", { name: "Rectangle" }).click();
  const from = await viewportPoint(page, at, index);
  const to = await viewportPoint(page, [at[0] + 60, at[1] + 40], index);
  await markCosts(page);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 6 });
  await page.mouse.up();
  await untilUnsavedChanges(page, count);
  await workersQuiet(page, QUIET_MS);
  return readCosts(page);
}

/** The times `drawRectangle` reports, failing loudly when the probe saw no render or answer after the release. */
function timesOf(costs: EditCosts, what: string): EditTimes {
  const { releaseToLastRenderMs: drawnMs, releaseToLastAnswerMs: settledMs } = costs;
  if (drawnMs === null || settledMs === null)
    throw new Error(`${what}: no render or no answer came back after the release`);
  return { drawnMs, settledMs };
}

/** What twenty edits in a row show: the first's costs, the first five's median and the twentieth. */
interface EditRun {
  readonly firstEditCosts: EditCosts;
  readonly edit: EditTimes;
  readonly twentiethEdit: EditTimes;
}

/** Twenty rectangles in a row on page 1, in a grid so none is drawn over another. */
async function edits(page: Page): Promise<EditRun> {
  const runs: EditCosts[] = [];
  for (let i = 0; i < EDITS; i++) {
    const at: Point = [80 + (i % 5) * 90, 120 + Math.floor(i / 5) * 60];
    runs.push(await drawRectangle(page, at, i + 1));
  }
  const [firstEditCosts] = runs;
  const last = runs.at(-1);
  if (firstEditCosts === undefined || last === undefined) throw new Error("no edit was made");
  const firstFive = runs.slice(0, 5).map((run, i) => timesOf(run, `edit ${i + 1}`));
  const edit = {
    drawnMs: median(firstFive.map((times) => times.drawnMs)),
    settledMs: median(firstFive.map((times) => times.settledMs)),
  };
  return { firstEditCosts, edit, twentiethEdit: timesOf(last, `edit ${EDITS}`) };
}

/** Opens History from More and chooses its "Opened file" row, undoing every edit at once. */
async function backToOpened(page: Page): Promise<EditCosts> {
  await page.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "History" }).click();
  const opened = page.locator('.paper-history-row[data-row="0"]');
  await opened.waitFor();
  await markCosts(page);
  await opened.click();
  await page.locator(".paper-top-bar-save-state", { hasText: "No unsaved changes" }).waitFor({ timeout: 60_000 });
  await workersQuiet(page, QUIET_MS);
  return readCosts(page);
}

/** A rectangle drawn, then pressed and dragged across the page. */
async function dragAdded(page: Page): Promise<PointerFigures> {
  await drawRectangle(page, [100, 400], 1);
  await tool(page, "Select");
  const from = await viewportPoint(page, [130, 420]);
  const to = await viewportPoint(page, [430, 600]);
  const figures = await framesOf(page, () => sweep(page, from, to, true));
  await untilUnsavedChanges(page, 2);
  return figures;
}

/**
 * The "Page 1" heading clicked until Edit mode has read it and picks it, then scaled by its
 * south-east handle across the page: what Edit mode offers for a text block the file already had
 * ("Dragging a corner scales it").
 */
async function dragOriginal(page: Page): Promise<PointerFigures> {
  await tool(page, "Select");
  const heading = await viewportPoint(page, HEADING);
  const picked = page.getByRole("complementary", { name: "Page content" }).getByRole("heading").first();
  for (let tries = 0; !(await picked.isVisible()); tries++) {
    if (tries === 30) throw new Error("Edit mode never picked the page's heading");
    await page.mouse.click(heading.x, heading.y);
    await page.waitForTimeout(500);
  }
  const grip = await page.locator('[data-content-handle="se"]:not([hidden])').first().boundingBox();
  if (grip === null) throw new Error("the picked heading has no corner handle");
  const from = { x: grip.x + grip.width / 2, y: grip.y + grip.height / 2 };
  const figures = await framesOf(page, () => sweep(page, from, { x: from.x + 300, y: from.y + 120 }, true));
  await untilUnsavedChanges(page, 1);
  return figures;
}

/** The pointer swept down the page's text, unpressed, with Edit text on: it outlines each line. */
async function hoverEditText(page: Page): Promise<PointerFigures> {
  await tool(page, "Edit text");
  const from = await viewportPoint(page, [100, 100]);
  const to = await viewportPoint(page, [500, 740]);
  return framesOf(page, () => sweep(page, from, to, false));
}

/**
 * The picture `name` placed from the file picker, then a rectangle drawn: the same PNG the
 * redraws place (PICTURES, served from `fixtures`).
 */
async function afterPicture(page: Page, fixtures: URL, name: PictureName): Promise<EditTimes> {
  const chooser = page.waitForEvent("filechooser");
  await tool(page, "Image");
  const buffer = readFileSync(new URL(`${name}.png`, fixtures));
  await (await chooser).setFiles({ name: "noise.png", mimeType: "image/png", buffer });
  await untilUnsavedChanges(page, 1);
  await workersQuiet(page, QUIET_MS);
  return timesOf(await drawRectangle(page, [300, 700], 2), "the edit after the picture");
}

/** A rectangle drawn on the file that opens repaired, the first edit after it opened. */
async function repairedEdit(context: BrowserContext, readerUrl: string, fixtures: URL): Promise<EditTimes> {
  const page = await openInEditMode(context, readerUrl, fixtures, REPAIRED_FIXTURE);
  try {
    return timesOf(await drawRectangle(page, [300, 300], 1), "the edit on the repaired file");
  } finally {
    await page.close();
  }
}

/** The view scrolled through 50 pages, a page at a time, then back to page 1, and a rectangle drawn. */
async function afterScroll(page: Page): Promise<EditTimes> {
  for (let index = 1; index <= SCROLLED_PAGES; index++) {
    await page.locator(`.lamina-page[data-page-index="${index}"]`).scrollIntoViewIfNeeded();
    await page.waitForTimeout(STEP_MS * 5);
  }
  // The viewer keeps only the pages near the view, so page 1 comes back by scrolling to the top.
  await page
    .locator(".lamina-viewer")
    .first()
    .evaluate((viewer) => viewer.scrollTo({ top: 0 }));
  await page.locator('.lamina-page[data-page-index="0"]').waitFor();
  await workersQuiet(page, QUIET_MS);
  return timesOf(await drawRectangle(page, [300, 300], 1), "the edit after the scroll");
}

/**
 * Every Edit mode scenario against the reader served at `readerUrl`, each on a page of its own
 * (`fixtures` is where the harness's PDFs are).
 */
export async function editMode(browser: Browser, readerUrl: string, fixtures: URL): Promise<EditModeResult> {
  const context = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 1 });
  try {
    return await scenarios(context, readerUrl, fixtures);
  } finally {
    await context.close();
  }
}

async function scenarios(context: BrowserContext, readerUrl: string, fixtures: URL): Promise<EditModeResult> {
  const fresh = async <T>(scenario: (page: Page) => Promise<T>): Promise<T> => {
    const page = await openInEditMode(context, readerUrl, fixtures);
    try {
      return await scenario(page);
    } finally {
      await page.close();
    }
  };
  // The twenty edits, then History's "Opened file" chosen: all of them undone at once.
  const { firstEditCosts, edit, twentiethEdit, backTwentySteps } = await fresh(async (page) => ({
    ...(await edits(page)),
    backTwentySteps: timesOf(await backToOpened(page), "going back to the opened file"),
  }));
  return {
    dragAdded: await fresh(dragAdded),
    dragOriginal: await fresh(dragOriginal),
    hoverEditText: await fresh(hoverEditText),
    edit,
    twentiethEdit,
    afterPicture: await fresh((page) => afterPicture(page, fixtures, "picture-2mb")),
    afterLargePicture: await fresh((page) => afterPicture(page, fixtures, "picture-20mb")),
    repairedEdit: await repairedEdit(context, readerUrl, fixtures),
    backTwentySteps,
    afterScroll: await fresh(afterScroll),
    firstEdit: firstEditCosts,
  };
}

/** The reader's production build, which `cargo xtask web build` writes. */
export const READER_DIST = fileURLToPath(new URL("../../../apps/web/dist/", import.meta.url));
