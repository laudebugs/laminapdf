// Edit mode in the desktop window, as a person uses it: text typed into a box drawn on the page,
// some of it in a font on the computer, a rectangle drawn, and pictures dropped from the file
// manager or pasted from the OS clipboard, each one unsaved step; saved in place and read back from
// the file by pdf.js. Page marks have their own scenarios (page-marks.e2e.ts).

import { Buffer } from "node:buffer";
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { platform } from "node:process";
import { $, browser, expect } from "@wdio/globals";
import { type ChainablePromiseElement, Key } from "webdriverio";
import {
  chosenOption,
  clickOption,
  closeEveryTab,
  fixture,
  invoke,
  openAndWait,
  openSelect,
  withText,
} from "../app.ts";
import { dialog, edit, readByPdfJs, reopen, save, TOOLBAR, waitUnsaved } from "../edit-mode.ts";
import { workingCopies } from "../paths.ts";

const dir = join(workingCopies, "content");
const PAGE = '.lamina-page[data-page-index="0"]';
const MOD = platform === "darwin" ? Key.Command : Key.Ctrl;
/** An 8-bit RGBA PNG, 64 by 32 pixels. */
const LOGO = fixture("fixtures", "content", "add", "logo-alpha.png");

/** A fresh copy of hello.pdf, to edit and save. */
function copyOfHello(name: string): string {
  const path = join(dir, name);
  copyFileSync(fixture("fixtures", "golden", "examples", "hello.pdf"), path);
  return path;
}

/**
 * A BMP picture, 96 by 48 red pixels (72 by 36 points), written to `name` in the working folder: a
 * kind the core can't read, which the webview converts to PNG.
 */
function redBmp(name: string): string {
  const [width, height] = [96, 48];
  const pixels = Buffer.alloc(width * height * 3);
  for (let i = 0; i < pixels.length; i += 3) pixels.set([0, 0, 255], i);
  const header = Buffer.alloc(54);
  header.write("BM", 0, "ascii");
  header.writeUInt32LE(54 + pixels.length, 2);
  header.writeUInt32LE(54, 10);
  header.writeUInt32LE(40, 14);
  header.writeInt32LE(width, 18);
  header.writeInt32LE(height, 22);
  header.writeUInt16LE(1, 26);
  header.writeUInt16LE(24, 28);
  header.writeUInt32LE(pixels.length, 34);
  const path = join(dir, name);
  writeFileSync(path, Buffer.concat([header, pixels]));
  return path;
}

/** The viewport position of (`x`, `y`) points from page 1's top-left (hello.pdf is US Letter). */
async function at(x: number, y: number): Promise<{ x: number; y: number }> {
  const box = await browser.execute((selector) => {
    const found = globalThis.document.querySelector(selector)?.getBoundingClientRect();
    return found === undefined ? undefined : { x: found.left, y: found.top, width: found.width };
  }, PAGE);
  if (box === undefined) throw new Error("page 1 isn't shown");
  const scale = box.width / 612;
  return { x: Math.round(box.x + x * scale), y: Math.round(box.y + y * scale) };
}

/** A press at `from` and a release at `to`, in page points, with the mouse. */
async function drag(from: [number, number], to: [number, number]): Promise<void> {
  const a = await at(...from);
  const b = await at(...to);
  await browser
    .action("pointer", { parameters: { pointerType: "mouse" } })
    .move({ origin: "viewport", ...a })
    .down({ button: 0 })
    .move({ origin: "viewport", x: Math.round((a.x + b.x) / 2), y: Math.round((a.y + b.y) / 2) })
    .move({ origin: "viewport", ...b })
    .up({ button: 0 })
    .perform();
}

/** A click at (`x`, `y`) points on page 1. */
async function click(x: number, y: number): Promise<void> {
  const point = await at(x, y);
  await browser
    .action("pointer", { parameters: { pointerType: "mouse" } })
    .move({ origin: "viewport", ...point })
    .down({ button: 0 })
    .up({ button: 0 })
    .perform();
}

