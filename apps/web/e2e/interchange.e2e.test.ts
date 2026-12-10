// Import, export, flatten and the comment summary (Paper C06, C07) in this run's browser, on
// fixtures/annotations/review.pdf: three comments deleted and brought back from an exported XFDF,
// which the saved file keeps; the comments a search leaves shown exported on their own; an XFDF
// file dropped on the window; flatten.pdf's hidden comments listed and marked, and left out of
// Select all shown and of the toolbar's, the panel's and Flatten's counts; every comment flattened
// and the saved file read back; the summary opened in a new tab with the document unchanged, and
// made of a file that needs a password; and
// Flatten on a file certified at P3, which offers only a copy. axe finds nothing serious in the
// dialogs.

import { readFileSync } from "node:fs";
import { env } from "node:process";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import written from "../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import { BROWSER, launch } from "./browser.ts";
import { clean, load, serious, soon, started, still, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const REVIEW = new URL("../../../fixtures/annotations/review.pdf", import.meta.url);
const HIDDEN = new URL("../../../fixtures/annotations/flatten.pdf", import.meta.url);
const XFDF = new URL("../../../fixtures/interchange/review.xfdf", import.meta.url);
const CERTIFIED_P3 = new URL("../../../fixtures/signed/certified-p3.pdf", import.meta.url);
const PROTECTED = new URL("../../../fixtures/encrypted/written/r6-user.pdf", import.meta.url);
/** Its open password, read from the sidecar: no password is written in a test. */
const PROTECTED_PASSWORD = written.files["r6-user.pdf"].password;

/**
 * The reader with `file` open in Comment mode, a name for comments chosen and no pickers, so files
 * download; `password` answers the prompt of a file that needs one.
 */
async function open(file: URL, password?: string): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    {
      script: () => {
        Reflect.deleteProperty(window, "showOpenFilePicker");
        Reflect.deleteProperty(window, "showSaveFilePicker");
        localStorage.setItem("lamina.comment.author", "Ada");
      },
    } as never,
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 900 }, bypassCSP: true },
  );
  const { page } = watched;
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(file.pathname);
  if (password !== undefined) {
    const prompt = page.getByRole("dialog", { name: "Enter the password" });
    await prompt.getByLabel("Password", { exact: true }).fill(password);
    await prompt.getByRole("button", { name: "Open", exact: true }).click();
  }
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Comment", exact: true }).click({ timeout: 30_000 });
  return watched;
}

const panel = (page: Page) => page.getByRole("complementary", { name: "Comments" });
const threads = (page: Page) => panel(page).locator(".paper-comment-thread");
const thread = (page: Page, note: string) =>
  threads(page).filter({ has: page.locator(".paper-comment-thread-note", { hasText: note }) });

/** The rows marked Hidden. */
const hiddenThreads = (page: Page) => threads(page).filter({ has: page.getByText("Hidden", { exact: true }) });

/** Opens the Comments panel on flatten.pdf and waits for its eleven threads; the first read can take over a second. */
async function openThreads(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Comments", exact: true }).click();
  await soon(() => threads(page).count()).toBe(11);
}

/** Where screenshots of the dialogs go, when asked for (LAMINA_PDF_E2E_SHOTS=<dir>). */
const SHOTS = env.LAMINA_PDF_E2E_SHOTS;

/** A screenshot of the page, when screenshots were asked for. */
async function shot(page: Page, name: string): Promise<void> {
  if (SHOTS === undefined) return;
  // After the dialog's entrance and the menu's exit have finished.
  await still(page);
  await page.screenshot({ path: `${SHOTS}/${BROWSER}-${name}.png` });
}

/** Opens the Comments panel's More menu item `name`. */
async function more(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: "Comments", exact: true }).click();
  await panel(page).getByRole("button", { name: "More comment actions" }).click();
  await page.getByRole("menuitem", { name, exact: true }).click();
}

/** One page of a saved file as pdf.js reads it: its annotations, and how many operators its content draws. */
interface SavedPage {
  readonly annotations: { subtype: string; contentsObj?: { str: string } }[];
  readonly operators: number;
}

