import type { PathOutline } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import {
  addAfter,
  anchorsOf,
  moveHandle,
  movePoint,
  nextOf,
  previousOf,
  removePoint,
  setKind,
} from "../src/edit-points.ts";

const outline = (...steps: unknown[]) => ({ steps }) as unknown as PathOutline;

/** A rectangle as the file draws it with `re`: four corners and a close. */
const BAR = outline({ move: [10, 10] }, { line: [50, 10] }, { line: [50, 30] }, { line: [10, 30] }, "close");

/** A line from the left, a curve to the right with handles that sit straight through each end. */
const WAVE = outline({ move: [0, 0] }, { curve: [10, 0, 20, 10, 30, 10] }, { curve: [40, 10, 50, 0, 60, 0] });

describe("anchorsOf", () => {
  it("lists the corners of a bar and not its close", () => {
    expect(anchorsOf(BAR).map((a) => [a.step, a.at.x, a.at.y, a.kind])).toEqual([
      [0, 10, 10, "corner"],
      [1, 50, 10, "corner"],
      [2, 50, 30, "corner"],
      [3, 10, 30, "corner"],
    ]);
  });

  it("gives a curve's handles to the anchors it joins and calls a point with both in line smooth", () => {
    const [start, middle, end] = anchorsOf(WAVE);
    expect(start?.outHandle).toEqual({ x: 10, y: 0 });
    expect(middle?.inHandle).toEqual({ x: 20, y: 10 });
    expect(middle?.outHandle).toEqual({ x: 40, y: 10 });
    expect(middle?.kind).toBe("smooth");
    expect(end?.inHandle).toEqual({ x: 50, y: 0 });
    expect(end?.kind).toBe("corner");
  });
});

describe("movePoint", () => {
  it("moves one corner and leaves the others", () => {
    expect(movePoint(BAR, 1, { x: 60, y: 5 }).steps).toEqual([
      { move: [10, 10] },
      { line: [60, 5] },
      { line: [50, 30] },
      { line: [10, 30] },
      "close",
    ]);
  });

  it("takes a point's handles with it", () => {
    expect(movePoint(WAVE, 1, { x: 35, y: 12 }).steps).toEqual([
      { move: [0, 0] },
      { curve: [10, 0, 25, 12, 35, 12] },
      { curve: [45, 12, 50, 0, 60, 0] },
    ]);
  });

  it("does nothing for a step that has no point", () => {
    expect(movePoint(BAR, 4, { x: 0, y: 0 })).toBe(BAR);
  });
});

describe("moveHandle", () => {
  it("keeps the other handle of a smooth point in line, at its own length", () => {
    const moved = moveHandle(WAVE, 1, "in", { x: 30, y: 20 });
    expect(moved.steps[1]).toEqual({ curve: [10, 0, 30, 20, 30, 10] });
    // The out handle was 10 away: now straight above, 10 away.
    expect(moved.steps[2]).toEqual({ curve: [30, 0, 50, 0, 60, 0] });
  });

  it("moves only that handle of a corner", () => {
    const moved = moveHandle(WAVE, 2, "in", { x: 55, y: 5 });
    expect(moved.steps[2]).toEqual({ curve: [40, 10, 55, 5, 60, 0] });
  });
});

describe("setKind", () => {
  it("makes a corner of a bar smooth, with handles a third of the way to its neighbours", () => {
    const smooth = setKind(BAR, 1, "smooth");
    const [, at] = anchorsOf(smooth);
    expect(at?.kind).toBe("smooth");
    expect(at?.at).toEqual({ x: 50, y: 10 });
    // The tangent runs from the point before to the point after, (40, 20) long: handles are a third of
    // the way to each neighbour (40 and 20 away), on opposite sides.
    const [inHandle, outHandle] = [at?.inHandle, at?.outHandle];
    expect(Math.hypot((inHandle?.x ?? 0) - 50, (inHandle?.y ?? 0) - 10)).toBeCloseTo(40 / 3, 6);
    expect(Math.hypot((outHandle?.x ?? 0) - 50, (outHandle?.y ?? 0) - 10)).toBeCloseTo(20 / 3, 6);
    expect(inHandle?.x).toBeLessThan(50);
    expect(outHandle?.x).toBeGreaterThan(50);
  });

  it("puts the handles of a smooth point on the point to make it a corner", () => {
    const corner = setKind(WAVE, 1, "corner");
    expect(corner.steps).toEqual([
      { move: [0, 0] },
      { curve: [10, 0, 30, 10, 30, 10] },
      { curve: [30, 10, 50, 0, 60, 0] },
    ]);
    expect(anchorsOf(corner)[1]?.kind).toBe("corner");
  });

  it("leaves a point that already is the kind alone", () => {
    expect(setKind(BAR, 1, "corner")).toBe(BAR);
  });
});

describe("addAfter", () => {
  it("adds the midpoint of a line", () => {
    const { outline: next, index } = addAfter(BAR, 1);
    expect(index).toBe(2);
    expect(next.steps[2]).toEqual({ line: [50, 20] });
    expect(anchorsOf(next)).toHaveLength(5);
  });

  it("adds a point on the closing edge", () => {
    const { outline: next, index } = addAfter(BAR, 3);
    expect(index).toBe(4);
    expect(next.steps.slice(3, 6)).toEqual([{ line: [10, 30] }, { line: [10, 20] }, "close"]);
  });

  it("splits a curve into two that draw the same curve", () => {
    const { outline: next, index } = addAfter(WAVE, 0);
    expect(index).toBe(1);
    expect(next.steps.slice(0, 3)).toEqual([
      { move: [0, 0] },
      { curve: [5, 0, 10, 2.5, 15, 5] },
      { curve: [20, 7.5, 25, 10, 30, 10] },
    ]);
  });
});

describe("removePoint", () => {
  it("takes a corner out of a bar", () => {
    const { outline: next, index } = removePoint(BAR, 2);
    expect(next.steps).toEqual([{ move: [10, 10] }, { line: [50, 10] }, { line: [10, 30] }, "close"]);
    expect(index).toBe(1);
  });

  it("hands the move to the next point when the first goes", () => {
    const { outline: next, index } = removePoint(BAR, 0);
    expect(next.steps).toEqual([{ move: [50, 10] }, { line: [50, 30] }, { line: [10, 30] }, "close"]);
    expect(index).toBe(0);
  });

  it("joins the two curves of a smooth point into one", () => {
    const { outline: next } = removePoint(WAVE, 1);
    expect(next.steps).toEqual([{ move: [0, 0] }, { curve: [10, 0, 50, 0, 60, 0] }]);
  });

  it("keeps two points", () => {
    const line = outline({ move: [0, 0] }, { line: [10, 0] });
    expect(removePoint(line, 1).outline).toBe(line);
  });
});

describe("previousOf and nextOf", () => {
  it("walk the anchors and wrap round", () => {
    expect(nextOf(BAR, 3)).toBe(0);
    expect(previousOf(BAR, 0)).toBe(3);
    expect(nextOf(BAR, 0)).toBe(1);
  });
});