/**
 * Clicks (`x`, `y`) points on page 1 until the inspector names the object there `heading`: a file
 * just opened reads its objects after it is drawn, so an early click can find none.
 */
async function selectByClick(x: number, y: number, heading: string): Promise<void> {
  const named = $(`//*[contains(@class, "paper-inspector")]//h2[normalize-space(.)=${JSON.stringify(heading)}]`);
  await browser.waitUntil(
    async () => {
      await click(x, y);
      return named.waitForDisplayed({ timeout: 2_000 }).then(
        () => true,
        () => false,
      );
    },
    { timeout: 30_000, interval: 100, timeoutMsg: `a click didn't select the ${heading}` },
  );
}

/** The inspector's field labelled `label`. */
function field(label: string) {
  return $(
    `//*[contains(@class, "paper-inspector")]//input[@aria-label=${JSON.stringify(label)} or @id=(//label[normalize-space(.)=${JSON.stringify(label)}]/@for)]`,
  );
}

/** The opacity the inspector shows, such as "50%". */
async function opacityShown(): Promise<string> {
  const output = $('//*[contains(@class, "paper-inspector")]//output[contains(@class, "paper-content-opacity-value")]');
  await output.waitForDisplayed({ timeoutMsg: "the inspector shows no opacity" });
  return output.getText();
}

/** Picks `name` in the Insert symbol dialog, from the inspector of the box being typed into. */
async function symbol(name: string): Promise<void> {
  await $('//*[contains(@class, "paper-inspector")]//button[normalize-space(.)="Insert symbol…"]').click();
  const picker = await dialog("Insert symbol");
  await picker.$("aria/Search symbols").setValue(name);
  await picker.$(`//button[@aria-label=${JSON.stringify(name)} or normalize-space(.)=${JSON.stringify(name)}]`).click();
  await picker.$("button=Done").click();
  await picker.waitForDisplayed({ reverse: true, timeoutMsg: "Insert symbol stayed open" });
}

/** Waits until the box holds `text`; a timeout says what it held. */
async function typedInto(box: ChainablePromiseElement, text: string): Promise<void> {
  let held = "";
  await browser
    .waitUntil(
      async () => {
        held = await box.getValue();
        return held === text;
      },
      { timeoutMsg: "" },
    )
    .catch(() => {
      throw new Error(`the box holds ${JSON.stringify(held)}, not ${JSON.stringify(text)}`);
    });
}

/** Families to prefer, one each OS ships: the test picks the first one listed, else any. */
const KNOWN_FAMILIES = ["Arial", "DejaVu Sans", "Liberation Sans", "Helvetica Neue"];

/**
 * Chooses a font on the computer in the inspector's Font select and waits until it is read: the
 * select then shows it as the chosen font. Returns its family.
 */
