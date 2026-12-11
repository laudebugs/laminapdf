// Closing a document (todos C8a, C8b; Reader A R19), in this run's browser. The × after the file
// name, More › Close document and the palette's Close document each go back to the home screen,
// with focus on its heading, "Closed {name}" said, the window title back to the app's name and the
// file first in Recent. A document with unsaved changes asks first on every route, the address
// included: taking `#url=` out of it shows the unsaved-changes dialog, Cancel keeps the document
// and puts the link back in the address, and Don't save closes. Closing switches the whole window in
// one frame: the top bar and the canvas change together, and the home screen, opaque over what it
// covers, lands in its place without a jump.

import { readFileSync } from "node:fs";
import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { chooseFile, clean, fromMore, load, opened, started, stuck, type Watched, WITHOUT_PICKER } from "./reader.ts";
import { type RemoteHost, startRemoteHost } from "./remote-host.ts";

const origin = inject("origin");
const CORPUS = new URL("../../../fixtures/corpus/", import.meta.url);

/** What the polite live region says now. */
const said = (page: Page) => page.locator('.paper-visually-hidden[aria-live="polite"]').first().textContent();

/** What one frame drew: whether the × was there, and the home screen's left edge and background, if it was. */
interface Frame {
  readonly closable: boolean;
  readonly home: { readonly left: number; readonly background: string } | undefined;
}

/** Records what each frame draws from now on, until the returned function stops it and gives the frames. */
async function recordFrames(page: Page): Promise<() => Promise<Frame[]>> {
  await page.evaluate(() => {
    const frames: Frame[] = [];
    let recording = true;
    const draw = () => {
      const home = document.querySelector(".paper-open-scroll");
      const box = home?.getBoundingClientRect();
      frames.push({
        closable: document.querySelector('[aria-label="Close outline.pdf"]') !== null,
        home: home && box ? { left: box.left, background: getComputedStyle(home).backgroundColor } : undefined,
      });
      if (recording) requestAnimationFrame(draw);
    };
    requestAnimationFrame(draw);
    Reflect.set(window, "stopRecording", () => {
      recording = false;
      return frames;
    });
  });
  return () => page.evaluate(() => (Reflect.get(window, "stopRecording") as () => Frame[])());
}

/** Chooses the More menu's item `name`. */
async function more(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name }).click();
}

/**
 * Waits until the rotation just made is recorded. Before that nothing is unsaved, so closing,
 * by the × or by the address, asks nothing.
 */
async function recorded(page: Page): Promise<void> {
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent()).toBe("1 unsaved change");
}

/** Whether the home screen shows with focus on its heading, the document closed and said to be. */
async function home(page: Page, name: string): Promise<void> {
  const heading = page.getByRole("heading", { name: "Open a PDF" });
  await heading.waitFor();
  await expect.poll(() => heading.evaluate((h) => h === document.activeElement)).toBe(true);
  await expect.poll(() => said(page)).toBe(`Closed ${name}`);
  expect(await page.title()).toBe("Lamina PDF");
}

