// The viewer's page arrangements in Chromium, Firefox and WebKit: one scrolling column, pairs side
// by side and one page at a time, over a document of mixed page sizes, with the current page, the
// visible range and the zoom right in each, and the keyboard and the wheel turning single pages.
import { Builder, init } from "@laminapdf/sdk";
import { createViewer, type Viewer, type ViewerClient } from "@laminapdf/viewer";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { viewer as client } from "./helpers.js";

/** Nine pages: letter, A4, then landscape, over and over, each its index tall in boxes. */
function mixedPages(): Uint8Array {
  const sizes = [
    [612, 792],
    [595, 842],
    [792, 612],
  ] as const;
  const b = new Builder({
    id: new TextEncoder().encode("lamina-d9h-mixed"),
    producer: "lamina tests",
    creationDate: "D:20261206120000Z",
  });
  for (let i = 0; i < 9; i++) {
    const [w, h] = sizes[i % 3] ?? sizes[0];
    const page = b.page([w, h]);
    page
      .surface()
      .fillColor([0.2, 0.4, 0.6])
      .path((p) => p.rect([40, 40, 60, 60 + 20 * i]))
      .fill();
    page.finish();
  }
  const doc = b.finish();
  const bytes = doc.save();
  doc.free();
  return bytes;
}

const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
async function frames(n: number): Promise<void> {
  for (let i = 0; i < n; i++) await frame();
}

let rpc: ViewerClient;
let bytes: Uint8Array;
const host = document.createElement("div");
Object.assign(host.style, { width: "1000px", height: "600px", position: "fixed", top: "0", left: "0" });
document.body.append(host);

beforeAll(async () => {
  await init();
  bytes = mixedPages();
  rpc = await client();
});
afterAll(() => rpc.terminate());

async function opened(options: Partial<Parameters<typeof createViewer>[0]> = {}): Promise<Viewer> {
  const doc = await rpc.open(bytes);
  const v = createViewer({ client: rpc, ...options });
  v.mount(host);
  v.open(doc);
  await frames(3);
  return v;
}

/** Page `index`'s shell's box, relative to the viewer's. */
function box(v: Viewer, index: number): DOMRect {
  const shell = v.element.querySelector<HTMLElement>(`[data-page-index="${index}"]`);
  if (shell === null) throw new Error(`page ${index} isn't mounted`);
  const page = shell.getBoundingClientRect();
  const root = v.element.getBoundingClientRect();
  return new DOMRect(page.left - root.left, page.top - root.top, page.width, page.height);
}

function key(v: Viewer, name: string, shiftKey = false): void {
  v.element.dispatchEvent(new KeyboardEvent("keydown", { key: name, shiftKey, bubbles: true, cancelable: true }));
}

/** Waits for wheel gestures to count as new, then sends one down (`dy` > 0) or up. */
async function wheel(v: Viewer, dy: number): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 400));
  v.element.dispatchEvent(new WheelEvent("wheel", { deltaY: dy, bubbles: true, cancelable: true }));
  await frames(2);
}

describe("continuous", () => {
  it("is the default: one column, each page below the one before", async () => {
    const v = await opened({ zoom: 50 });
    expect(v.getState().arrangement).toBe("continuous");
    const [a, b] = [box(v, 0), box(v, 1)];
    expect(b.top).toBeGreaterThan(a.bottom);
    expect(Math.abs(a.left + a.width / 2 - (b.left + b.width / 2))).toBeLessThan(1);
    v.destroy();
  });
});

