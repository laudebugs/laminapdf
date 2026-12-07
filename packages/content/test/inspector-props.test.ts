import { readFileSync } from "node:fs";
import type { SystemFont } from "@laminapdf/ui";
import { describe, expect, it } from "vitest";
import { parseRange } from "../src/fonts/ranges.ts";
import { FontRegistry } from "../src/fonts/registry.ts";
import { boxOf, frameOf } from "../src/geometry.ts";
import {
  colourIdOf,
  cropOf,
  familyFaces,
  fontOptions,
  lacking,
  paintOf,
  rgbOfColour,
  rgbOfPaint,
  withInset,
} from "../src/inspector-props.ts";

/** A real font file, as a face read from the computer would be. */
const NOTO_SANS = new Uint8Array(
  readFileSync(new URL("../../../fixtures/fonts/NotoSans-Regular.ttf", import.meta.url)),
);

/** A face on the computer: a regular one unless `face` says otherwise. */
function face(id: number, family: string, face: Partial<SystemFont> = {}): SystemFont {
  return { id, family, style: "Regular", weight: 400, italic: false, embeddable: true, size: 100_000, ...face };
}

/** Enough of a controller for `fontOptions`, with `computer` as the fonts on the computer. */
function controllerWith(computer: readonly SystemFont[], picked = new Map<number, string>()) {
  const registry = new FontRegistry();
  return {
    registry,
    fonts: () => registry.list(),
    computerFonts: () => computer,
    computer: "mac",
    pickedComputerFont: (f: SystemFont) => picked.get(f.id),
  };
}

describe("what the inspector reads off an object", () => {
  it("names a content colour it wrote, and none it didn't", () => {
    expect(colourIdOf(rgbOfColour("teal"))).toBe("teal");
    expect(colourIdOf([1, 0.5, 0])).toBeUndefined();
    expect(colourIdOf(undefined)).toBeUndefined();
  });

  it("holds a colour the palette lacks as hex, and a palette colour by name", () => {
    expect(paintOf(rgbOfColour("red"))).toBe("red");
    expect(paintOf([1, 0.5, 0])).toBe("#ff8000");
    expect(paintOf(undefined)).toBeUndefined();
    // One step from Teal is a colour of its own, which the picker shows again.
    expect(paintOf([31 / 255, 92 / 255, 100 / 255])).toBe("#1f5c64");
  });

  it("turns a chosen colour back into the value the file gets, to the byte", () => {
    expect(rgbOfPaint("#ff8000")).toEqual([1, 128 / 255, 0]);
    expect(rgbOfPaint("teal")).toEqual(rgbOfColour("teal"));
    expect(paintOf(rgbOfPaint("#12ab9f"))).toBe("#12ab9f");
  });

  it("shows a turned frame's position as the box it has unturned", () => {
    const g = boxOf(frameOf(100, 200, 80, 40, 90));
    expect(g.x).toBeCloseTo(100);
    expect(g.y).toBeCloseTo(200);
    expect(g.width).toBeCloseTo(80);
    expect(g.rotate).toBeCloseTo(90);
  });

  it("lists the characters a font lacks", () => {
    const font = {
      id: "f",
      family: "F",
      source: "bundled" as const,
      coverage: parseRange("U+0020-007E"),
      preferred: false,
    };
    expect(lacking(font, "abc → ©")).toEqual(["→", "©"]);
    expect(lacking(undefined, "→")).toEqual([]);
  });

  it("offers neither symbol subset in the font select", () => {
    const ids = fontOptions(controllerWith([]) as never, "helvetica").map((option) => option.id);
    expect(ids).toContain("noto-sans-symbols-2");
    expect(ids).not.toContain("noto-sans-math-symbols");
    expect(ids).not.toContain("noto-sans-symbols");
  });

  it("lists the computer's fonts after the bundled ones, under the computer's name, one per family", () => {
    const options = fontOptions(controllerWith([face(1, "Zapfino"), face(2, "Avenir Next")]) as never, "helvetica");
    const computer = options.filter((option) => option.group === "On this Mac");
    expect(computer.map((option) => [option.id, option.label])).toEqual([
      ["computer:2", "Avenir Next"],
      ["computer:1", "Zapfino"],
    ]);
    expect(options.at(-1)?.group).toBe("On this Mac");
  });

  it("lists a font whose licence forbids embedding but doesn't let it be chosen", () => {
    const [option] = fontOptions(
      controllerWith([face(1, "Locked", { embeddable: false })]) as never,
      "helvetica",
    ).filter((o) => o.group !== undefined);
    expect([option?.disabled, option?.note]).toEqual([true, "This font’s licence doesn’t allow saving it into a PDF."]);
  });

  it("lists a font too big to use but doesn't let it be chosen", () => {
    const [option] = fontOptions(controllerWith([face(1, "Huge", { size: 40 << 20 })]) as never, "helvetica").filter(
      (o) => o.group !== undefined,
    );
    expect([option?.disabled, option?.note]).toEqual([true, "Huge is too big to use as a font."]);
  });

  it("lists a family by a face it may embed when its regular face may not be", () => {
    const faces = [face(1, "Avenir", { embeddable: false }), face(2, "Avenir", { weight: 500 })];
    expect(familyFaces(faces).map((f) => f.id)).toEqual([2]);
  });

  it("keeps a font picked from the computer among the session's while the computer's list is missing", () => {
    const controller = controllerWith([]);
    const added = controller.registry.add("Avenir Next", NOTO_SANS, "system");
    expect(fontOptions(controller as never, added.id).map((o) => o.id)).toContain(added.id);
  });

  it("names a font picked from the computer by its id in the session's fonts", () => {
    const options = fontOptions(
      controllerWith([face(1, "Avenir Next")], new Map([[1, "added-4"]])) as never,
      "added-4",
    );
    expect(options.find((option) => option.label === "Avenir Next")?.id).toBe("added-4");
  });

  it("takes each family's regular face, or the nearest", () => {
    const faces = [
      face(1, "Avenir", { weight: 700 }),
      face(2, "Avenir", { weight: 400, italic: true }),
      face(3, "Avenir", { weight: 500 }),
      face(4, "Didot", { weight: 400 }),
    ];
    expect(familyFaces(faces).map((f) => f.id)).toEqual([3, 4]);
  });

  it("makes a crop of insets, none when nothing is cut", () => {
    expect(cropOf({ left: 10, top: 0, right: 0, bottom: 5 }, 100, 50)).toEqual([0.1, 0, 1, 0.9]);
    expect(cropOf({ left: 0, top: 0, right: 0, bottom: 0 }, 100, 50)).toBeNull();
  });

  it("stops an inset short of the opposite edge", () => {
    const none = { left: 0, top: 0, right: 0, bottom: 0 };
    expect(withInset(none, "right", 500, 100, 50).right).toBe(96);
    expect(withInset({ ...none, left: 30 }, "right", 90, 100, 50).right).toBe(66);
    expect(withInset(none, "top", -5, 100, 50).top).toBe(0);
  });
});
