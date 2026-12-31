// Editing bookmarks in the built reader (todo E3b, Paper O11), in this run's browser: the Outline
// tab's editor adds a bookmark for the current view, renames it in place, nests it and moves it
// with the keyboard, and the named destinations dialog renames a name a bookmark uses. Saved
// (Save downloads where the browser can't write files) and read back by Lamina PDF's SDK, the
// outline and the names are as edited; reopened, the reader shows them. No CSP violation or other
// origin throughout. The contents page dialog (E3l) puts a page of links before the first page,
// as one step: each entry goes to its bookmark's page, saved and read back.

import { readFileSync } from "node:fs";
import { Document, init, type OutlineNode } from "@laminapdf/sdk";
import type { Browser, Locator, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, started, type Watched } from "./reader.ts";

const origin = inject("origin");
const FILE = new URL("../../../fixtures/golden/links-and-outlines.pdf", import.meta.url);

/** No pickers: Save becomes Download, in every engine, so the saved bytes are the download's. */
const NO_PICKERS = {
  script: () => {
    Reflect.deleteProperty(window, "showOpenFilePicker");
    Reflect.deleteProperty(window, "showSaveFilePicker");
  },
  arg: [],
};

/** The outline as (depth, title), in document order. */
function flatten(nodes: readonly OutlineNode[], depth = 0): [number, string][] {
  return nodes.flatMap((n) => [[depth, n.title] as [number, string], ...flatten(n.children, depth + 1)]);
}

/** How far, in pixels, `item`'s middle is from `container`'s across; Infinity while either isn't drawn. */
async function offCentre(item: Locator, container: Locator): Promise<number> {
  const [inner, outer] = [await item.boundingBox(), await container.boundingBox()];
  if (inner === null || outer === null) return Number.POSITIVE_INFINITY;
  return Math.abs(inner.x + inner.width / 2 - (outer.x + outer.width / 2));
}

/** Presses Shift and the reader's command key (⌘ on Apple's systems, Ctrl elsewhere) with `key`. */
async function move(page: Page, key: "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight"): Promise<void> {
  const apple = await page.evaluate(() => /Mac|iPhone|iPad/.test(navigator.platform));
  await page.keyboard.press(`Shift+${apple ? "Meta" : "Control"}+${key}`);
}

/** Waits until the top bar counts `count` unsaved changes. */
async function unsaved(page: Page, count: number): Promise<void> {
  const text = count === 1 ? "1 unsaved change" : `${count} unsaved changes`;
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent()).toBe(text);
}