async function chooseComputerFont(): Promise<string> {
  await browser.waitUntil(async () => (await chosenOption(".paper-inspector", "Font")) !== undefined, {
    timeoutMsg: "the inspector shows no Font select",
  });
  await openSelect(".paper-inspector", "Font");
  // The computer's fonts are listed once the reader has asked for them, the first time it is open.
  const computerFont = () =>
    browser.execute((known) => {
      const document = globalThis.document;
      const header = (group: Element) =>
        document.getElementById(group.getAttribute("aria-labelledby") ?? "")?.textContent;
      const computer = [...document.querySelectorAll('[role="listbox"] [role="group"]')].find((g) =>
        header(g)?.startsWith("On this"),
      );
      const options = [...(computer?.querySelectorAll('[role="option"]:not([aria-disabled="true"])') ?? [])];
      const labels = options.map(
        (o) => document.getElementById(o.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
      );
      return known.find((name) => labels.includes(name)) ?? labels[0];
    }, KNOWN_FAMILIES);
  let family: string | undefined;
  await browser.waitUntil(
    async () => {
      family = await computerFont();
      return family !== undefined;
    },
    { timeoutMsg: "the font select lists no font on the computer" },
  );
  if (family === undefined) throw new Error("the font select lists no font on the computer");
  await clickOption(family);
  // The select shows the font once it is read and set: until then it shows the font before.
  const chosen = family;
  await browser.waitUntil(async () => (await chosenOption(".paper-inspector", "Font")) === chosen, {
    timeoutMsg: `${chosen} wasn't read`,
  });
  return chosen;
}

/**
 * The `BaseFont` names in the file at `path`. Read from its bytes: the save appends the added font's
 * dictionary uncompressed, and pdf.js doesn't name the fonts it loads.
 */
function embeddedFonts(path: string): string[] {
  return [...readFileSync(path, "latin1").matchAll(/\/BaseFont\s*\/([A-Za-z0-9+_-]+)/g)].map((m) => m[1] ?? "");
}

/** A font name without spaces, its subset tag or case: "ABCDEF+ArialMT" → "arialmt". */
function squashed(name: string): string {
  return name
    .replace(/^[A-Z]{6}\+/, "")
    .replaceAll(" ", "")
    .toLowerCase();
}

/**
 * Waits for the inspector to name the selected object `heading`. One selector, since a chained
 * `$` doesn't wait for the panel it starts from.
 */
async function inspecting(heading: string): Promise<void> {
  await $(
    `//*[contains(@class, "paper-inspector")]//h2[normalize-space(.)=${JSON.stringify(heading)}]`,
  ).waitForDisplayed({
    timeoutMsg: `the inspector didn't show a ${heading}`,
  });
}

describe("Edit mode", () => {
  before(() => {
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
  });
  afterEach(closeEveryTab);

  it("[cap A.01 desktop round-trip] [cap A.12 desktop round-trip] types text and a symbol into a box drawn on the page, saves it, and finds it again", async () => {
    const path = copyOfHello("text.pdf");
    await edit(path);
    await $(TOOLBAR).$("aria/Add text").click();
    await drag([72, 200], [330, 200]);
    const box = $("aria/New text box on page 1, edit text");
    await box.waitForDisplayed({ timeoutMsg: "no box to type into" });
    // Typed into the box itself: WebDriver focuses it first, where keys sent to the window can
    // arrive before it has the focus.
    await box.addValue("Reviewed ");
    await typedInto(box, "Reviewed ");
    await symbol("right arrow");
    await typedInto(box, "Reviewed →");
    await box.addValue(" done");
    await typedInto(box, "Reviewed → done");
    await browser.keys(Key.Escape);
    await waitUnsaved(1, "the text box");
    await inspecting("Text box");

    await save("text.pdf");
    // pdf.js reads the symbol, set in another font, as an item of its own.
    expect((await readByPdfJs(path)).text).toMatch(/Reviewed\s+→\s+done/);
    // Opened again, a click on it selects the box.
    await reopen(path);
    await selectByClick(80, 205, "Text box");
  });

  it("[cap B.05 desktop round-trip] draws a rectangle, saves it, and finds it again", async () => {
    const path = copyOfHello("shape.pdf");
    const before = (await readByPdfJs(path)).paths;
    await edit(path);
    await $(TOOLBAR).$("aria/Choose shape").click();
    const rectangle = $('//*[@role="menuitemradio"][contains(normalize-space(.), "Rectangle")]');
    await rectangle.waitForDisplayed({ timeoutMsg: "no Rectangle in Choose shape" });
    await rectangle.click();
    // The menu's closing covers the page for a moment: the press waits until it has gone.
    await rectangle.waitForExist({ reverse: true, timeoutMsg: "Choose shape's menu stayed open" });
    await drag([100, 120], [220, 170]);
    await inspecting("Rectangle");
    await waitUnsaved(1, "the rectangle");

    await save("shape.pdf");
    expect((await readByPdfJs(path)).paths).toBeGreaterThan(before);
    await reopen(path);
    await selectByClick(110, 130, "Rectangle");
  });
});

describe("Fonts on the computer in Edit mode", () => {
  before(() => mkdirSync(dir, { recursive: true }));
  afterEach(closeEveryTab);

  it("sets new text in a font on the computer, and the saved file embeds it", async () => {
    const path = copyOfHello("computer-font.pdf");
    await edit(path);
    await $(TOOLBAR).$("aria/Add text").click();
    await drag([72, 200], [330, 200]);
    const box = $("aria/New text box on page 1, edit text");
    await box.waitForDisplayed({ timeoutMsg: "no box to type into" });
    const family = await chooseComputerFont();
    await box.addValue("Set on this computer");
    await typedInto(box, "Set on this computer");
    await browser.keys(Key.Escape);
    await waitUnsaved(1, "the text box");
    await save("computer-font.pdf");
    expect((await readByPdfJs(path)).text).toContain("Set on this computer");
    expect(
      embeddedFonts(path)
        .map(squashed)
        .some((name) => name.startsWith(squashed(family))),
    ).toBe(true);
  });
});

describe("Pictures from the OS in Edit mode", () => {
  before(() => mkdirSync(dir, { recursive: true }));
  afterEach(closeEveryTab);

  it("[cap B.01 desktop write] [cap B.02 desktop write] [cap B.04 desktop round-trip] [cap B.09 desktop round-trip] places a picture dropped from the file manager, converted from a kind the core can't read, then turns and fades it", async () => {
    const path = copyOfHello("dropped.pdf");
    const before = (await readByPdfJs(path)).images;
    await edit(path);
    const point = await at(300, 200);
    await invoke("e2e_drop", { paths: [redBmp("red.bmp")], x: point.x, y: point.y });
    await inspecting("Image");
    await waitUnsaved(1, "the dropped picture");

    // Turned by its field, then faded to half. WebKitGTK's WebDriver moves no range input by keys
    // or by the pointer, so the slider is set as Playwright's fill sets it in the web's scenario:
    // its value and an input event, then the blur that lets it go.
    await field("Rotate").setValue("30");
    await browser.keys(Key.Enter);
    await waitUnsaved(2, "the turn");
    await browser.execute(() => {
      const slider = globalThis.document.getElementById("content-opacity");
      if (!(slider instanceof HTMLInputElement)) throw new Error("no opacity slider");
      slider.focus();
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(slider, "50");
      slider.dispatchEvent(new Event("input", { bubbles: true }));
      slider.blur();
    });
    await waitUnsaved(3, "the fade");
    expect(await opacityShown()).toBe("50%");

    await save("dropped.pdf");
    expect((await readByPdfJs(path)).images).toBe(before + 1);
    // Opened again, a click on its middle selects it, as faded as it was.
    await reopen(path);
    await selectByClick(300, 200, "Image");
    expect(await opacityShown()).toBe("50%");
  });

  it("names a picture dropped outside Edit mode as a file that doesn't open, and places nothing", async () => {
    const path = copyOfHello("viewed.pdf");
    await openAndWait(path);
    const point = await at(300, 200);
    await invoke("e2e_drop", { paths: [redBmp("viewed.bmp")], x: point.x, y: point.y });
    await withText("Only PDF files open in Lamina PDF: viewed.bmp").waitForDisplayed({
      timeoutMsg: "no toast named the picture",
    });
    expect(await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)).toBe(0);
  });

  for (const asPixels of [false, true]) {
    const what = asPixels ? "a picture copied in another app" : "a picture file copied in the file manager";
    it(`pastes ${what} with ${platform === "darwin" ? "⌘V" : "Ctrl+V"}`, async () => {
      const name = asPixels ? "pasted-pixels.pdf" : "pasted-file.pdf";
      const path = copyOfHello(name);
      const before = (await readByPdfJs(path)).images;
      await edit(path);
      await invoke("e2e_copy_picture", { path: LOGO, asPixels });
      await browser.keys([MOD, "v"]);
      await inspecting("Image");
      await waitUnsaved(1, "the pasted picture");

      await save(name);
      expect((await readByPdfJs(path)).images).toBe(before + 1);
    });
  }
});