/** Reads every page of the PDF `bytes`. */
async function pagesOf(bytes: Uint8Array): Promise<SavedPage[]> {
  const task = getDocument({ data: bytes, verbosity: 0 });
  try {
    const doc = await task.promise;
    const pages: SavedPage[] = [];
    for (let p = 1; p <= doc.numPages; p++) {
      const pdfPage = await doc.getPage(p);
      // Annotation mode 0 leaves the annotations out: this counts the page's own content.
      const { fnArray } = await pdfPage.getOperatorList({ annotationMode: 0 } as never);
      pages.push({ annotations: (await pdfPage.getAnnotations()) as never[], operators: fnArray.length });
    }
    return pages;
  } finally {
    await task.destroy();
  }
}

/** Downloads a copy of the document as it is and reads it back. */
async function savedPages(page: Page): Promise<SavedPage[]> {
  const download: Promise<Download> = started(page.waitForEvent("download"));
  await page.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Download a copy" }).click();
  return pagesOf(new Uint8Array(readFileSync(await (await download).path())));
}

/** Downloads a copy and reads the annotations of every page. */
async function saved(page: Page) {
  return (await savedPages(page)).flatMap((p) => p.annotations);
}

describe(`Import, export, flatten and the summary in ${BROWSER}`, () => {
  beforeAll(async () => {
    browser = await launch();
  });
  afterAll(async () => {
    await browser?.close();
  });

  it("[cap D.13 web round-trip] exports the comments as XFDF, and importing it again brings back two deleted ones", async () => {
    const watched = await open(REVIEW);
    const { page } = watched;
    await more(page, "Export comments…");
    const dialog = page.getByRole("dialog", { name: "Export comments" });
    await dialog.waitFor();
    await shot(page, "export");
    expect(await serious(page)).toEqual([]);
    const downloading: Promise<Download> = started(page.waitForEvent("download"));
    await dialog.getByRole("button", { name: "Save as…" }).click();
    const exported = await downloading;
    expect(exported.suggestedFilename()).toBe("review.xfdf");
    const xfdf = readFileSync(await exported.path(), "utf8");
    expect(xfdf).toContain("<xfdf");
    expect(xfdf).toContain("Check this");
    await expect.poll(() => threads(page).count()).toBe(6);

    // Two comments deleted, then the file imported: they are the two it brings back.
    for (const note of ["Second", "Struck"]) {
      await thread(page, note).locator(".paper-comment-thread-tick").click();
    }
    await panel(page).getByRole("button", { name: "Delete 2…" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Delete 2" }).click();
    await expect.poll(() => threads(page).count()).toBe(4);

    const chooser = started(page.waitForEvent("filechooser"));
    await panel(page).getByRole("button", { name: "More comment actions" }).click();
    await page.getByRole("menuitem", { name: "Import comments…" }).click();
    await (await chooser).setFiles(await exported.path());
    const importing = page.getByRole("dialog", { name: "Import comments" });
    // The import counts replies and pop-ups with their comments, so it names more than two.
    await importing.getByText(/\d+ new comments will be added/).waitFor();
    await shot(page, "import");
    expect(await serious(page)).toEqual([]);
    await importing.getByRole("button", { name: /^Import \d+ comments$/ }).click();
    await expect.poll(() => threads(page).count()).toBe(6);

    // A file made for another PDF says so, and offers "Import anyway".
    const other = xfdf.replaceAll("review.pdf", "other.pdf");
    const again = started(page.waitForEvent("filechooser"));
    await panel(page).getByRole("button", { name: "More comment actions" }).click();
    await page.getByRole("menuitem", { name: "Import comments…" }).click();
    await (await again).setFiles({ name: "other.xfdf", mimeType: "application/xml", buffer: Buffer.from(other) });
    const mismatch = page.getByRole("dialog", { name: "Import comments" });
    await mismatch.getByText("made for other.pdf").waitFor();
    await mismatch.getByRole("button", { name: "Import anyway" }).waitFor();
    expect(await serious(page)).toEqual([]);
    await mismatch.getByRole("button", { name: "Cancel" }).click();

    const texts = (await saved(page)).map((a) => a.contentsObj?.str ?? "");
    expect(["Second", "Struck"].map((note) => texts.some((t) => t.includes(note)))).toEqual([true, true]);
    await clean(watched);
  });

  it("exports only the comments the panel's search leaves shown, of a page that has more", async () => {
    const watched = await open(REVIEW);
    const { page } = watched;
    await page.getByRole("button", { name: "Comments", exact: true }).click();
    await panel(page).getByRole("textbox", { name: "Search comments" }).fill("Second");
    // The search waits for the document's first read of its threads, which can take over a second.
    await soon(() => threads(page).count()).toBe(1);
    await panel(page).getByRole("button", { name: "More comment actions" }).click();
    await page.getByRole("menuitem", { name: "Export comments…" }).click();
    const dialog = page.getByRole("dialog", { name: "Export comments" });
    await dialog.getByRole("combobox", { name: "Comments" }).selectOption("shown");
    const downloading: Promise<Download> = started(page.waitForEvent("download"));
    await dialog.getByRole("button", { name: "Save as…" }).click();
    const xfdf = readFileSync(await (await downloading).path(), "utf8");
    expect(["Second", "Check this", "Struck"].map((note) => xfdf.includes(note))).toEqual([true, false, false]);
    await clean(watched);
  });

  it("opens Import on an XFDF file dropped on the window, and leaves other drops alone", async () => {
    const watched = await open(REVIEW);
    const { page } = watched;
    const xfdf = readFileSync(XFDF, "utf8");
    // Whether the page took the drag over it and the drop, as a browser's default is stopped.
    const drop = (name: string, text: string) =>
      page.evaluate(
        ([name, text]) => {
          const data = new DataTransfer();
          data.items.add(new File([text], name));
          const fire = (type: string) => {
            const event = new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true });
            document.querySelector(".web-viewer")?.dispatchEvent(event);
            return event.defaultPrevented;
          };
          return [fire("dragover"), fire("drop")];
        },
        [name, text] as const,
      );
    // The Comment mode's listener is in once the toolbar is.
    await page.getByRole("toolbar", { name: "Comment tools" }).waitFor();
    expect(await drop("photo.png", "not comments")).toEqual([true, false]);
    // Over another question the drop does nothing: the browser's own default is still stopped.
    await page.getByRole("button", { name: "Comments", exact: true }).click();
    await thread(page, "Second").locator(".paper-comment-thread-tick").click();
    await panel(page).getByRole("button", { name: "Delete 1…" }).click();
    const question = page.getByRole("alertdialog");
    await question.waitFor();
    expect(await drop("review.xfdf", xfdf)).toEqual([true, true]);
    await question.getByRole("button", { name: "Cancel" }).click();
    await question.waitFor({ state: "detached" });
    expect(await page.getByRole("dialog", { name: "Import comments" }).count()).toBe(0);
    expect(await drop("review.xfdf", xfdf)).toEqual([true, true]);
    const dialog = page.getByRole("dialog", { name: "Import comments" });
    await dialog.getByText("review.xfdf").waitFor();
    await dialog.getByRole("button", { name: /^Import( anyway| \d+ comments)$/ }).waitFor();
    await shot(page, "import-dropped");
    await clean(watched);
  });

  // Page 1 of flatten.pdf holds ten comments, three of them hidden, and one reply
  // (https://github.com/laudebugs/laminapdf/issues/983).
  it("leaves hidden comments out of the toolbar's count of the page", async () => {
    const watched = await open(HIDDEN);
    await watched.page.getByText("8 comments on this page", { exact: true }).waitFor({ timeout: 30_000 });
    await shot(watched.page, "toolbar-hidden");
    await clean(watched);
  });

  // The panel's counts leave hidden comments out (https://github.com/laudebugs/laminapdf/issues/975).
  it("lists hidden comments in the panel and counts them apart, as Flatten does", async () => {
    const watched = await open(HIDDEN);
    const { page } = watched;
    await openThreads(page);
    await panel(page).getByText("8 comments · 8 open", { exact: true }).waitFor();
    await panel(page).getByRole("button", { name: "Filter", exact: true }).click();
    const open8 = page.getByRole("menuitemcheckbox", { name: "Open" });
    expect(await open8.locator(".paper-comments-filter-count").textContent()).toBe("8");
    await open8.click();
    await page.keyboard.press("Escape");
    await panel(page).getByText("8 of 8 shown", { exact: true }).waitFor();
    expect(await threads(page).count()).toBe(11);
    await panel(page).getByRole("button", { name: "More comment actions" }).click();
    await page.getByRole("menuitem", { name: "Flatten comments…", exact: true }).click();
    const dialog = page.getByRole("alertdialog", { name: "Flatten comments into the pages?" });
    await dialog.getByText("Not counted: 3 hidden comments, which stay as they are.", { exact: true }).waitFor();
    await dialog.getByRole("button", { name: "Flatten 8 comments", exact: true }).waitFor();
    await shot(page, "flatten-hidden");
    expect(await serious(page)).toEqual([]);
    await clean(watched);
  });

  // https://github.com/laudebugs/laminapdf/issues/983
  it("marks hidden rows, which Select all shown skips and a tick by hand adds", async () => {
    const watched = await open(HIDDEN);
    const { page } = watched;
    await openThreads(page);
    const hidden = hiddenThreads(page);
    expect(await hidden.count()).toBe(3);
    await panel(page).getByText("Select all shown", { exact: true }).click();
    await panel(page).getByRole("button", { name: "Delete 8…", exact: true }).waitFor();
    await hidden.first().locator(".paper-comment-thread-tick").click();
    await panel(page).getByRole("button", { name: "Delete 9…", exact: true }).waitFor();
    await shot(page, "panel-hidden");
    expect(await serious(page)).toEqual([]);
    await panel(page).getByText("Select all shown", { exact: true }).click();
    await panel(page)
      .getByRole("button", { name: /^Delete \d/ })
      .waitFor({ state: "detached" });
    await clean(watched);
  });

  // docs/bugs/comment-tick-never-shows/
  it("shows the tick on a ticked row", async () => {
    const watched = await open(HIDDEN);
    const { page } = watched;
    await openThreads(page);
    const [ticked, unticked] = [hiddenThreads(page).first(), hiddenThreads(page).nth(1)];
    const mark = ticked.locator(".paper-checkbox-check");
    expect(await mark.isVisible()).toBe(false);
    await ticked.locator(".paper-comment-thread-tick").click();
    await mark.waitFor();
    const fill = (box: Element) => getComputedStyle(box).backgroundColor;
    expect(await ticked.locator(".paper-checkbox-box").evaluate(fill)).not.toBe(
      await unticked.locator(".paper-checkbox-box").evaluate(fill),
    );
    await clean(watched);
  });

  it("[cap D.14 web round-trip] flattens the comments on this page into it, and another page keeps its annotations", async () => {
    const watched = await open(REVIEW);
    const { page } = watched;
    // Page 2 has a note of its own already; the one placed here is a second.
    const notes = (saved: SavedPage[]) => saved[1]?.annotations.filter((a) => a.subtype === "Text").length ?? 0;
    const own = notes(await savedPages(page));
    expect(own).toBeGreaterThan(0);
    // A note on page 2, which is then the page in view when Flatten opens.
    await page
      .getByRole("toolbar", { name: "Comment tools" })
      .getByRole("button", { name: "Note", exact: true })
      .click();
    const second = page.locator('.lamina-page[data-page-index="1"]');
    await second.scrollIntoViewIfNeeded();
    // The middle of the 300 pt page, clear of its own note at its top left: a click a fixed distance
    // from the window's top landed on that note wherever the scroll left the page there (macOS
    // WebKit), and selected it instead of placing a second.
    const middle = async () => {
      const box = await second.boundingBox();
      if (box === null) throw new Error("page 2 isn't drawn");
      return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    };
    const viewer = await page.locator(".web-viewer").boundingBox();
    if (viewer === null) throw new Error("no viewer");
    let point = await middle();
    const off = point.y - (viewer.y + viewer.height / 2);
    if (Math.abs(off) > viewer.height / 4) {
      await page.mouse.move(viewer.x + viewer.width / 2, viewer.y + viewer.height / 2);
      await page.mouse.wheel(0, off);
      await soon(async () => Math.abs((await middle()).y - (viewer.y + viewer.height / 2))).toBeLessThan(
        viewer.height / 4,
      );
      point = await middle();
    }
    await page.mouse.click(point.x, point.y);
    // The note is added after the click returns, which can take a while beside the toolbar's count.
    await soon(async () => notes(await savedPages(page))).toBe(own + 1);
    const before = await savedPages(page);

    await more(page, "Flatten comments…");
    const dialog = page.getByRole("alertdialog", { name: "Flatten comments into the pages?" });
    await dialog.waitFor();
    // The panel behind the dialog reads the threads on its own, which can take over a second.
    await soon(() => threads(page).count()).toBeGreaterThan(0);
    const total = await threads(page).count();
    await shot(page, "flatten");
    expect(await serious(page)).toEqual([]);
    await dialog.getByText(/^On this page/).click();
    expect(await dialog.getByRole("radio", { name: /^On this page/ }).isChecked()).toBe(true);
    await dialog.getByRole("button", { name: /^Flatten \d+ comments?$/ }).click();
    await soon(() => threads(page).count()).toBeLessThan(total);

    const after = await savedPages(page);
    // The note placed on page 2 is part of its content now, and the page's own note stays (it is not one of
    // the panel's threads); page 1 keeps its annotations as they were.
    expect(notes(after)).toBe(own);
    expect(after[1]?.operators).toBeGreaterThan(before[1]?.operators ?? 0);
    expect(after[0]?.annotations.length).toBe(before[0]?.annotations.length);
    expect(after[0]?.annotations.some((a) => a.subtype === "Highlight")).toBe(true);
    await clean(watched);
  });

  it("[cap D.14 web round-trip] flattens every comment, and the saved file no longer has them as comments", async () => {
    const watched = await open(REVIEW);
    const { page } = watched;
    await more(page, "Flatten comments…");
    const dialog = page.getByRole("alertdialog", { name: "Flatten comments into the pages?" });
    await dialog.getByRole("button", { name: /^Flatten \d+ comments$/ }).click();
    await expect.poll(() => threads(page).count()).toBeLessThan(6);
    const marks = (await saved(page)).filter((a) => a.subtype !== "Popup" && a.subtype !== "Link");
    // What is left are the comments flattening can't draw (a sound), not the highlights and notes.
    expect(marks.map((a) => a.subtype)).not.toContain("Highlight");
    expect(marks.map((a) => a.subtype)).not.toContain("Text");
    await clean(watched);
  });

  it("[cap D.15 web round-trip] makes a summary in a new tab and leaves the document as it was", async () => {
    const watched = await open(REVIEW);
    const { page } = watched;
    await more(page, "Comment summary…");
    const dialog = page.getByRole("dialog", { name: "Comment summary" });
    await dialog.waitFor();
    await shot(page, "summary");
    expect(await serious(page)).toEqual([]);
    // The new tab saves by download too, as this one does.
    await page.context().addInitScript(() => Reflect.deleteProperty(window, "showSaveFilePicker"));
    const tab = started(page.context().waitForEvent("page"));
    await dialog.getByRole("button", { name: "Create summary" }).click();
    const summary = await tab;
    await summary.locator(".web-viewer canvas").first().waitFor({ timeout: 60_000 });
    await dialog.getByText("The summary is open in a new tab.").waitFor();
    await dialog.getByRole("button", { name: "Close" }).first().click();
    // Print comment summary… opens the same dialog with Print… as its main button.
    await panel(page).getByRole("button", { name: "More comment actions" }).click();
    await page.getByRole("menuitem", { name: "Print comment summary…", exact: true }).click();
    const printing = page.getByRole("dialog", { name: "Comment summary" });
    await printing.getByRole("button", { name: "Print…" }).waitFor();
    expect(await printing.locator('button[data-variant="primary"]').innerText()).toBe("Print…");
    await printing.getByRole("button", { name: "Cancel" }).click();

    // The new tab holds an unsaved document of its own: its file has the summary's words.
    const download: Promise<Download> = started(summary.waitForEvent("download"));
    await summary.getByRole("button", { name: "More", exact: true }).click();
    await summary.getByRole("menuitem", { name: "Download a copy" }).click();
    const bytes = new Uint8Array(readFileSync(await (await download).path()));
    const task = getDocument({ data: bytes, verbosity: 0 });
    try {
      const doc = await task.promise;
      expect(doc.numPages).toBe(3);
      const text = (await (await doc.getPage(1)).getTextContent()).items
        .map((item) => ("str" in item ? item.str : ""))
        .join(" ");
      expect(text).toMatch(/Comments on|Comment summary/);
      expect(text).toContain("Check this");
    } finally {
      await task.destroy();
    }
    // The reviewed document still has its six comments and nothing unsaved.
    await expect.poll(() => threads(page).count()).toBe(6);
    await summary.close();
    await clean(watched);
  });

  it("makes a summary of a file that needs a password to open", async () => {
    const watched = await open(PROTECTED, PROTECTED_PASSWORD);
    const { page } = watched;
    await more(page, "Comment summary…");
    const dialog = page.getByRole("dialog", { name: "Comment summary" });
    const tab = started(page.context().waitForEvent("page"));
    await dialog.getByRole("button", { name: "Create summary" }).click();
    const summary = await tab;
    await summary.locator(".web-viewer canvas").first().waitFor({ timeout: 60_000 });
    await dialog.getByText("The summary is open in a new tab.").waitFor();
    await shot(page, "summary-protected");
    await shot(summary, "summary-protected-tab");
    await summary.close();
    await clean(watched);
  });

  it("[cap D.14 web round-trip] offers only a copy on a file certified at P3, and writes it with the open file unflattened", async () => {
    const watched = await open(CERTIFIED_P3);
    const { page } = watched;
    await page
      .getByRole("toolbar", { name: "Comment tools" })
      .getByRole("button", { name: "Note", exact: true })
      .click();
    const box = await page.locator('.lamina-page[data-page-index="0"]').boundingBox();
    if (box === null) throw new Error("the page isn't drawn");
    await page.mouse.click(box.x + 100, box.y + 100);
    await more(page, "Flatten comments…");
    const dialog = page.getByRole("alertdialog", { name: "Flatten comments into the pages?" });
    await dialog.waitFor();
    await dialog.getByText("Flattening will invalidate the signature.").waitFor();
    expect(await dialog.getByRole("button", { name: /^Flatten 1 comment$/ }).count()).toBe(0);
    await shot(page, "flatten-certified");
    expect(await serious(page)).toEqual([]);
    // The override and the history option too: the dialog's most warned state.
    await dialog.getByText("Also remove the comments from the file’s history").click();
    await dialog.getByText(/^I understand/).click();
    await dialog.getByRole("button", { name: "Flatten and rewrite…" }).waitFor();
    expect(await serious(page)).toEqual([]);
    await dialog.getByText(/^I understand/).click();
    await dialog.getByText("Also remove the comments from the file’s history").click();

    await dialog.getByRole("button", { name: "Flatten in a copy…" }).click();
    const ask = page.getByRole("alertdialog", { name: /without the certification\?$/ });
    const copy = started(page.waitForEvent("download"));
    await ask.getByRole("button", { name: /^Remove signature and/ }).click();
    const [written] = await pagesOf(new Uint8Array(readFileSync(await (await copy).path())));
    // The copy has the note drawn in, not as a comment; the open file still has it as one.
    expect(written?.annotations.some((a) => a.subtype === "Text")).toBe(false);
    await expect.poll(() => threads(page).count()).toBe(1);
    await clean(watched);
  });
});
