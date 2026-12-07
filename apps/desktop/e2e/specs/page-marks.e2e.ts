// The Page marks dialog and Manage page marks in the desktop window, as a person uses them: a
// watermark, a header and footer, and Bates numbers each added as one unsaved step, saved in place
// and read back from the file by pdf.js. Opened again, Manage page marks lists each mark from what
// the engine reads of the file, and changes or takes off the one chosen.

import { copyFileSync, mkdirSync } from "node:fs";
import { basename, join } from "node:path";
import { browser, expect } from "@wdio/globals";
import type { ChainablePromiseElement } from "webdriverio";
import { closeEveryTab, fixture, menuClick } from "../app.ts";
import { dialog, edit, pageMarks, readByPdfJs, reopen, save, waitUnsaved } from "../edit-mode.ts";
import { workingCopies } from "../paths.ts";

const dir = join(workingCopies, "page-marks");
/** Five pages, so a mark can be checked on more than the first. */
const FIVE_PAGES = "organise_pages.pdf";

/** A fresh copy of the example `name`, to edit and save. */
function copyOf(name: string, as: string): string {
  const path = join(dir, as);
  copyFileSync(fixture("fixtures", "golden", "examples", name), path);
  return path;
}

/** The text pdf.js reads on page `number` of `path`. */
async function textOf(path: string, number: number): Promise<string> {
  return (await readByPdfJs(path, number)).text;
}

/**
 * The text field of the open watermark dialog: the field labelled Text, not the radio button of the
 * same name that chooses words over a picture.
 */
function watermarkWords(within: ChainablePromiseElement) {
  return within.$('.//input[not(@type="radio") and not(@type="checkbox")]');
}

/** The open dialog's field labelled `label`. */
function labelled(within: ChainablePromiseElement, label: string) {
  return within.$(`aria/${label}`);
}

/**
 * Puts the caret at `at` in the field that has the focus. WebKitGTK's WebDriver sends the arrow
 * keys but moves no caret, so the page moves it, as the web's scenario does with Playwright. It
 * waits two frames first: a token button puts the caret back after its token in the next frame,
 * which would otherwise undo this.
 */
async function caretAt(at: number): Promise<void> {
  await browser.executeAsync((to: number, done: () => void) => {
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        const input = globalThis.document.activeElement;
        if (input instanceof HTMLInputElement) input.setSelectionRange(to, to);
        done();
      }),
    );
  }, at);
}

/** Waits until `field` reads `text`. */
async function reads(field: ChainablePromiseElement, text: string): Promise<void> {
  let last = "";
  try {
    await browser.waitUntil(async () => {
      last = await field.getValue();
      return last === text;
    });
  } catch {
    throw new Error(`the field reads "${last}", not "${text}"`);
  }
}

/** Clicks the dialog's `name` button once it is on. */
async function press(within: ChainablePromiseElement, name: string): Promise<void> {
  const button = within.$(`button=${name}`);
  await browser.waitUntil(() => button.isEnabled(), { timeoutMsg: `${name} stayed off` });
  await button.click();
}

/** Undo takes the whole mark back and Redo puts it again: one step, however many pages it is on. */
async function undoAndRedo(why: string): Promise<void> {
  await menuClick("cmd:edit.undo");
  await waitUnsaved(0, `${why}, undone`);
  await menuClick("cmd:edit.redo");
  await waitUnsaved(1, `${why}, redone`);
}

/** Opens Manage page marks and presses the first button whose name starts with `start`. */
async function manage(start: string): Promise<void> {
  await pageMarks("Manage page marks…");
  const list = await dialog("Manage page marks");
  const button = list.$(`.//button[starts-with(@aria-label, ${JSON.stringify(start)})]`);
  await button.waitForDisplayed({ timeoutMsg: `Manage page marks lists no ${start}` });
  await button.click();
}

/**
 * Opens `path` again, takes the mark Manage page marks names `name` off as one step that Undo takes
 * back, saves, and checks that `words` are on none of `pages`.
 */
async function removeAfterReopen(path: string, name: string, words: string, pages: readonly number[]): Promise<void> {
  await reopen(path);
  await manage(`Remove ${name}`);
  await waitUnsaved(1, `${name}, removed`);
  await undoAndRedo(`${name}, removed`);
  await save(basename(path));
  for (const number of pages) expect(await textOf(path, number)).not.toContain(words);
}