describe(`closing a document in ${BROWSER}`, () => {
  let browser: Browser;
  let host: RemoteHost;

  beforeAll(async () => {
    browser = await launch();
    host = await startRemoteHost();
    host.add(
      "links-and-outlines.pdf",
      readFileSync(new URL("../../../fixtures/golden/links-and-outlines.pdf", import.meta.url)),
    );
  });

  afterAll(async () => {
    await browser?.close();
    await host?.close();
  });

  /** The reader with corpus file outline.pdf open, in a wide window. */
  async function local(): Promise<Watched> {
    const watched = await load(browser, origin, "/", WITHOUT_PICKER, {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 800 },
    });
    await chooseFile(watched, "outline.pdf");
    await opened(watched, "Outline fixture");
    return watched;
  }

  /**
   * Closes outline.pdf and opens it again from its Recent row. Closing keeps the reading position,
   * so the listing then names the file as the document to continue.
   */
  async function closeAndReopen(watched: Watched): Promise<void> {
    const { page } = watched;
    await page.getByRole("button", { name: "Close outline.pdf" }).click();
    await home(page, "outline.pdf");
    const chooser = started(page.waitForEvent("filechooser"));
    await page.getByRole("button", { name: /outline\.pdf/ }).click();
    await (await chooser).setFiles(new URL("outline.pdf", CORPUS).pathname);
    await opened(watched, "Outline fixture");
  }

  it("closes with the × after the file name, back to the home screen with the file first in Recent", async () => {
    const watched = await local();
    const { page } = watched;
    await page.getByRole("button", { name: "Close outline.pdf" }).click();
    await home(page, "outline.pdf");
    await expect.poll(() => page.getByRole("button", { name: /outline\.pdf/ }).count()).toBe(1);
    await clean(watched);
  });

  it("switches the top bar and the canvas in the same frame, and the home screen lands in its place", async () => {
    const watched = await local();
    const { page } = watched;
    await page.emulateMedia({ reducedMotion: "no-preference" });
    // The docked rail is open: leaving, it once held the home screen off centre.
    await page.locator(".paper-left-rail").waitFor();
    const frames = await recordFrames(page);
    await page.getByRole("button", { name: "Close outline.pdf" }).click();
    await home(page, "outline.pdf");
    await page.waitForFunction(() => !document.documentElement.hasAttribute("data-view-switch"));
    const drawn = await frames();
    const settled = drawn.at(-1)?.home;
    // A frame with both, or neither, is a top bar out of step with the canvas.
    expect(drawn.filter((frame) => frame.closable === (frame.home !== undefined))).toEqual([]);
    expect(settled).toBeDefined();
    // The home screen is never drawn anywhere but where it settles, and always opaque.
    const homes = drawn.flatMap((frame) => (frame.home === undefined ? [] : [frame.home]));
    expect(new Set(homes.map((home) => home.left))).toEqual(new Set([settled?.left]));
    expect(homes.filter((home) => !/^rgb\(/.test(home.background))).toEqual([]);
    await clean(watched);
  });

  it("lists the closed document under Recent from the first render, never under Continue reading", async () => {
    const watched = await local();
    const { page } = watched;
    await closeAndReopen(watched);
    // Every Recent heading added, even one taken away before a frame is drawn.
    await page.evaluate(() => {
      const headings: string[] = [];
      Reflect.set(window, "headings", headings);
      new MutationObserver((changes) => {
        for (const added of changes.flatMap((change) => [...change.addedNodes])) {
          if (!(added instanceof Element)) continue;
          for (const title of added.querySelectorAll(".paper-recent-title")) headings.push(title.textContent ?? "");
        }
      }).observe(document.body, { childList: true, subtree: true });
    });
    await page.getByRole("button", { name: "Close outline.pdf" }).click();
    await home(page, "outline.pdf");
    await page.waitForFunction(() => !document.documentElement.hasAttribute("data-view-switch"));
    const added = await page.evaluate(() => Reflect.get(window, "headings") as string[]);
    expect(added).toContain("Recent");
    expect(added).not.toContain("Continue reading");
    await clean(watched);
  });

  it("shrinks a document on the Recent list back into its row as it closes, for the switch's whole length", async () => {
    const watched = await local();
    const { page } = watched;
    await closeAndReopen(watched);
    await page.emulateMedia({ reducedMotion: "no-preference" });
    // How far the document box's move got: a switch the browser gave up on ends it at once.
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
    await page.getByRole("button", { name: "Close outline.pdf" }).click();
    await home(page, "outline.pdf");
    await page.waitForFunction(() => !document.documentElement.hasAttribute("data-view-switch"));
    const reached = await page.evaluate(() => {
      const box = Reflect.get(window, "box") as { reached: number };
      Reflect.set(window, "box", undefined);
      return box.reached;
    });
    // duration-view is 250 ms; the last frame drawn falls within a frame of its end.
    expect(reached).toBeGreaterThan(200);
    expect(await page.locator(".paper-recent-row[data-document-origin]").textContent()).toContain("outline.pdf");
    await clean(watched);
  });

  it("closes from More and from the palette, and opens the picker from More's Open another file…", async () => {
    const watched = await local();
    const { page } = watched;
    const chooser = started(page.waitForEvent("filechooser"));
    await fromMore(page, "Open another file…", "More file actions");
    await (await chooser).setFiles(new URL("outline.pdf", CORPUS).pathname);
    // Opened again before closing: a close while it opens says nothing, as only an open document is announced.
    await opened(watched, "Outline fixture");
    await more(page, "Close document");
    await home(page, "outline.pdf");
    await chooseFile(watched, "outline.pdf");
    await opened(watched, "Outline fixture");
    await page.keyboard.press("ControlOrMeta+K");
    await page.keyboard.type("Close document");
    await page.keyboard.press("Enter");
    await home(page, "outline.pdf");
    await clean(watched);
  });

  it("asks before the × closes unsaved changes, and Cancel returns focus to the ×", async () => {
    const watched = await local();
    const { page } = watched;
    await fromMore(page, "Rotate page right", "Pages");
    await recorded(page);
    const close = page.getByRole("button", { name: "Close outline.pdf" });
    await close.click();
    const ask = page.getByRole("alertdialog", { name: "Save changes to outline.pdf?" });
    await ask.getByRole("button", { name: "Cancel" }).click();
    await expect.poll(() => close.evaluate((b) => b === document.activeElement)).toBe(true);
    await close.click();
    await ask.getByRole("button", { name: "Don't save" }).click();
    await home(page, "outline.pdf");
    await clean(watched);
  });

  it("asks before the address drops #url= on unsaved changes; Cancel puts the link back (C8a)", async () => {
    const url = `${host.origin}/cors/ranges/links-and-outlines.pdf`;
    const watched = await load(browser, origin, `/#url=${encodeURIComponent(url)}`, undefined, {
      ignoreHTTPSErrors: true,
      home: false,
      viewport: { width: 1280, height: 800 },
    });
    const { page } = watched;
    await stuck(watched, "opening the #url= link", () => page.locator(".web-viewer canvas").first().waitFor());
    await fromMore(page, "Rotate page right", "Pages");
    await recorded(page);
    await page.evaluate(() => {
      location.hash = "";
    });
    const ask = page.getByRole("alertdialog", { name: "Save changes to links-and-outlines.pdf?" });
    await stuck(watched, "asking after #url= went", () => ask.getByRole("button", { name: "Cancel" }).click());
    await expect.poll(() => page.evaluate(() => location.hash)).toBe(`#url=${encodeURIComponent(url)}`);
    expect(await page.locator(".web-viewer canvas").count()).toBeGreaterThan(0);
    await page.evaluate(() => {
      location.hash = "";
    });
    await ask.getByRole("button", { name: "Don't save" }).click();
    await home(page, "links-and-outlines.pdf");
    expect(await page.evaluate(() => location.hash)).toBe("");
    await page.close();
  });
});
