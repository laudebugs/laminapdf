// The reader's view switches on big documents (docs/guidelines/motion.md §3), in the built reader:
// opening a file from the home screen, Read to Edit and back, closing and opening the sidebar, and
// closing the document, on the 1,000-page file and the 300 full-page pictures. Each runs twice:
// with motion, and with reduced motion, where every switch is a plain update, so what the
// transitions cost shows beside the same change without them. A view transition leaves the root,
// and so the page canvas, out of its capture; these frames are how that is checked.
//
// Report-only, like Edit mode's figures: a frame time depends on the runner. `--only transitions`
// prints them as JSON.

import { readFileSync } from "node:fs";
import { installEditModeProbe, startFrames, stopFrames, workersQuiet } from "@laminapdf/test-utils/edit-mode-probe";
import type { Browser, Page } from "playwright";

/** One switch's frames, from the action to a moment after the longest motion would end. */

/** Longer than two frames at 60 Hz: a frame a person sees drop. */
const DROPPED_FRAME_MS = 34;
export interface SwitchFrames {
  readonly frames: number;
  readonly frameP50Ms: number;
  readonly frameP95Ms: number;
  readonly frameMaxMs: number;
  /** Frames that took longer than DROPPED_FRAME_MS: a drop a person can see. */
  readonly over34Ms: number;
}

/** Every switch on one file, with one motion setting. */
export interface SwitchesResult {
  readonly open: SwitchFrames;
  readonly toEdit: SwitchFrames;
  readonly toRead: SwitchFrames;
  readonly sidebarClosed: SwitchFrames;
  readonly sidebarOpened: SwitchFrames;
  readonly close: SwitchFrames;
}

/** The switches on each big file, with motion and with reduced motion. */
export type TransitionsResult = Record<string, { readonly motion: SwitchesResult; readonly reduced: SwitchesResult }>;

/** The files: the 1,000 text pages and the 300 full-page pictures (fixtures.ts). */
const FILES = ["thousand", "images"] as const;
const VIEWPORT = { width: 1280, height: 800 } as const;
/** How long frames are kept after a switch ends: past the longest motion (300 ms) and a frame. */
const AFTER_MS = 350;
/** How long the workers must be quiet before a switch is measured, so loading isn't counted in it. */
const QUIET_MS = 1500;

function percentile(values: readonly number[], p: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? Number.NaN;
}

/** The frames while `act` runs and the switch it starts plays out. */
async function framesOf(page: Page, act: () => Promise<void>): Promise<SwitchFrames> {
  await startFrames(page);
  await act();
  await page.waitForFunction(() => !globalThis.document.documentElement.hasAttribute("data-view-switch"));
  // A fixed wait: the panels' own motion (the sidebar's, up to 300 ms) runs without the attribute.
  await page.waitForTimeout(AFTER_MS);
  const { frameMs } = await stopFrames(page);
  return {
    frames: frameMs.length,
    frameP50Ms: percentile(frameMs, 0.5),
    frameP95Ms: percentile(frameMs, 0.95),
    frameMaxMs: Math.max(0, ...frameMs),
    over34Ms: frameMs.filter((ms) => ms > DROPPED_FRAME_MS).length,
  };
}

/** Every switch on `file`, in a fresh page. */
async function switches(page: Page, readerUrl: string, fixtures: URL, file: string): Promise<SwitchesResult> {
  await page.goto(readerUrl);
  await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
  const buffer = readFileSync(new URL(`${file}.pdf`, fixtures));
  const open = await framesOf(page, async () => {
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("button", { name: "Choose a file" }).click();
    await (await chooser).setFiles({ name: `${file}.pdf`, mimeType: "application/pdf", buffer });
    await page.locator(".web-viewer canvas").first().waitFor({ timeout: 60_000 });
  });
  await workersQuiet(page, QUIET_MS);
  const toEdit = await framesOf(page, async () => {
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  });
  await workersQuiet(page, QUIET_MS);
  const toRead = await framesOf(page, async () => {
    await page.getByRole("button", { name: "Read", exact: true }).click();
    await page.getByRole("toolbar", { name: "Edit tools" }).waitFor({ state: "detached" });
  });
  const sidebar = page.getByRole("button", { name: "Sidebar" });
  const sidebarClosed = await framesOf(page, () => sidebar.click());
  await workersQuiet(page, QUIET_MS);
  const sidebarOpened = await framesOf(page, () => sidebar.click());
  await workersQuiet(page, QUIET_MS);
  const close = await framesOf(page, async () => {
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Close document" }).click();
    await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
  });
  return { open, toEdit, toRead, sidebarClosed, sidebarOpened, close };
}

/** The switches on each big file against the reader served at `readerUrl` (`fixtures` holds the PDFs). */
export async function transitions(browser: Browser, readerUrl: string, fixtures: URL): Promise<TransitionsResult> {
  const result: Record<string, { motion: SwitchesResult; reduced: SwitchesResult }> = {};
  for (const file of FILES) {
    const run = async (reducedMotion: "no-preference" | "reduce") => {
      const context = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 1, reducedMotion });
      try {
        const page = await context.newPage();
        // The probe records frames, and removes the File System Access pickers so the chooser opens.
        await page.addInitScript(installEditModeProbe);
        return await switches(page, readerUrl, fixtures, file);
      } finally {
        await context.close();
      }
    };
    result[file] = { motion: await run("no-preference"), reduced: await run("reduce") };
  }
  return result;
}