describe("A watermark in Edit mode", () => {
  before(() => mkdirSync(dir, { recursive: true }));
  afterEach(closeEveryTab);

  it("[cap B.10 desktop round-trip] adds a watermark to every page, then edits it and removes it from Manage page marks after a save and reopen", async () => {
    const path = copyOf(FIVE_PAGES, "watermark.pdf");
    await edit(path);
    await pageMarks("Watermark…");
    const add = await dialog("Page marks");
    await watermarkWords(add).setValue("DRAFT");
    await press(add, "Add watermark");
    await waitUnsaved(1, "the watermark");
    await undoAndRedo("the watermark");
    await save("watermark.pdf");
    expect(await textOf(path, 1)).toContain("DRAFT");
    expect(await textOf(path, 5)).toContain("DRAFT");

    // Opened again, Manage page marks finds it, and Edit changes its words on every page.
    await reopen(path);
    await manage("Edit Watermark: DRAFT");
    const editing = await dialog("Edit watermark");
    const words = watermarkWords(editing);
    expect(await words.getValue()).toBe("DRAFT");
    await words.setValue("FINAL");
    await press(editing, "Update watermark");
    await waitUnsaved(1, "the changed watermark");
    await save("watermark.pdf");
    expect(await textOf(path, 2)).toContain("FINAL");
    expect(await textOf(path, 2)).not.toContain("DRAFT");

    // And Remove takes it off every page.
    await removeAfterReopen(path, "Watermark: FINAL", "FINAL", [1, 5]);
  });
});

describe("A header and footer in Edit mode", () => {
  before(() => mkdirSync(dir, { recursive: true }));
  afterEach(closeEveryTab);

  it("[cap C.14 desktop round-trip] adds a header and footer with page tokens to the range chosen, refusing a page the file doesn't have", async () => {
    const path = copyOf("hello.pdf", "header-footer.pdf");
    await edit(path);
    await pageMarks("Header & footer…");
    const add = await dialog("Page marks");
    // A token goes in where the caret is: between the two spaces, then at the end.
    const left = labelled(add, "Footer, left");
    await left.setValue("Sheet  of ");
    await caretAt(6);
    await add.$("aria/Page, inserts the page number").click();
    await reads(left, "Sheet [Page] of ");
    await caretAt("Sheet [Page] of ".length);
    await add.$("aria/Pages, inserts the number of pages").click();
    await reads(left, "Sheet [Page] of [Pages]");

    // A range that names a page the file doesn't have waits until it names one it has.
    await add.$('.//label[normalize-space(.)="A range"]').click();
    const range = labelled(add, "Page range");
    await range.setValue("1-30");
    await add
      .$('.//*[contains(text(), "no page 30")]')
      .waitForDisplayed({ timeoutMsg: "the range past the last page wasn't refused" });
    expect(await add.$("button=Add header and footer").isEnabled()).toBe(false);
    await range.setValue("1");
    await press(add, "Add header and footer");
    await waitUnsaved(1, "the header and footer");
    await undoAndRedo("the header and footer");
    await save("header-footer.pdf");
    expect(await textOf(path, 1)).toContain("Sheet 1 of 1");
  });

  it("[cap C.14 desktop round-trip] changes a header's words from Manage page marks after a save and reopen, then removes it", async () => {
    const path = copyOf(FIVE_PAGES, "header-edit.pdf");
    await edit(path);
    await pageMarks("Header & footer…");
    const add = await dialog("Page marks");
    await labelled(add, "Header, centre").setValue("For review");
    await press(add, "Add header and footer");
    await waitUnsaved(1, "the header");
    await save("header-edit.pdf");

    await reopen(path);
    await manage("Edit Header and footer: For review");
    const editing = await dialog("Edit header and footer");
    const centre = labelled(editing, "Header, centre");
    expect(await centre.getValue()).toBe("For review");
    await centre.setValue("Approved");
    await press(editing, "Update header and footer");
    await waitUnsaved(1, "the changed header");
    await save("header-edit.pdf");
    expect(await textOf(path, 4)).toContain("Approved");
    expect(await textOf(path, 4)).not.toContain("For review");

    await removeAfterReopen(path, "Header and footer: Approved", "Approved", [1, 5]);
  });
});

describe("Bates numbers in Edit mode", () => {
  before(() => mkdirSync(dir, { recursive: true }));
  afterEach(closeEveryTab);

  it("[cap C.14 desktop round-trip] numbers every page with a Bates number, changes the prefix from Manage page marks after a save and reopen, then removes them", async () => {
    const path = copyOf(FIVE_PAGES, "bates.pdf");
    await edit(path);
    await pageMarks("Bates numbers…");
    const add = await dialog("Page marks");
    await labelled(add, "Prefix").setValue("NHT-");
    await press(add, "Add Bates numbers");
    await waitUnsaved(1, "the Bates numbers");
    await undoAndRedo("the Bates numbers");
    await save("bates.pdf");
    expect(await textOf(path, 1)).toContain("NHT-000001");
    expect(await textOf(path, 5)).toContain("NHT-000005");

    await reopen(path);
    await manage("Edit Bates numbers: NHT-000001");
    const editing = await dialog("Edit Bates numbers");
    await labelled(editing, "Prefix").setValue("ACME-");
    await press(editing, "Update Bates numbers");
    await waitUnsaved(1, "the changed Bates numbers");
    await save("bates.pdf");
    expect(await textOf(path, 3)).toContain("ACME-000003");
    expect(await textOf(path, 3)).not.toContain("NHT-");

    await removeAfterReopen(path, "Bates numbers: ACME-000001", "ACME-", [1, 3, 5]);
  });
});
