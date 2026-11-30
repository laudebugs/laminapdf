import { describe, expect, it } from "vitest";
import {
  type DesignRect,
  insidePage,
  movedRect,
  nudgedRect,
  resizedRect,
  screenBottomRight,
  snapMove,
  snapPoint,
  snapResize,
  spanning,
  turnBack,
} from "./form-design-geometry.js";

const FIELD: DesignRect = [100, 200, 200, 220];

describe("resizing", () => {
  it("moves the edges a corner holds", () => {
    expect(resizedRect(FIELD, "se", 10, 5)).toEqual([100, 200, 210, 225]);
    expect(resizedRect(FIELD, "nw", -10, -5)).toEqual([90, 195, 200, 220]);
  });

  it("moves one edge for a side handle", () => {
    expect(resizedRect(FIELD, "e", 7, 99)).toEqual([100, 200, 207, 220]);
    expect(resizedRect(FIELD, "n", 99, -3)).toEqual([100, 197, 200, 220]);
  });

  it("keeps the smallest side when a handle is dragged past the opposite edge", () => {
    expect(resizedRect(FIELD, "e", -500, 0)).toEqual([100, 200, 104, 220]);
    expect(resizedRect(FIELD, "w", 500, 0)).toEqual([196, 200, 200, 220]);
  });
});

describe("the page's own directions", () => {
  it("turns a screen vector back through each quarter turn", () => {
    expect(turnBack(1, 0, 0)).toEqual([1, 0]);
    expect(turnBack(1, 0, 90)).toEqual([0, -1]);
    expect(turnBack(1, 0, 180)).toEqual([-1, 0]);
    expect(turnBack(1, 0, 270)).toEqual([0, 1]);
  });

  it("names the handle at the screen's bottom right", () => {
    expect([0, 90, 180, 270].map(screenBottomRight)).toEqual(["se", "ne", "nw", "sw"]);
  });
});

describe("arrow keys", () => {
  it("move a field on the screen's axes", () => {
    expect(nudgedRect(FIELD, [1, 0], false, 0)).toEqual([101, 200, 201, 220]);
    expect(nudgedRect(FIELD, [0, 10], false, 0)).toEqual([100, 210, 200, 230]);
  });

  it("move it the way the screen shows in a turned view", () => {
    expect(nudgedRect(FIELD, [1, 0], false, 90)).toEqual([100, 199, 200, 219]);
  });

  it("resize it from its bottom right with Alt", () => {
    expect(nudgedRect(FIELD, [1, 1], true, 0)).toEqual([100, 200, 201, 221]);
    expect(nudgedRect(FIELD, [-10, 0], true, 0)).toEqual([100, 200, 190, 220]);
  });
});

describe("keeping a field on the page", () => {
  it("moves it back in without resizing it", () => {
    expect(insidePage([-5, 790, 95, 810], { width: 600, height: 800 })).toEqual([0, 780, 100, 800]);
    expect(insidePage([560, 10, 660, 30], { width: 600, height: 800 })).toEqual([500, 10, 600, 30]);
  });
});

describe("snapping", () => {
  const other: DesignRect = [300, 100, 400, 120];

  it("pulls a move onto another field's edge within four points", () => {
    const snapped = snapMove(movedRect([0, 100, 100, 120], 202, 1), [other], false);
    expect(snapped.rect[0]).toBe(300 - 100);
    expect(snapped.guides).toContainEqual({ axis: "x", at: 300 });
    expect(snapped.guides).toContainEqual({ axis: "y", at: 100 });
  });

  it("leaves a move that is not near an edge alone without the grid", () => {
    expect(snapMove([51, 51, 151, 71], [other], false)).toEqual({ rect: [51, 51, 151, 71], guides: [] });
  });

  it("rounds a move to the grid when it is on", () => {
    expect(snapMove([53, 51, 153, 71], [], true).rect).toEqual([54, 54, 154, 74]);
  });

  it("pulls only the edges a resize holds", () => {
    const snapped = snapResize([100, 100, 297, 120], "e", [other], false);
    expect(snapped.rect).toEqual([100, 100, 300, 120]);
    expect(snapped.guides).toEqual([{ axis: "x", at: 300 }]);
  });

  it("snaps the corner of a field being drawn", () => {
    expect(snapPoint([13, 31], [], true)).toEqual([12, 30]);
    expect(snapPoint([13, 31], [], false)).toEqual([13, 31]);
  });

  it("spans two corners either way round", () => {
    expect(spanning([50, 60], [10, 90])).toEqual([10, 60, 50, 90]);
  });
});