describe("two pages", () => {
  it("shows the first page alone, then pairs side by side, centred in their row", async () => {
    const v = await opened({ zoom: 50, arrangement: "two-up" });
    const [cover, left, right] = [box(v, 0), box(v, 1), box(v, 2)];
    expect(left.top).toBeGreaterThan(cover.bottom);
    // Page 2 (A4) and page 3 (landscape) share a row: side by side, each centred in its height.
    expect(right.left).toBeGreaterThan(left.right);
    expect(Math.abs(left.top + left.height / 2 - (right.top + right.height / 2))).toBeLessThan(1);
    expect(Math.abs(left.left - (v.element.clientWidth - right.right))).toBeLessThan(2);
    v.destroy();
  });

  it("makes the row's first page current, and its pair visible, after a jump to the second", async () => {
    const v = await opened({ zoom: 50, arrangement: "two-up" });
    v.goToPage(4);
    await frames(3);
    const state = v.getState();
    expect(state.currentPage).toBe(3);
    expect(state.visibleRange.first).toBeLessThanOrEqual(3);
    expect(state.visibleRange.last).toBeGreaterThanOrEqual(4);
    v.destroy();
  });

  it("shows the whole row after a jump to its shorter second page", async () => {
    const v = await opened({ zoom: 50, arrangement: "two-up" });
    v.goToPage(5);
    await frames(3);
    // Page 3 (landscape) sits lower than page 2 (A4) beside it: the jump keeps page 2's top in view.
    v.goToPage(2);
    await frames(3);
    expect(box(v, 1).top).toBeGreaterThanOrEqual(0);
    expect(box(v, 2).top).toBeGreaterThan(box(v, 1).top);
    v.destroy();
  });

  it("fits the width of the row, not of one page", async () => {
    const v = await opened({ zoom: "fit-width", arrangement: "two-up" });
    v.goToPage(1);
    await frames(3);
    v.setZoom("fit-width");
    await frames(3);
    const [left, right] = [box(v, 1), box(v, 2)];
    expect(right.right - left.left).toBeLessThanOrEqual(v.element.clientWidth);
    expect(right.right - left.left).toBeGreaterThan(v.element.clientWidth - 64);
    v.destroy();
  });
});

describe("one page at a time", () => {
  it("scrolls over the page shown only, and a jump shows the page asked for", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    const content = v.element.querySelector<HTMLElement>(".lamina-viewer-content");
    expect(content?.offsetHeight).toBeLessThan(box(v, 0).height + 64);
    v.goToPage(5);
    await frames(3);
    expect(v.getState().currentPage).toBe(5);
    expect(v.getState().visibleRange).toEqual({ first: 5, last: 5 });
    expect(box(v, 5).top).toBeGreaterThanOrEqual(0);
    v.destroy();
  });

  it("turns the page with Page Down and Page Up past its end, and Home and End go to the first and last", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    key(v, "PageDown");
    await frames(2);
    expect(v.getState().currentPage).toBe(1);
    await new Promise((resolve) => setTimeout(resolve, 400));
    key(v, "PageUp");
    await frames(2);
    expect(v.getState().currentPage).toBe(0);
    key(v, "End");
    await frames(2);
    expect(v.getState().currentPage).toBe(8);
    key(v, "Home");
    await frames(2);
    expect(v.getState().currentPage).toBe(0);
    v.destroy();
  });

  it("scrolls a page taller than the view before turning to the next one", async () => {
    const v = await opened({ zoom: 200, arrangement: "single" });
    key(v, "PageDown");
    await frames(2);
    expect(v.getState().currentPage).toBe(0);
    v.element.scrollTop = v.element.scrollHeight;
    await frames(2);
    key(v, "PageDown");
    await frames(2);
    expect(v.getState().currentPage).toBe(1);
    // At the new page's top, half a gap above it, as a jump puts a page.
    expect(v.element.scrollTop).toBeLessThanOrEqual(8);
    v.destroy();
  });

  it("turns one page a wheel gesture at the page's end, and back up to the previous page's end", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    await wheel(v, 100);
    // The rest of the same gesture doesn't turn again.
    v.element.dispatchEvent(new WheelEvent("wheel", { deltaY: 100, bubbles: true, cancelable: true }));
    await frames(2);
    expect(v.getState().currentPage).toBe(1);
    await wheel(v, -100);
    expect(v.getState().currentPage).toBe(0);
    v.destroy();
  });

  it("scrolls across no wider than the page shown, though a page out of sight is wider", async () => {
    // At 100%, letter fits the 1000-pixel view and landscape (page 3, out of sight) doesn't.
    const v = await opened({ zoom: 100, arrangement: "single" });
    expect(box(v, 2).width).toBeGreaterThan(v.element.clientWidth);
    expect(v.element.scrollWidth).toBe(v.element.clientWidth);
    v.destroy();
  });

  it("doesn't turn the page for a sideways swipe", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    await new Promise((resolve) => setTimeout(resolve, 400));
    v.element.dispatchEvent(new WheelEvent("wheel", { deltaX: 40, deltaY: 0.7, bubbles: true, cancelable: true }));
    await frames(2);
    expect(v.getState().currentPage).toBe(0);
    v.destroy();
  });

  it("opens the next document at its first page", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    v.goToPage(6);
    await frames(2);
    v.open(await rpc.open(bytes));
    await frames(3);
    expect(v.getState()).toMatchObject({ currentPage: 0, visibleRange: { first: 0, last: 0 } });
    v.destroy();
  });

  it("clips the pages out of sight when chosen before a document opens", async () => {
    const v = createViewer({ client: rpc, zoom: 100 });
    v.setArrangement("single");
    v.mount(host);
    v.open(await rpc.open(bytes));
    await frames(3);
    expect(v.element.scrollWidth).toBe(v.element.clientWidth);
    v.destroy();
  });

  it("keeps the current page across a zoom change", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    v.goToPage(4);
    v.setZoom(150);
    await frames(3);
    expect(v.getState().currentPage).toBe(4);
    v.destroy();
  });
});

