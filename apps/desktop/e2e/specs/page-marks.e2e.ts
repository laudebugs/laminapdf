// The Page marks dialog and Manage page marks in the desktop window, as a person uses them: a
// watermark, a header and footer, and Bates numbers each added as one unsaved step, saved in place
// and read back from the file by pdf.js. Opened again, Manage page marks lists each mark from what
// the engine reads of the file, and changes or takes off the one chosen.

import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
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

/** Opens Manage page marks and presses the button named `name`'s start, `start`. */
async function manage(start: string): Promise<void> {
  await pageMarks("Manage page marks…");
  const list = await dialog("Manage page marks");
  const button = list.$(`.//button[starts-with(@aria-label, ${JSON.stringify(start)})]`);
  await button.waitForDisplayed({ timeoutMsg: `Manage page marks lists no ${start}` });
  await button.click();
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

    // And Remove takes it off every page, as one step.
    await reopen(path);
    await manage("Remove Watermark: FINAL");
    await waitUnsaved(1, "the removed watermark");
    await undoAndRedo("the removed watermark");
    await save("watermark.pdf");
    expect(await textOf(path, 1)).not.toContain("FINAL");
    expect(await textOf(path, 5)).not.toContain("FINAL");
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
    // Each token goes in where the caret is, at the end of what was typed.
    const left = labelled(add, "Footer, left");
    await left.setValue("Sheet ");
    await add.$("aria/Page, inserts the page number").click();
    await left.addValue(" of ");
    await add.$("aria/Pages, inserts the number of pages").click();
    await browser.waitUntil(async () => (await left.getValue()) === "Sheet [Page] of [Pages]", {
      timeoutMsg: `the footer reads "${await left.getValue()}"`,
    });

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
    await save("header-footer.pdf");
    expect(await textOf(path, 1)).toContain("Sheet 1 of 1");

    // Opened again, Manage page marks lists it with its tokens, and Remove takes it off.
    await reopen(path);
    await manage("Remove Header and footer: Sheet [Page] of [Pages]");
    await waitUnsaved(1, "the removed header and footer");
    await save("header-footer.pdf");
    expect(await textOf(path, 1)).not.toContain("Sheet 1 of 1");
  });
});

describe("Bates numbers in Edit mode", () => {
  before(() => mkdirSync(dir, { recursive: true }));
  afterEach(closeEveryTab);

  it("[cap C.14 desktop round-trip] numbers every page with a Bates number, then changes the prefix from Manage page marks", async () => {
    const path = copyOf(FIVE_PAGES, "bates.pdf");
    await edit(path);
    await pageMarks("Bates numbers…");
    const add = await dialog("Page marks");
    await labelled(add, "Prefix").setValue("NHT-");
    await press(add, "Add Bates numbers");
    await waitUnsaved(1, "the Bates numbers");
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
  });
});
