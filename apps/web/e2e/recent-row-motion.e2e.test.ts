// A document grows out of its Recent row as it opens and shrinks back into it as it closes
// (docs/guidelines/motion.md §3), in this run's browser: the row and the document's box share the
// view transition's paper-document group, which runs for the switch's whole length. A file opened
// for the first time has no row yet, so its box doesn't move; the document to continue stays under
// Continue reading until the home screen goes.

import { readFileSync } from "node:fs";
import type { Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { chooseFile, clean, load, opened, started, type Watched, WITHOUT_PICKER } from "./reader.ts";

const origin = inject("origin");
const CORPUS = new URL("../../../fixtures/corpus/", import.meta.url);

/**
 * Watches the document box's move from now on, until the returned function stops and says how far
 * it got, in ms: -1 when it never ran. A switch the browser gives up on ends it within a frame.
 */
async function watchDocumentBox(page: Page): Promise<() => Promise<number>> {
  await page.evaluate(() => {
    const box = { reached: -1 };
    Reflect.set(window, "box", box);
    const look = () => {
      for (const animation of document.getAnimations()) {
        const pseudo = (animation.effect as KeyframeEffect | null)?.pseudoElement;
        if (pseudo !== "::view-transition-group(paper-document)") continue;
        box.reached = Math.max(box.reached, Number(animation.currentTime ?? 0));
      }
      if (Reflect.get(window, "box") === box) requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
  return async () => {
    await page.waitForFunction(() => !document.documentElement.hasAttribute("data-view-switch"));
    return page.evaluate(() => {
      const box = Reflect.get(window, "box") as { reached: number };
      Reflect.set(window, "box", undefined);
      return box.reached;
    });
  };
}

/** Closes outline.pdf and waits for the home screen. */
async function close(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Close outline.pdf" }).click();
  await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
}

/** Opens outline.pdf again from its row, choosing the file in the picker. */
async function reopen(watched: Watched): Promise<void> {
  const chooser = started(watched.page.waitForEvent("filechooser"));
  await watched.page.getByRole("button", { name: /outline\.pdf/ }).click();
  await (await chooser).setFiles(new URL("outline.pdf", CORPUS).pathname);
  await opened(watched, "Outline fixture");
}

// duration-view is 250 ms; the last frame drawn falls within a frame of its end.
const WHOLE_SWITCH_MS = 200;

describe(`the Recent row a document opens from and closes into, in ${BROWSER}`, () => {
  let browser: Awaited<ReturnType<typeof launch>>;

  beforeAll(async () => {
    browser = await launch();
  });

  afterAll(async () => {
    await browser?.close();
  });

  /** The reader on its home screen, with motion on, in a wide window. */
  async function reader(): Promise<Watched> {
    const watched = await load(browser, origin, "/", WITHOUT_PICKER, {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 800 },
    });
    await watched.page.emulateMedia({ reducedMotion: "no-preference" });
    return watched;
  }

  it("opens a file with no row without moving a box, then grows it out of its new row", async () => {
    const watched = await reader();
    const { page } = watched;
    let moved = await watchDocumentBox(page);
    await chooseFile(watched, "outline.pdf");
    await opened(watched, "Outline fixture");
    expect(await moved()).toBe(-1);
    await close(page);
    moved = await watchDocumentBox(page);
    await reopen(watched);
    expect(await moved()).toBeGreaterThan(WHOLE_SWITCH_MS);
    await clean(watched);
  });

  it("shrinks a document back into its row as it closes, for the switch's whole length", async () => {
    const watched = await reader();
    const { page } = watched;
    await chooseFile(watched, "outline.pdf");
    await opened(watched, "Outline fixture");
    // Closing keeps the reading position; opened again, the listing names the file as the one
    // to continue, and its row moves to Recent as it closes.
    await close(page);
    await reopen(watched);
    const moved = await watchDocumentBox(page);
    await close(page);
    expect(await moved()).toBeGreaterThan(WHOLE_SWITCH_MS);
    expect(await page.locator(".paper-recent-row[data-document-origin]").textContent()).toContain("outline.pdf");
    await clean(watched);
  });

  it("grows the document to continue out of its row under Continue reading, which stays until the home screen goes", async () => {
    const watched = await reader();
    const { page } = watched;
    await chooseFile(watched, "outline.pdf");
    await opened(watched, "Outline fixture");
    // Closing keeps the reading position; opened again and left open, the file is the one to
    // continue at the next start.
    await close(page);
    await reopen(watched);
    await page.locator("[data-document-view]").waitFor({ state: "attached" });
    await page.reload();
    await page.getByRole("heading", { name: "Continue reading" }).waitFor();
    // A section taken away on its own, not with the home screen, moved a row before the capture.
    await page.evaluate(() => {
      const removed: string[] = [];
      Reflect.set(window, "removedSections", removed);
      new MutationObserver((changes) => {
        for (const node of changes.flatMap((change) => [...change.removedNodes])) {
          if (node instanceof Element && node.matches("section.paper-recent")) removed.push(node.textContent ?? "");
        }
      }).observe(document.body, { childList: true, subtree: true });
    });
    const moved = await watchDocumentBox(page);
    await reopen(watched);
    expect(await moved()).toBeGreaterThan(WHOLE_SWITCH_MS);
    expect(await page.evaluate(() => Reflect.get(window, "removedSections") as string[])).toEqual([]);
    await clean(watched);
  });

  it("grows a document out of the copy pressed, of two listed copies with one fingerprint", async () => {
    const watched = await reader();
    const { page } = watched;
    const buffer = readFileSync(new URL("outline.pdf", CORPUS));
    const copy = (name: string) => ({ name, mimeType: "application/pdf", buffer });
    // Two names, one content: two entries on the list with one fingerprint.
    for (const name of ["copy-a.pdf", "copy-b.pdf"]) {
      const chooser = started(page.waitForEvent("filechooser"));
      await page.getByRole("button", { name: "Choose a file" }).click();
      await (await chooser).setFiles(copy(name));
      await opened(watched, "Outline fixture");
      await page.getByRole("button", { name: `Close ${name}` }).click();
      await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
    }
    // The row marked as the switch starts is the one the browser captures.
    await page.evaluate(() => {
      new MutationObserver(() => {
        if (document.documentElement.getAttribute("data-view-switch") !== "open") return;
        const row = document.querySelector(".paper-recent-row[data-document-origin]");
        Reflect.set(window, "grewFrom", row?.querySelector(".paper-recent-name")?.textContent);
      }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-view-switch"] });
    });
    const chooser = started(page.waitForEvent("filechooser"));
    await page.getByRole("button", { name: /^copy-a\.pdf/ }).click();
    await (await chooser).setFiles(copy("copy-a.pdf"));
    await opened(watched, "Outline fixture");
    expect(await page.evaluate(() => Reflect.get(window, "grewFrom"))).toBe("copy-a.pdf");
    await clean(watched);
  });
});
