// PageLayout: prefix sums, pageAt and rotation, with its cost counted in steps.
import { describe, expect, it } from "vitest";
import { keptTop, PageLayout } from "./page-layout.js";

const LETTER = { width: 612, height: 792 };
const LANDSCAPE = { width: 792, height: 612 };

function sizes(n: number) {
  // Seeded variety: letter, A4, landscape, a tall strip.
  const kinds = [LETTER, { width: 595, height: 842 }, LANDSCAPE, { width: 300, height: 1200 }];
  return Array.from({ length: n }, (_, i) => kinds[(i * 7 + 3) % kinds.length] ?? LETTER);
}

describe("PageLayout", () => {
  it("builds 10,000 pages in one pass of n steps, and finds a page in log2(n) steps", () => {
    const layout = new PageLayout(sizes(10_000), { scale: 1 });
    expect(layout.operations).toBe(10_000);
    layout.operations = 0;
    layout.pageAt(layout.height / 2);
    expect(layout.operations).toBeLessThanOrEqual(Math.ceil(Math.log2(10_000)));
  });

  it("keeps prefix sums: each top is the previous top plus its height and the gap", () => {
    const layout = new PageLayout(sizes(50), { scale: 1.5, gap: 10 });
    for (let i = 1; i < 50; i++) {
      expect(layout.offsetOf(i)).toBeCloseTo(layout.offsetOf(i - 1) + (layout.heights[i - 1] as number) + 10, 9);
    }
    expect(layout.height).toBeCloseTo(layout.offsetOf(49) + (layout.heights[49] as number) + 10, 9);
  });

  it("finds the page at an offset, giving gaps to the page above", () => {
    const layout = new PageLayout([LETTER, LETTER, LETTER], { scale: 1, gap: 10 });
    expect(layout.pageAt(0)).toBe(0);
    expect(layout.pageAt(10 + 792 + 5)).toBe(0);
    expect(layout.pageAt(10 + 792 + 10)).toBe(1);
    expect(layout.pageAt(1e9)).toBe(2);
  });

  it("swaps width and height for a 90° view rotation", () => {
    const layout = new PageLayout([LETTER], { scale: 1, rotation: 90 });
    expect([layout.widths[0], layout.heights[0]]).toEqual([792, 612]);
  });
});

describe("PageLayout, two pages side by side", () => {
  it("pairs (1), (2, 3), (4, 5) by default and (1, 2), (3, 4) without the cover alone", () => {
    const book = new PageLayout(sizes(5), { scale: 1, arrangement: "two-up" });
    expect([0, 1, 2, 3, 4].map((i) => book.rowOf(i))).toEqual([
      { first: 0, last: 0 },
      { first: 1, last: 2 },
      { first: 1, last: 2 },
      { first: 3, last: 4 },
      { first: 3, last: 4 },
    ]);
    const pairs = new PageLayout(sizes(5), { scale: 1, arrangement: "two-up", coverAlone: false });
    expect([0, 2, 4].map((i) => pairs.rowOf(i))).toEqual([
      { first: 0, last: 1 },
      { first: 2, last: 3 },
      { first: 4, last: 4 },
    ]);
  });

  it("puts a pair side by side, the gap between them, centred in the viewport and in their row's height", () => {
    const layout = new PageLayout([LETTER, LETTER, LANDSCAPE], { scale: 1, gap: 10, arrangement: "two-up" });
    // Row 2: a letter page (612 × 792) and a landscape one (792 × 612), 1,414 px wide.
    expect(layout.maxWidth).toBe(612 + 10 + 792);
    const viewport = 2000;
    const left = (viewport - (612 + 10 + 792)) / 2;
    expect([layout.leftOf(1, viewport), layout.leftOf(2, viewport)]).toEqual([left, left + 612 + 10]);
    const rowTop = 10 + 792 + 10;
    expect([layout.offsetOf(1), layout.offsetOf(2)]).toEqual([rowTop, rowTop + (792 - 612) / 2]);
    expect(layout.height).toBe(rowTop + 792 + 10);
  });

  it("finds a row's first page at an offset, and ranges over whole rows", () => {
    const layout = new PageLayout([LETTER, LETTER, LETTER, LETTER], { scale: 1, gap: 10, arrangement: "two-up" });
    const second = 10 + 792 + 10;
    expect(layout.pageAt(second + 1)).toBe(1);
    expect(layout.pageAt(second + 792 + 10 + 1)).toBe(3);
    expect(layout.rangeIn(0, second + 1)).toEqual({ first: 0, last: 2 });
    expect(layout.rangeIn(second, second + 100)).toEqual({ first: 1, last: 2 });
  });

  it("leaves an odd last page alone in its row, centred", () => {
    const layout = new PageLayout([LETTER, LETTER], { scale: 1, gap: 10, arrangement: "two-up", coverAlone: false });
    const alone = new PageLayout([LETTER, LETTER, LETTER], {
      scale: 1,
      gap: 10,
      arrangement: "two-up",
      coverAlone: false,
    });
    expect(alone.rowOf(2)).toEqual({ first: 2, last: 2 });
    expect(alone.leftOf(2, 2000)).toBe((2000 - 612) / 2);
    expect(layout.leftOf(0, 2000)).toBe((2000 - (612 + 10 + 612)) / 2);
  });

  it("builds 10,000 pages in n steps and finds a row in log2(n / 2) steps", () => {
    const layout = new PageLayout(sizes(10_000), { scale: 1, arrangement: "two-up" });
    expect(layout.operations).toBe(10_000);
    layout.operations = 0;
    layout.pageAt(layout.height / 2);
    expect(layout.operations).toBeLessThanOrEqual(Math.ceil(Math.log2(5_001)));
  });

  it("gives every offset in a page's box to that page's row", () => {
    const layout = new PageLayout(sizes(41), { scale: 1.3, gap: 12, rotation: 90, arrangement: "two-up" });
    for (let i = 0; i < layout.pageCount; i++) {
      const row = layout.rowOf(i);
      for (const at of [0, 0.5, 0.999]) {
        const y = layout.offsetOf(i) + at * (layout.heights[i] as number);
        expect(layout.pageAt(y)).toBe(row.first);
        const range = layout.rangeIn(y, y + 1);
        expect(range.first <= i && i <= range.last).toBe(true);
      }
    }
  });
});