describe(`bookmarks in ${BROWSER}`, () => {
  let browser: Browser;

  beforeAll(async () => {
    await init({ extract: true });
    browser = await launch();
  });

  afterAll(async () => {
    await browser?.close();
  });

  /** The reader with `bytes` open and the bookmark editor showing. */
  async function editing(watched: Watched, file: string | { name: string; buffer: Buffer }): Promise<void> {
    const { page } = watched;
    const chooser = started(page.waitForEvent("filechooser"));
    // With a document open, More › Close document goes back to the home screen and its button.
    if ((await page.getByRole("button", { name: "Choose a file" }).count()) === 0) {
      await page.getByRole("button", { name: "More" }).click();
      await page.getByRole("menuitem", { name: "Close document" }).click();
    }
    await page.getByRole("button", { name: "Choose a file" }).click();
    await (await chooser).setFiles(
      typeof file === "string" ? file : { name: file.name, mimeType: "application/pdf", buffer: file.buffer },
    );
    await page.locator(".web-viewer canvas").first().waitFor();
    // The file asks for its outline when it opens (/PageMode /UseOutlines): the rail opens on it
    // once the first page is drawn. Toggling the rail before then could close it as it opens.
    await expect.poll(() => page.getByRole("tab", { name: "Outline" }).getAttribute("aria-selected")).toBe("true");
  }

  it("[cap I.01 web round-trip] [cap I.04 web round-trip] adds, renames, nests and moves a bookmark and renames a destination", async () => {
    const watched = await load(browser, origin, "/", NO_PICKERS, {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 900 },
    });
    const { page } = watched;
    await editing(watched, FILE.pathname);
    // Centred under the outline, not at the rail's start edge.
    const start = page.getByRole("button", { name: "Edit bookmarks" });
    const rail = page.getByRole("tabpanel", { name: "Outline" });
    // Polled: the two boxes are read one after the other, and can differ while the rail moves.
    await expect.poll(() => offCentre(start, rail)).toBeLessThan(2);
    await start.click();
    const tree = page.getByRole("treegrid", { name: "Document outline" });

    // Add a bookmark for the current view: it goes last, as "New bookmark".
    await page.getByRole("button", { name: "Add bookmark" }).click();
    await unsaved(page, 1);
    const added = tree.getByRole("row", { name: /New bookmark/ });
    // Rename it in place (F2, the keyboard's way to what a double click does).
    await added.click();
    await page.keyboard.press("F2");
    const field = page.getByLabel("Bookmark title");
    await field.fill("Results");
    await field.press("Enter");
    await unsaved(page, 2);
    // Move it up past Website and back down, then nest it under Website: each move waits for the
    // tree to show the one before.
    const tail = async () =>
      (
        await tree
          .getByRole("row")
          .evaluateAll((rows) =>
            rows.map((r) => `${r.getAttribute("aria-level")} ${r.querySelector(".paper-outline-title")?.textContent}`),
          )
      ).slice(-2);
    await tree.getByRole("row", { name: /Results/ }).click();
    await move(page, "ArrowUp");
    await expect.poll(tail).toEqual(["1 Results", "1 Website"]);
    await move(page, "ArrowDown");
    await expect.poll(tail).toEqual(["1 Website", "1 Results"]);
    await move(page, "ArrowRight");
    await unsaved(page, 5);

    // Rename a named destination a bookmark uses.
    await page.getByRole("button", { name: "Named destinations" }).click();
    const dialog = page.getByRole("dialog", { name: "Named destinations" });
    await dialog.getByRole("button", { name: "Rename “chapter-2”" }).click();
    const name = dialog.getByRole("textbox", { name: "New name for “chapter-2”" });
    await name.fill("methods");
    await name.press("Enter");
    await unsaved(page, 6);
    await expect.poll(() => dialog.getByRole("row", { name: /methods/ }).textContent()).toContain("1 bookmark");
    await dialog.getByRole("button", { name: "Done" }).click();

    const download = started(page.waitForEvent("download"));
    await page.getByRole("button", { name: "Download", exact: true }).click();
    const saved = new Uint8Array(readFileSync(await (await download).path()));

    using doc = Document.open(saved);
    const outline = flatten(doc.outline());
    expect(outline.slice(-2)).toEqual([
      [0, "Website"],
      [1, "Results"],
    ]);
    expect(doc.namedDestinations().map((d) => d.name)).toContain("methods");
    expect(doc.namedDestinations().map((d) => d.name)).not.toContain("chapter-2");
    using original = Document.open(new Uint8Array(readFileSync(FILE)));
    expect(doc.namedDestination("methods")?.page).toBe(original.namedDestination("chapter-2")?.page);

    // Reopened, the reader shows the edited outline.
    await editing(watched, { name: "links-and-outlines.pdf", buffer: Buffer.from(saved) });
    await page
      .getByRole("treegrid", { name: "Document outline" })
      .getByRole("row", { name: /Results/ })
      .waitFor();
    await clean(watched);
  });

  it("[cap I.05 web round-trip] creates a contents page whose entries go to their bookmarks' pages", async () => {
    const watched = await load(browser, origin, "/", NO_PICKERS, {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 900 },
    });
    const { page } = watched;
    await editing(watched, FILE.pathname);
    await page.getByRole("button", { name: "Edit bookmarks" }).click();
    await page.getByRole("button", { name: "Create a contents page" }).click();
    const dialog = page.getByRole("dialog", { name: "Create a contents page" });
    // The preview lists the bookmarks two levels deep, with their pages' labels after the insert.
    const preview = dialog.getByRole("region", { name: "Preview" });
    await expect.poll(() => preview.getByRole("listitem").count()).toBeGreaterThan(0);
    await dialog.getByRole("button", { name: "Create contents page" }).click();
    await unsaved(page, 1);

    // The new first page's links go where the bookmarks do: follow one.
    const before = await page.getByRole("textbox", { name: "Page", exact: true }).inputValue();
    const links = page.locator('[data-page-index="0"]').getByRole("link");
    await expect.poll(() => links.count()).toBeGreaterThan(1);
    await links.nth(1).click();
    await expect.poll(() => page.getByRole("textbox", { name: "Page", exact: true }).inputValue()).not.toBe(before);

    const download = started(page.waitForEvent("download"));
    await page.getByRole("button", { name: "Download", exact: true }).click();
    const saved = new Uint8Array(readFileSync(await (await download).path()));

    using doc = Document.open(saved);
    using original = Document.open(new Uint8Array(readFileSync(FILE)));
    expect(doc.pageCount).toBe(original.pageCount + 1);
    // A bookmark for the contents page goes first.
    expect(doc.outline()[0]?.title).toBe("Contents");
    expect(doc.outline()[0]?.target?.page).toBe(0);
    // Each entry links to its bookmark's page (by name where the bookmark goes by name), one later
    // now; bookmarks with no page get no link.
    const pagesOf = (nodes: readonly OutlineNode[], depth = 0): number[] =>
      depth > 1
        ? []
        : nodes.flatMap((n) => [...(n.target === undefined ? [] : [n.target.page]), ...pagesOf(n.children, depth + 1)]);
    const targets = doc
      .pageLinks(0)
      .map((link) => (link.kind === "dest" || link.kind === "named" ? link.target?.page : undefined));
    expect(targets).toEqual(pagesOf(original.outline()).map((p) => p + 1));
    await clean(watched);
  });
});
