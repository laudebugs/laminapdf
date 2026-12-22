// The edit-text inspector's offer of a file's open-source font, in the built reader, with
// the real mouse and keyboard. text-latin.pdf sets its lines in a subset of Noto Sans, which the
// open-fonts mirror has: Get Noto Sans fetches the face's files from the reader's own origin, and
// a letter the subset lacks is then typed and saved in a new subset of the same font. The same file
// with its font renamed to one the mirror hasn't offers a font file or a near match and fetches no
// font; and offline, Get says it couldn't, and the text stays as it was.

import { readFileSync, writeFileSync } from "node:fs";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { ownFiles } from "./own-files.ts";
import { clean, load, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const PAGE = '.lamina-page[data-page-index="0"]';
/** text-latin.pdf's page width, A4, in points. */
const WIDTH = 595;
/** Where text-latin.pdf's first line, "Hello, world!" at 18 pt, stands: points from the page's top-left. */
const FIRST_LINE = { x: 120, y: 93 };
/** A line that needs letters the file's subset of Noto Sans lacks: Z and ü. */
const NEW_TEXT = "Hello, Zürich!";

const TEXT_LATIN = new Uint8Array(readFileSync(new URL("../../../fixtures/golden/text-latin.pdf", import.meta.url)));

/**
 * text-latin.pdf with its Noto Sans renamed HelveticaNeue-Lt, a font the mirror hasn't. The name
 * keeps its length, so every offset in the file stays right.
 */
function closedFont(): Uint8Array {
  const text = Buffer.from(TEXT_LATIN).toString("latin1").replaceAll("NotoSans-Regular", "HelveticaNeue-Lt");
  return new Uint8Array(Buffer.from(text, "latin1"));
}

/** Writes `bytes` where the file chooser can take them. */
function written(bytes: Uint8Array, name: string): string {
  const path = `${process.env.TMPDIR ?? "/tmp"}/${name}-${Date.now()}-${Math.random().toString(36).slice(2)}.pdf`;
  writeFileSync(path, bytes);
  return path;
}

/** The reader with `bytes` open in Edit mode, recording every request to the open-fonts mirror. */
async function edit(
  bytes: Uint8Array,
  options: { serviceWorkers?: "block" } = {},
): Promise<Watched & { readonly mirror: string[] }> {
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
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1200 }, bypassCSP: true, ...options },
  );
  const { page } = watched;
  const mirror: string[] = [];
  page.context().on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (path.startsWith("/open-fonts")) mirror.push(path);
  });
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(written(bytes, "open-fonts"));
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  return { ...watched, mirror };
}

/** The Paragraph inspector, for the lines of the page's own text. */
const inspectorOf = (page: Page) => page.locator(".paper-content-inspector");

/** The box typed into for the first line. */
const firstLineBox = (page: Page) => page.getByRole("textbox", { name: "Text on page 1, line 1, edit text" });

/**
 * Double-clicks the first line, once, and waits for its box: the double-click reads the page's
 * text itself. A second try would be aimed while the inspector narrows the page, and could pick
 * the line below.
 */
async function pickFirstLine(page: Page): Promise<void> {
  // The switch to Edit moves the page, and until it ends the pointer meets nothing on it.
  await page.evaluate(async () => {
    for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
    const ending = document
      .getAnimations()
      .filter((a) => a.effect?.getComputedTiming().endTime !== Number.POSITIVE_INFINITY);
    await Promise.all(ending.map((a) => a.finished.catch(() => undefined)));
  });
  const box = await page.locator(PAGE).boundingBox();
  if (box === null) throw new Error("page 1 isn't shown");
  const scale = box.width / WIDTH;
  await page.mouse.dblclick(box.x + FIRST_LINE.x * scale, box.y + FIRST_LINE.y * scale);
  await firstLineBox(page).waitFor({ timeout: 30_000 });
}

/** Types `text` over the picked line and saves it with Enter. */
async function retype(page: Page, text: string): Promise<void> {
  const box = firstLineBox(page);
  if (!(await box.isVisible())) await inspectorOf(page).getByRole("button", { name: "Edit text" }).click();
  await box.fill(text);
  await box.press("Enter");
}

/** Saves (a download) and returns the file. */
async function save(page: Page): Promise<Uint8Array> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "Download", exact: true }).click();
  return new Uint8Array(readFileSync(await (await download).path()));
}

/**
 * Page 1's text as pdf.js reads `bytes`, and the subsets of Noto Sans the file holds, by their tags.
 * An edit is saved as an incremental update whose font dictionaries are plain objects, so their
 * `/BaseFont` names can be read off the bytes.
 */
async function readBack(bytes: Uint8Array): Promise<{ text: string; notoSubsets: string[] }> {
  const pdf = await getDocument({ data: bytes.slice(), useSystemFonts: false, disableFontFace: true }).promise;
  const content = await (await pdf.getPage(1)).getTextContent();
  const text = content.items.map((item) => ("str" in item ? item.str : "")).join(" ");
  const names = Buffer.from(bytes)
    .toString("latin1")
    .matchAll(/\/BaseFont\s*\/([A-Z]{6})\+NotoSans-Regular\b/g);
  return { text, notoSubsets: [...new Set([...names].map((m) => m[1] ?? ""))] };
}

