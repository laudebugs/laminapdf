import type { RedactMark } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { layerViewOf } from "./view.ts";

const quad = [0, 0, 90, 0, 0, 12, 90, 12] as [number, number, number, number, number, number, number, number];

/** An area mark over a stretch of text whose fixed-width box is 24 points wide. */
function area(id: string): RedactMark {
  return {
    id,
    page: 0,
    mark: { area: { type: "area", rect: { x0: 0, y0: 0, x1: 90, y1: 12 } } },
    quads: [quad],
    review: "toReview",
    text: "",
    touchesSignature: false,
    hasOverlayForm: false,
    stretches: [{ text: "R. Osei", covers: quad, snapped: [0, 0, 24, 0, 0, 12, 24, 12], invisible: false }],
    warnings: [],
  } as RedactMark;
}

describe("layerViewOf", () => {
  const state = {
    marks: [area("a"), area("b")],
    selected: "b",
    preview: false,
    previews: new Map(),
    draft: undefined,
    tool: "select" as const,
  };

  it("draws the fixed-width boxes of the selected mark only", () => {
    const view = layerViewOf(state);
    expect(view.marks.map((m) => [m.id, m.snapped.length])).toEqual([
      ["a", 0],
      ["b", 1],
    ]);
  });

  it("names each mark for the words it takes and its state, lower case mid-sentence", () => {
    expect(layerViewOf(state).marks[0]?.label).toBe("Marked for redaction: “R. Osei”, to review");
  });
});