describe("PageLayout, one page at a time", () => {
  it("holds only the page shown, the others above the scroll area", () => {
    const layout = new PageLayout([LETTER, LANDSCAPE, LETTER], { scale: 1, gap: 10, arrangement: "single", page: 1 });
    expect(layout.height).toBe(10 + 612 + 10);
    expect(layout.offsetOf(1)).toBe(10);
    expect(layout.offsetOf(0) + (layout.heights[0] as number)).toBeLessThan(0);
    expect(layout.offsetOf(2) + (layout.heights[2] as number)).toBeLessThan(0);
    expect(layout.maxWidth).toBe(792);
  });

  it("finds the page shown at every offset, and only it in range", () => {
    const layout = new PageLayout(sizes(7), { scale: 1, arrangement: "single", page: 4 });
    expect([layout.pageAt(-100), layout.pageAt(0), layout.pageAt(1e9)]).toEqual([4, 4, 4]);
    expect(layout.rangeIn(0, 1e9)).toEqual({ first: 4, last: 4 });
  });

  it("clamps the page shown into the document", () => {
    expect(new PageLayout(sizes(3), { scale: 1, arrangement: "single", page: 9 }).pageAt(0)).toBe(2);
    expect(new PageLayout(sizes(3), { scale: 1, arrangement: "single", page: -1 }).pageAt(0)).toBe(0);
  });
});

describe("keptTop", () => {
  const four = [LETTER, LETTER, LETTER, LETTER];
  // Page 1 turned a quarter: 612 pt tall instead of 792.
  const turned = [LETTER, LANDSCAPE, LETTER, LETTER];

  it("keeps a page below a turned one under the viewport's top: its offset moves up by the height lost", () => {
    const before = new PageLayout(four, { scale: 1, gap: 10 });
    const after = new PageLayout(turned, { scale: 1, gap: 10 });
    const top = before.offsetOf(2) + 100;
    expect(keptTop(before, after, top)).toBe(after.offsetOf(2) + 100);
    expect(after.offsetOf(2)).toBe(before.offsetOf(2) - (792 - 612));
  });

  it("keeps a page above a turned one exactly where it was", () => {
    const before = new PageLayout(four, { scale: 1, gap: 10 });
    const after = new PageLayout(turned, { scale: 1, gap: 10 });
    expect(keptTop(before, after, 300)).toBe(300);
  });

  it("scales the distance into the turned page itself by its new height", () => {
    const before = new PageLayout(four, { scale: 2, gap: 10 });
    const after = new PageLayout(turned, { scale: 2, gap: 10 });
    const top = before.offsetOf(1) + (before.heights[1] as number) / 2;
    expect(keptTop(before, after, top)).toBeCloseTo(after.offsetOf(1) + (after.heights[1] as number) / 2, 9);
  });

  it("leaves the offset alone when the layouts hold different pages", () => {
    const before = new PageLayout(four, { scale: 1 });
    const after = new PageLayout([LETTER], { scale: 1 });
    expect(keptTop(before, after, 1234)).toBe(1234);
  });
});
