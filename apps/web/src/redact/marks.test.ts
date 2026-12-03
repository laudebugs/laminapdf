import type { RedactMark, RedactSelection } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import {
  acceptedAreas,
  acceptedPages,
  appearancePlaces,
  boxFigures,
  countsOf,
  dragArea,
  fillName,
  goingPlaces,
  nextToReview,
  nudge,
  previewOf,
  quadBox,
  reviewOf,
  rowsOf,
  snappedOf,
  startBox,
} from "./marks.ts";

/** A quad over the box `[x0, y0, x1, y1]`, UL, UR, LL, LR. */
const quad = (
  x0: number,
  y0: number,
  x1: number,
  y1: number,
): [number, number, number, number, number, number, number, number] => [x0, y0, x1, y0, x0, y1, x1, y1];

/** A mark on `page` in state `review`, black unless `fill` says otherwise. */
function mark(
  id: string,
  page: number,
  review: string,
  options: {
    area?: boolean;
    fill?: string;
    text?: string;
    stretches?: { text: string; snapped?: number[] }[];
    warnings?: string[];
  } = {},
): RedactMark {
  return {
    id,
    page,
    mark: {
      area:
        options.area === true ? { type: "area", rect: { x0: 0, y0: 0, x1: 10, y1: 10 } } : { type: "text", quads: [] },
      ...(options.fill === undefined ? {} : { look: { fill: options.fill } }),
    },
    quads: [quad(0, 0, 10, 10)],
    review,
    text: options.text ?? "",
    touchesSignature: false,
    hasOverlayForm: false,
    stretches: (options.stretches ?? []).map((s) => ({
      text: s.text,
      covers: quad(0, 0, 90, 12),
      ...(s.snapped === undefined ? {} : { snapped: s.snapped as RedactSelection["glyphs"][number] }),
      invisible: false,
    })),
    warnings: options.warnings ?? [],
  } as RedactMark;
}

/** A selection that took `glyphs`, with `stretches` (covers) and `areas`. */
function selection(parts: {
  glyphs?: number[][];
  covers?: number[][];
  areas?: number[][];
  snapped?: number[][];
  warnings?: string[];
}): RedactSelection {
  const covers = parts.covers ?? [];
  return {
    glyphs: (parts.glyphs ?? []) as RedactSelection["glyphs"],
    stretches: covers.map((covers, i) => ({
      text: "x",
      covers: covers as RedactSelection["glyphs"][number],
      ...(parts.snapped?.[i] === undefined ? {} : { snapped: parts.snapped[i] as RedactSelection["glyphs"][number] }),
      invisible: false,
    })),
    areas: (parts.areas ?? []) as RedactSelection["glyphs"],
    terms: [],
    warnings: parts.warnings ?? [],
  };
}

describe("quadBox", () => {
  it("is the box around a quad's corners, whichever way it turns", () => {
    expect(quadBox([10, 20, 30, 20, 10, 5, 30, 5])).toEqual([10, 5, 30, 20]);
  });
});

describe("reviewOf and countsOf", () => {
  it("count a mark another app made, with no state, as to review", () => {
    const marks = [mark("a", 0, "accepted"), mark("b", 0, "rejected"), mark("c", 0, "toReview"), mark("d", 0, "none")];
    expect(reviewOf(marks[3] as RedactMark)).toBe("toReview");
    expect(countsOf(marks)).toEqual({ accepted: 1, rejected: 1, toReview: 2 });
  });
});

describe("nextToReview", () => {
  it("goes to the next mark to review after the selected one, wrapping round", () => {
    const marks = [mark("a", 0, "toReview"), mark("b", 0, "accepted"), mark("c", 1, "toReview")];
    expect(nextToReview(marks, "a")?.id).toBe("c");
    expect(nextToReview(marks, "c")?.id).toBe("a");
    expect(nextToReview(marks, undefined)?.id).toBe("a");
  });

  it("finds none once every mark is reviewed", () => {
    expect(nextToReview([mark("a", 0, "accepted"), mark("b", 0, "rejected")], "a")).toBeUndefined();
  });
});

describe("fillName", () => {
  it("names black, the default, and white, and nothing else", () => {
    expect(fillName(mark("a", 0, "toReview"))).toBe("black");
    expect(fillName(mark("a", 0, "toReview", { fill: "#FFFFFF" }))).toBe("white");
    expect(fillName(mark("a", 0, "toReview", { fill: "#ff0000" }))).toBeUndefined();
  });
});

describe("acceptedAreas and acceptedPages", () => {
  it("ask about the accepted marks only, page by page and fill by fill", () => {
    const marks = [
      mark("a", 0, "accepted"),
      mark("b", 0, "accepted", { fill: "#ffffff", area: true }),
      mark("c", 0, "toReview"),
      mark("d", 1, "rejected"),
      mark("e", 2, "accepted"),
    ];
    expect(acceptedPages(marks)).toEqual([0, 2]);
    const areas = acceptedAreas(marks, 0);
    expect([...areas.keys()]).toEqual(["#000000", "#ffffff"]);
    expect(areas.get("#ffffff")).toEqual([{ type: "area", rect: { x0: 0, y0: 0, x1: 10, y1: 10 } }]);
  });
});

describe("previewOf", () => {
  it("fills the stretches and the areas, and blanks every glyph taken that no box covers", () => {
    const read = previewOf([
      {
        colour: "#000000",
        selection: selection({
          glyphs: [quad(10, 10, 20, 20), quad(100, 100, 120, 120)],
          covers: [quad(5, 5, 50, 25)],
          areas: [quad(200, 200, 300, 300)],
        }),
      },
    ]);
    if (read === "failed") throw new Error("the page was readable");
    const preview = read;
    expect(preview.fills).toEqual([
      {
        colour: "#000000",
        boxes: [
          [5, 5, 50, 25],
          [200, 200, 300, 300],
        ],
      },
    ]);
    expect(preview.blanks).toEqual([[100, 100, 120, 120]]);
  });
});

