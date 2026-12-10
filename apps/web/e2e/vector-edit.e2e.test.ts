// The points, paint, clipping and masks of what a file already drew (Paper A05), in the built
// reader, in this run's browser, with the real mouse and keyboard: a red rectangle is opened in
// Edit points, one corner is moved and a point added from the inspector, and it is filled teal; a
// shape the file clips has its clipping released from the inspector, and a shape drawn through a
// soft mask has its mask removed from the context menu. Saved, the file is read back by the
// library (the paths, their paint, no clip and no mask) and opened again in the reader.

import { readFileSync, writeFileSync } from "node:fs";
import { Document, init } from "@laminapdf/sdk";
import type { Browser, Download, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, serious, started, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;
const PAGE = '.lamina-page[data-page-index="0"]';
const WIDTH = 612;
const HEIGHT = 792;

/** A PDF of `objects` (the text of objects 1, 2, …), with its table of offsets. */
function pdf(objects: readonly string[]): Uint8Array {
  let out = "%PDF-1.7\n";
  const offsets: number[] = [];
  objects.forEach((body, i) => {
    offsets.push(out.length);
    out += `${i + 1} 0 obj\n${body}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const offset of offsets) out += `${String(offset).padStart(10, "0")} 00000 n \n`;
  out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, "latin1");
}

/** A stream object. */
const stream = (dict: string, data: string) => `<< ${dict} /Length ${data.length} >>\nstream\n${data}\nendstream`;

/**
 * A page of a red rectangle, a green one the file clips to a smaller rectangle, and a blue one it
 * draws through a soft mask. In page space (points from the top-left): the red one is x 100 to 300,
 * y 92 to 192; the green one's clip is x 350 to 500, y 92 to 192; the blue one is x 100 to 300, y 392
 * to 492.
 */
function page(): Uint8Array {
  const content = [
    "1 0 0 rg 100 600 200 100 re f",
    "q 350 600 150 100 re W n 0 1 0 rg 300 550 300 200 re f Q",
    "q /GS1 gs 0 0 1 rg 100 300 200 100 re f Q",
  ].join("\n");
  return pdf([
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${WIDTH} ${HEIGHT}] /Contents 4 0 R /Resources << /ExtGState << /GS1 5 0 R >> >> >>`,
    stream("", content),
    "<< /Type /ExtGState /SMask << /Type /Mask /S /Luminosity /G 6 0 R >> >>",
    stream(
      `/Type /XObject /Subtype /Form /BBox [0 0 ${WIDTH} ${HEIGHT}] /Group << /S /Transparency /CS /DeviceGray >>`,
      `1 g 0 0 ${WIDTH} ${HEIGHT} re f`,
    ),
  ]);
}

/** Writes `bytes` where the file chooser can take them. */
function written(bytes: Uint8Array | Buffer, name: string): string {
  const path = `${process.env.TMPDIR ?? "/tmp"}/${name}-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  writeFileSync(path, bytes);
  return path;
}

/** The reader with the PDF `bytes` open in Edit mode, no file pickers of the browser's own. */
async function edit(bytes: Uint8Array): Promise<Watched> {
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
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1200 }, bypassCSP: true },
  );
  const chooser = started(watched.page.waitForEvent("filechooser"));
  await watched.page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(written(bytes, "vector.pdf"));
  await watched.page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await watched.page.getByRole("button", { name: "Edit", exact: true }).click();
  await watched.page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  return watched;
}

const inspectorOf = (p: Page) => p.getByRole("complementary", { name: "Page content" });

/** The viewport position of (`x`, `y`) points from page 1's top-left. */
async function at(p: Page, x: number, y: number): Promise<{ x: number; y: number }> {
  const box = await p.locator(PAGE).boundingBox();
  if (box === null) throw new Error("page 1 isn't shown");
  const scale = box.width / WIDTH;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** Clicks (`x`, `y`) points until what is there is picked: the page's objects are read in the background. */
async function clickWhenRead(p: Page, x: number, y: number, heading: string): Promise<void> {
  const title = inspectorOf(p).getByRole("heading", { name: heading });
  await expect
    .poll(
      async () => {
        const point = await at(p, x, y);
        await p.mouse.move(point.x, point.y, { steps: 3 });
        await p.mouse.click(point.x, point.y);
        return title.isVisible();
      },
      { timeout: 30_000 },
    )
    .toBe(true);
}

/** The count of unsaved changes the top bar says, once it says `count`. */
async function changes(p: Page, count: number): Promise<void> {
  const text = count === 1 ? "1 unsaved change" : `${count} unsaved changes`;
  await expect.poll(() => p.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toBe(text);
}

/** Saves (a download) and returns the file. */
async function save(p: Page): Promise<Uint8Array> {
  const download: Promise<Download> = started(p.waitForEvent("download"));
  await p.getByRole("button", { name: "Download", exact: true }).click();
  return new Uint8Array(readFileSync(await (await download).path()));
}

/** Types `value` into the inspector's field `name` and commits it with Enter. */
async function setField(p: Page, name: string, value: number): Promise<void> {
  const field = inspectorOf(p).getByRole("textbox", { name, exact: true });
  await field.fill(String(value));
  await field.press("Enter");
}

describe(`vector edits of what a file already drew in ${BROWSER}`, () => {
  beforeAll(async () => {
    await init({ extract: true });
    browser = await launch();
  });

  afterAll(async () => {
    await browser?.close();
  });

  it("[cap B.07 web round-trip] [cap B.11 web round-trip] edits a path's points, repaints it, releases a clip and a mask, saves, and finds the change", async () => {
    const watched = await edit(page());
    const { page: view } = watched;
    const inspector = inspectorOf(view);

    // The red rectangle: picked, then opened in Edit points, on its first of four points.
    await clickWhenRead(view, 200, 140, "Shape");
    await inspector.getByRole("button", { name: "Edit points" }).click();
    await inspector.getByText("point 1 of 4").waitFor();
    await expect.poll(() => view.locator(".lamina-content-point-anchor").count()).toBe(4);
    expect(await serious(view)).toEqual([]);

    // A point moved by typing its X, which is what a drag does; one added after it.
    await setField(view, "X", 60);
    await changes(view, 1);
    await expect.poll(() => view.locator(".lamina-content-point-anchor.is-selected").count()).toBe(1);
    await inspector.getByRole("button", { name: "Add point after" }).click();
    await changes(view, 2);
    await inspector.getByText("point 2 of 5").waitFor();
    await expect.poll(() => view.locator(".lamina-content-point-anchor").count()).toBe(5);

    // The selected point dragged by the mouse.
    const selected = await view.locator(".lamina-content-point-anchor.is-selected").boundingBox();
    if (selected === null) throw new Error("no selected point");
    const [sx, sy] = [selected.x + selected.width / 2, selected.y + selected.height / 2];
    await view.mouse.move(sx, sy);
    await view.mouse.down();
    await view.mouse.move(sx + 20, sy - 20, { steps: 5 });
    await view.mouse.up();
    await changes(view, 3);

    // Done goes back to the shape's fields, and Fill repaints it.
    await inspector.getByRole("button", { name: "Done", exact: true }).click();
    await inspector.getByRole("heading", { name: "Shape" }).waitFor();
    await inspector.getByRole("group", { name: "Fill" }).getByRole("button", { name: "Teal" }).click();
    await changes(view, 4);

    // The green shape the file clips: its clipping is released from the inspector.
    await clickWhenRead(view, 420, 140, "Shape");
    await inspector.getByText("Clipped to a shape by the original file.").waitFor();
    await inspector.getByRole("button", { name: "Release clipping" }).click();
    await changes(view, 5);

    // The blue shape drawn through a mask: removed from the context menu.
    await clickWhenRead(view, 200, 440, "Shape");
    const point = await at(view, 200, 440);
    await view.mouse.click(point.x, point.y, { button: "right" });
    await view.getByRole("menuitem", { name: "Release mask" }).click();
    await changes(view, 6);
    expect(await serious(view)).toEqual([]);

    // Undo and Redo move the last step.
    await view.locator(".paper-top-bar").getByRole("button", { name: /^Undo/ }).click();
    await changes(view, 5);
    await view.locator(".paper-top-bar").getByRole("button", { name: /^Redo/ }).click();
    await changes(view, 6);

    const bytes = await save(view);
    {
      using doc = Document.open(bytes);
      const objects = doc.content.objects(0);
      // No clip and no mask is left on any object.
      expect(objects.filter((o) => o.clipped || o.masked)).toEqual([]);
      const [red] = objects.filter((o) => o.kind === "path" && !o.readOnly);
      if (red === undefined) throw new Error("the red shape is gone");
      const { path, fill } = doc.content.pathDetails(0, red.object);
      expect(path.steps.filter((s) => typeof s !== "string" && !("close" in s))).toHaveLength(5);
      // Teal, not the red the file had.
      expect(fill).toMatchObject({ colour: expect.any(Array) });
      expect(fill).not.toEqual({ colour: [1, 0, 0] });
    }

    // Opened again, the edited path has its five points.
    const again = await edit(bytes);
    await clickWhenRead(again.page, 200, 140, "Shape");
    await inspectorOf(again.page).getByRole("button", { name: "Edit points" }).click();
    await expect.poll(() => again.page.locator(".lamina-content-point-anchor").count()).toBe(5);
    await clean(again);
    await clean(watched);
  });
});