describe("a quarter turn", () => {
  it("keeps pairs side by side, each page turned, and the current page", async () => {
    const v = await opened({ zoom: 50, arrangement: "two-up" });
    v.goToPage(3);
    await frames(3);
    v.rotate(90);
    await frames(3);
    expect(v.getState()).toMatchObject({ rotation: 90, currentPage: 3 });
    const [left, right] = [box(v, 3), box(v, 4)];
    expect(right.left).toBeGreaterThan(left.right);
    // Page 4 (letter) and page 5 (A4) share a row: turned, both are wider than tall.
    expect(box(v, 3).width).toBeGreaterThan(box(v, 3).height);
    expect(box(v, 4).width).toBeGreaterThan(box(v, 4).height);
    expect(v.getState().visibleRange.last).toBeGreaterThanOrEqual(4);
    v.destroy();
  });

  it("keeps the one page shown, turned, and its visible range", async () => {
    const v = await opened({ zoom: 50, arrangement: "single" });
    v.goToPage(4);
    await frames(3);
    v.rotate(90);
    await frames(3);
    expect(v.getState()).toMatchObject({ currentPage: 4, visibleRange: { first: 4, last: 4 } });
    // Page 5 is A4: turned, it is wider than tall.
    expect(box(v, 4).width).toBeGreaterThan(box(v, 4).height);
    v.destroy();
  });
});

describe("changing the arrangement", () => {
  it("keeps the current page from one arrangement to the next", async () => {
    const v = await opened({ zoom: 50 });
    v.goToPage(6);
    await frames(3);
    v.setArrangement("single");
    await frames(3);
    expect(v.getState()).toMatchObject({ arrangement: "single", currentPage: 6 });
    v.setArrangement("two-up");
    await frames(3);
    // Page 7 (index 6) shares its row with page 6 (index 5), which comes first.
    expect(v.getState()).toMatchObject({ arrangement: "two-up", currentPage: 5 });
    v.setArrangement("continuous");
    await frames(3);
    expect(v.getState().currentPage).toBe(5);
    v.destroy();
  });

  it("centres the current page across after the change", async () => {
    const v = await opened({ zoom: 200 });
    v.element.scrollLeft = v.element.scrollWidth;
    await frames(2);
    v.setArrangement("single");
    await frames(3);
    const page = box(v, 0);
    expect(Math.abs(page.left + page.width / 2 - v.element.clientWidth / 2)).toBeLessThan(2);
    v.destroy();
  });
});