describe("previewOf on text the selection couldn't read", () => {
  it("fails the page closed rather than drawing less", () => {
    const read = previewOf([
      { colour: "#000000", selection: selection({ covers: [quad(5, 5, 50, 25)] }) },
      { colour: "#ffffff", selection: selection({ warnings: ["unreadable-text"] }) },
    ]);
    expect(read).toBe("failed");
  });
});

describe("snappedOf", () => {
  it("lists the fixed-width boxes applying draws for a mark's stretches", () => {
    const area = mark("b", 0, "toReview", {
      area: true,
      stretches: [{ text: "SECRET-text-2", snapped: quad(0, 0, 24, 12) }],
    });
    expect(snappedOf(area)).toEqual([[0, 0, 24, 12]]);
  });
});

describe("rowsOf", () => {
  it("quotes the whole words applying takes, from the mark's stretches, not the text the box happens to cross", () => {
    const rows = rowsOf({
      marks: [
        mark("a", 0, "accepted", { text: "Contact SECR", stretches: [{ text: "Contact" }, { text: "SECRET-text-2" }] }),
        mark("b", 1, "rejected", { area: true, stretches: [{ text: "R. Osei", snapped: quad(0, 0, 24, 12) }] }),
        mark("c", 1, "toReview", { area: true }),
      ],
      previews: new Map([[1, "failed"]]),
    });
    expect(rows[0]).toMatchObject({ text: "Contact SECRET-text-2", kind: "text", review: "accepted", snapped: 0 });
    expect(rows[1]).toMatchObject({
      text: "R. Osei",
      kind: "area",
      review: "rejected",
      snapped: 1,
      unpreviewable: true,
    });
    expect(rows[2]).toMatchObject({ text: "", kind: "area", snapped: 0 });
  });

  it("says where the scan may not line up, and where text couldn't be read", () => {
    const [ocr, unreadable] = rowsOf({
      marks: [
        mark("a", 0, "toReview", { area: true, warnings: ["ocr-may-not-line-up"] }),
        mark("b", 0, "toReview", { warnings: ["unreadable-text"] }),
      ],
      previews: new Map(),
    });
    expect(ocr).toMatchObject({ ocr: true, unreadable: false });
    expect(unreadable).toMatchObject({ ocr: false, unreadable: true });
  });
});

describe("dragArea", () => {
  it("is the box between the press and the pointer, either way, once it is big enough to mark", () => {
    expect(dragArea([50, 60], [10, 20])).toEqual([10, 20, 50, 60]);
    expect(dragArea([10, 10], [11, 40])).toBeUndefined();
  });
});

describe("startBox and nudge", () => {
  const page = { width: 600, height: 800 };

  it("starts in the middle of the page", () => {
    expect(startBox(page.width, page.height)).toEqual([228, 382, 372, 418]);
  });

  it("moves by a point, ten with Shift, and stays on the page", () => {
    const box = [0, 0, 100, 20] as const;
    expect(nudge(box, "ArrowRight", { shift: false, resize: false, ...page })).toEqual([1, 0, 101, 20]);
    expect(nudge(box, "ArrowDown", { shift: true, resize: false, ...page })).toEqual([0, 10, 100, 30]);
    expect(nudge(box, "ArrowLeft", { shift: false, resize: false, ...page })).toEqual([0, 0, 100, 20]);
  });

  it("sizes from the right and bottom edges with Alt, never below the smallest mark", () => {
    const box = [0, 0, 100, 20] as const;
    expect(nudge(box, "ArrowRight", { shift: true, resize: true, ...page })).toEqual([0, 0, 110, 20]);
    expect(nudge([0, 0, 3, 3], "ArrowUp", { shift: true, resize: true, ...page })).toEqual([0, 0, 3, 2]);
    expect(nudge(box, "Enter", { shift: false, resize: false, ...page })).toBeUndefined();
  });
});

describe("boxFigures", () => {
  it("gives the keyboard's box as its left, top, width and height in whole points", () => {
    expect(boxFigures([228.4, 382.6, 372.5, 418.2])).toEqual({ x: 228, y: 383, width: 144, height: 36 });
  });
});

describe("appearancePlaces", () => {
  it("names the places in /Annots of the redaction marks, whose own outline the page leaves out", () => {
    const records = [
      { index: 0, subtype: "Highlight" },
      { index: 1, subtype: "Redact" },
      { index: 2, subtype: "Popup" },
      { index: 3, subtype: "Redact" },
    ];
    expect(appearancePlaces(records)).toEqual([1, 3]);
  });
});

describe("goingPlaces", () => {
  const records = [
    { index: 0, subtype: "FreeText", rect: [10, 10, 60, 30] },
    { index: 1, subtype: "Redact", rect: [0, 0, 100, 100] },
    { index: 2, subtype: "Square", rect: [200, 200, 250, 250] },
    { index: 3, subtype: "Text", rect: [60, 30, 80, 50] },
  ];

  it("names the annotations an accepted mark meets, which applying removes whole", () => {
    expect(goingPlaces(records, [[50, 20, 120, 25]])).toEqual([0]);
  });

  it("leaves out one that only shares an edge, and the marks themselves", () => {
    expect(goingPlaces(records, [[80, 50, 90, 60]])).toEqual([]);
  });
});