beforeAll(async () => {
  browser = await launch();
});

afterAll(async () => {
  await browser?.close();
});

describe(`the open fonts in the edit-text inspector (${BROWSER})`, () => {
  it("gets a file's open font whole from the reader's own origin, naming only the font, and saves the new letters in it", async () => {
    const watched = await edit(TEXT_LATIN);
    const { page } = watched;
    await pickFirstLine(page);
    const inspector = inspectorOf(page);
    const get = inspector.getByRole("button", { name: "Get Noto Sans" });
    await get.waitFor({ timeout: 30_000 });
    await expect.poll(() => inspector.getByText("Noto Sans is open source (SIL Open Font License).").count()).toBe(1);
    // Only the index, which names no font of the file, was fetched before Get (the service worker may fetch it too).
    expect(new Set(watched.mirror)).toEqual(new Set(["/open-fonts.json"]));

    await get.click();
    await inspector.getByText("You can type any letter Noto Sans has.").waitFor({ timeout: 30_000 });
    const files = watched.mirror.filter((path) => path !== "/open-fonts.json");
    expect(files.length).toBeGreaterThan(0);
    for (const file of files)
      expect(file).toMatch(/^\/open-fonts\/noto-sans-[\d.]+\/noto-sans-[a-z-]+-400-normal\.woff$/);
    // Each is a file the privacy check accepts: the index lists it.
    const allowed = await ownFiles(origin, inject("ca"));
    for (const path of watched.mirror) expect(allowed(new URL(path, origin)), path).toBe(true);
    await expect.poll(() => inspector.getByText("Noto Sans · the whole font").count()).toBeGreaterThan(0);

    await retype(page, NEW_TEXT);
    // The whole font is the file's own: no notice says another font draws Z or ü.
    expect(await page.locator("#lamina-text-notice").count()).toBe(0);
    await expect
      .poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 })
      .toBe("1 unsaved change");
    const saved = await readBack(await save(page));
    // pdf.js reads the new letters, in their own font, as runs of their own: compared without spaces.
    expect(saved.text.replaceAll(" ", "")).toContain(NEW_TEXT.replaceAll(" ", ""));
    // A new subset of Noto Sans joins the file's own.
    expect(saved.notoSubsets).toHaveLength(2);
    await clean(watched);
  });

  it("offers a font file or a near match for a font that isn't open source, and fetches no font", async () => {
    const watched = await edit(closedFont());
    const { page } = watched;
    await pickFirstLine(page);
    await retype(page, NEW_TEXT);
    const inspector = inspectorOf(page);
    await inspector.getByText(/isn’t open source, so lamina can’t get it/).waitFor({ timeout: 30_000 });
    expect(await inspector.getByRole("button", { name: "Add a font file…" }).count()).toBeGreaterThan(0);
    expect(await inspector.getByRole("button", { name: "Use Lamina Sans" }).count()).toBe(1);
    expect(await inspector.getByRole("button", { name: /^Get / }).count()).toBe(0);
    expect(watched.mirror.filter((path) => path.endsWith(".woff"))).toEqual([]);
    await clean(watched);
  });

  it("says it couldn't get the font while offline, and leaves the text as it was", async () => {
    // Blocked service workers, and the font files' requests failed: Firefox's offline mode doesn't
    // reach a service worker's fetches, so the page's own fetch is the one made to fail.
    const watched = await edit(TEXT_LATIN, { serviceWorkers: "block" });
    const { page } = watched;
    await pickFirstLine(page);
    const inspector = inspectorOf(page);
    await inspector.getByRole("button", { name: "Get Noto Sans" }).waitFor({ timeout: 30_000 });
    await page.route(/\/open-fonts\/.*\.woff$/, (route) => route.abort("internetdisconnected"));
    await inspector.getByRole("button", { name: "Get Noto Sans" }).click();
    await inspector.getByText(/lamina couldn’t get Noto Sans/).waitFor({ timeout: 30_000 });
    expect(await inspector.getByRole("button", { name: "Try again" }).count()).toBe(1);
    expect(await page.locator(".paper-top-bar-save-state").textContent()).not.toMatch(/unsaved change/);
    await clean(watched);
  });
});

describe("the privacy check's list of the reader's own files", () => {
  it("takes the build's files and the mirror's, and nothing else", async () => {
    const allowed = await ownFiles(origin, inject("ca"));
    const at = (path: string) => allowed(new URL(path, origin));
    expect([at("/"), at("/open-fonts.json"), at("/sw.js")]).toEqual([true, true, true]);
    expect(at("/open-fonts/noto-sans-5.3.0/LICENSE.txt")).toBe(true);
    // A file the index doesn't list, one the build doesn't have, and a query on a file that is there.
    expect(at("/open-fonts/other-1.0.0/other-latin-400-normal.woff")).toBe(false);
    expect(at("/open-fonts/noto-sans-5.3.0/noto-sans-latin-450-normal.woff")).toBe(false);
    expect(at("/assets/not-in-the-build.js")).toBe(false);
    expect(at("/api/anything")).toBe(false);
    expect(at("/open-fonts.json?family=noto-sans")).toBe(false);
  });
});
